use std::io::{self, IsTerminal, Write};

use crossterm::cursor::{Hide, MoveTo, MoveToColumn, Show};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::queue;
use crossterm::style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor};
use crossterm::terminal::{self, Clear, ClearType};
use figlet_rs::FIGfont;

use crate::profiles::{Account, Instance, system_username};
use crate::settings::Settings;

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub usage: &'static str,
    pub description: &'static str,
}

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "/help",
        usage: "/help",
        description: "Show all available commands",
    },
    CommandSpec {
        name: "/auth",
        usage: "/auth",
        description: "Sign in or switch account (Offline / Microsoft / Ely.by)",
    },
    CommandSpec {
        name: "/instances",
        usage: "/instances",
        description: "List instances and select active profile",
    },
    CommandSpec {
        name: "/create",
        usage: "/create",
        description: "Interactive wizard to create a new instance",
    },
    CommandSpec {
        name: "/play",
        usage: "/play [name_or_number]",
        description: "Verify files, prepare Java, and launch Minecraft",
    },
    CommandSpec {
        name: "/mods",
        usage: "/mods",
        description: "Modrinth mod manager for active instance",
    },
    CommandSpec {
        name: "/settings",
        usage: "/settings",
        description: "Settings: Theme, RAM, GPU, Java / JVM",
    },
    CommandSpec {
        name: "/update",
        usage: "/update",
        description: "Check and install launcher updates via GitHub Releases",
    },
    CommandSpec {
        name: "/clear",
        usage: "/clear",
        description: "Redraw dashboard with HELLO banner",
    },
    CommandSpec {
        name: "/exit",
        usage: "/exit",
        description: "Exit the launcher",
    },
];

pub struct RawModeGuard;

impl RawModeGuard {
    pub fn enter() -> Result<Self, String> {
        terminal::enable_raw_mode().map_err(|e| format!("Failed to enable raw mode: {e}"))?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let mut out = io::stdout();
        let _ = execute!(out, Show, ResetColor);
    }
}

pub fn clear_screen() {
    if !io::stdout().is_terminal() {
        return;
    }
    let mut out = io::stdout();
    let _ = execute!(out, Clear(ClearType::All), MoveTo(0, 0));
}

pub fn print_accent(accent: Color, text: &str) {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(accent),
        SetAttribute(Attribute::Bold),
        Print(text),
        SetAttribute(Attribute::Reset),
        ResetColor
    );
    let _ = out.flush();
}

pub fn println_accent(accent: Color, text: &str) {
    print_accent(accent, text);
    println!();
}

pub fn print_dim(text: &str) {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(Color::DarkGrey),
        Print(text),
        ResetColor
    );
    let _ = out.flush();
}

pub fn println_dim(text: &str) {
    print_dim(text);
    println!();
}

pub fn println_ok(text: &str) {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(Color::Green),
        Print(text),
        ResetColor,
        Print("\n")
    );
}

pub fn println_warn(text: &str) {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(Color::Yellow),
        Print(text),
        ResetColor,
        Print("\n")
    );
}

pub fn println_err(text: &str) {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(Color::Red),
        SetAttribute(Attribute::Bold),
        Print(text),
        SetAttribute(Attribute::Reset),
        ResetColor,
        Print("\n")
    );
}

pub fn render_progress_bar(percent: u8, cells: usize) -> (String, String) {
    let pct = percent.min(100) as usize;
    let filled = (pct * cells + 50) / 100;
    let filled = filled.min(cells);
    let empty = cells.saturating_sub(filled);
    let filled_str = "░░".repeat(filled);
    let empty_str = " •".repeat(empty);
    (filled_str, empty_str)
}

pub fn draw_loading_line(accent: Color, prefix: &str, percent: u8, detail: &str) {
    let (filled, empty) = render_progress_bar(percent, 16);
    let mut out = io::stdout();
    if !out.is_terminal() {
        let pct = percent.min(100);
        if pct == 4 || pct == 22 || pct == 46 || pct == 70 || pct == 88 || pct == 100 {
            let suffix = if detail.is_empty() {
                String::new()
            } else {
                format!("  {detail}")
            };
            println!("{prefix} [{filled}{empty}] {pct:>3}%{suffix}");
        }
        return;
    }
    let _ = queue!(
        out,
        MoveToColumn(0),
        Clear(ClearType::CurrentLine),
        Print(prefix),
        Print(" ["),
        SetForegroundColor(accent),
        Print(&filled),
        SetForegroundColor(Color::DarkGrey),
        Print(&empty),
        ResetColor,
        Print(format!("] {:>3}%", percent.min(100))),
    );
    if !detail.is_empty() {
        let _ = queue!(
            out,
            SetForegroundColor(Color::DarkGrey),
            Print(format!("  {detail}")),
            ResetColor
        );
    }
    let _ = out.flush();
}

pub fn print_boot_header(accent: Color) {
    if io::stdout().is_terminal() {
        clear_screen();
        let mut out = io::stdout();
        let _ = execute!(out, Hide);
    }
    println_accent(accent, "Started process...");
}

pub fn print_boot_core(accent: Color) {
    println_accent(accent, "Start core...");
}

pub fn finish_boot_and_wait_enter(accent: Color) -> Result<(), String> {
    let mut out = io::stdout();
    if !io::stdin().is_terminal() {
        println!("Loading complete! Press Enter to continue.");
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        return Ok(());
    }
    let _ = execute!(
        out,
        MoveToColumn(0),
        Clear(ClearType::CurrentLine),
        SetForegroundColor(accent),
        SetAttribute(Attribute::Bold),
        Print("Loading complete! "),
        SetAttribute(Attribute::Reset),
        ResetColor,
        Print("Press Enter to continue.")
    );
    let _ = out.flush();

    let _guard = RawModeGuard::enter()?;
    loop {
        match event::read().map_err(|e| format!("Input error: {e}"))? {
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                kind: KeyEventKind::Press,
                ..
            }) => {
                break;
            }
            Event::Key(KeyEvent {
                code: KeyCode::Char('c'),
                modifiers,
                kind: KeyEventKind::Press,
                ..
            }) if modifiers.contains(KeyModifiers::CONTROL) => {
                return Err("Interrupted by user".to_string());
            }
            _ => {}
        }
    }
    let _ = execute!(out, Show);
    println!();
    Ok(())
}

fn sanitize_for_ascii_banner(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let mapped = match ch {
            'А' | 'а' => "A",
            'Б' | 'б' => "B",
            'В' | 'в' => "V",
            'Г' | 'г' => "G",
            'Д' | 'д' => "D",
            'Е' | 'е' | 'Ё' | 'ё' => "E",
            'Ж' | 'ж' => "ZH",
            'З' | 'з' => "Z",
            'И' | 'и' | 'Й' | 'й' => "I",
            'К' | 'к' => "K",
            'Л' | 'л' => "L",
            'М' | 'м' => "M",
            'Н' | 'н' => "N",
            'О' | 'о' => "O",
            'П' | 'п' => "P",
            'Р' | 'р' => "R",
            'С' | 'с' => "S",
            'Т' | 'т' => "T",
            'У' | 'у' => "U",
            'Ф' | 'ф' => "F",
            'Х' | 'х' => "KH",
            'Ц' | 'ц' => "TS",
            'Ч' | 'ч' => "CH",
            'Ш' | 'ш' => "SH",
            'Щ' | 'щ' => "SHCH",
            'Ъ' | 'ъ' | 'Ь' | 'ь' => "",
            'Ы' | 'ы' => "Y",
            'Э' | 'э' => "E",
            'Ю' | 'ю' => "YU",
            'Я' | 'я' => "YA",
            c if c.is_ascii_graphic() || c == ' ' => {
                out.push(c.to_ascii_uppercase());
                continue;
            }
            _ => "",
        };
        out.push_str(mapped);
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        "PLAYER".to_string()
    } else {
        trimmed
    }
}

fn render_figlet_lines(text: &str) -> Vec<String> {
    if let Ok(font) = FIGfont::standard()
        && let Some(figure) = font.convert(text)
    {
        let rendered = figure.to_string();
        let lines: Vec<String> = rendered
            .lines()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.trim().is_empty())
            .collect();
        if !lines.is_empty() {
            return lines;
        }
    }
    vec![format!("=== {text} ===")]
}

pub fn render_banner(accent: Color, username: &str) {
    let clean_name = sanitize_for_ascii_banner(username);
    let term_cols = terminal::size().map(|(w, _)| w as usize).unwrap_or(100);
    let full_text = format!("HELLO {clean_name}");
    let lines = render_figlet_lines(&full_text);
    let max_width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);

    if max_width > term_cols.saturating_sub(2) {
        let hello_lines = render_figlet_lines("HELLO");
        let name_lines = render_figlet_lines(&clean_name);
        let name_width = name_lines
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        for l in &hello_lines {
            println_accent(accent, l);
        }
        if name_width <= term_cols.saturating_sub(2) {
            for l in &name_lines {
                println_accent(accent, l);
            }
        } else {
            println_accent(accent, &format!(">>> {clean_name} <<<"));
        }
    } else {
        for l in &lines {
            println_accent(accent, l);
        }
    }
}

pub fn render_dashboard(
    settings: &Settings,
    active_account: Option<&Account>,
    active_instance: Option<&Instance>,
) {
    clear_screen();
    let accent = settings.accent_color.to_crossterm_color();
    let display_name = active_account
        .map(|a| a.username.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(system_username);

    render_banner(accent, &display_name);
    println!();

    let acc_str = match active_account {
        Some(a) => format!("{} [{}]", a.username, a.kind_label()),
        None => "Not signed in (/auth)".to_string(),
    };
    let inst_str = match active_instance {
        Some(i) => format!("{} ({} • {})", i.name, i.mc_version, i.loader_summary()),
        None => "None selected (/instances or /create)".to_string(),
    };

    let mut out = io::stdout();
    let _ = execute!(
        out,
        SetForegroundColor(Color::DarkGrey),
        Print("────────────────────────────────────────────────────────────────────────\n"),
        ResetColor,
        SetForegroundColor(accent),
        Print("Account  : "),
        ResetColor,
        Print(format!("{acc_str}\n")),
        SetForegroundColor(accent),
        Print("Instance : "),
        ResetColor,
        Print(format!("{inst_str}\n")),
        SetForegroundColor(accent),
        Print("Resources: "),
        ResetColor,
        Print(format!(
            "RAM {}-{} MB  |  GPU: {}  |  Java: {}  |  Theme: {}\n",
            settings.ram_min_mb,
            settings.ram_max_mb,
            settings.gpu_mode.short_label(),
            settings.java_mode.short_label(),
            settings.accent_color.name(),
        )),
        SetForegroundColor(Color::DarkGrey),
        Print("────────────────────────────────────────────────────────────────────────\n"),
        Print("Commands : /help  /auth  /instances  /create  /play  /mods  /settings  /update  /clear  /exit\n\n"),
        ResetColor
    );
}

fn matching_commands(input: &str) -> Vec<&'static CommandSpec> {
    if !input.starts_with('/') {
        return Vec::new();
    }
    let token = input.split_whitespace().next().unwrap_or(input);
    let lower = token.to_ascii_lowercase();
    COMMANDS
        .iter()
        .filter(|c| c.name.starts_with(&lower))
        .collect()
}

fn redraw_command_prompt(
    accent: Color,
    buf: &[char],
    cursor: usize,
    prev_hint_lines: usize,
) -> usize {
    let mut out = io::stdout();
    let input_str: String = buf.iter().collect();
    let matches = if input_str.starts_with('/') && !input_str.contains(' ') {
        matching_commands(&input_str)
    } else {
        Vec::new()
    };

    let ghost = if !input_str.is_empty()
        && input_str.starts_with('/')
        && !input_str.contains(' ')
        && cursor == buf.len()
    {
        matches
            .first()
            .and_then(|c| c.name.strip_prefix(&input_str.to_ascii_lowercase()))
            .unwrap_or("")
    } else {
        ""
    };

    let _ = queue!(out, MoveToColumn(0), Clear(ClearType::CurrentLine));
    // Clear previously drawn hint lines below
    if prev_hint_lines > 0 {
        for _ in 0..prev_hint_lines {
            let _ = queue!(out, Print("\r\n"), Clear(ClearType::CurrentLine));
        }
        let _ = queue!(out, crossterm::cursor::MoveUp(prev_hint_lines as u16));
    }

    let _ = queue!(
        out,
        MoveToColumn(0),
        Clear(ClearType::CurrentLine),
        SetForegroundColor(accent),
        SetAttribute(Attribute::Bold),
        Print("> "),
        SetAttribute(Attribute::Reset),
        ResetColor,
        Print(&input_str),
    );
    if !ghost.is_empty() {
        let _ = queue!(
            out,
            SetForegroundColor(Color::DarkGrey),
            Print(ghost),
            ResetColor
        );
    }

    let mut drawn_hints = 0usize;
    if !matches.is_empty() {
        let max_show = matches.len().min(6);
        for cmd in matches.iter().take(max_show) {
            let _ = queue!(
                out,
                Print("\r\n"),
                Clear(ClearType::CurrentLine),
                SetForegroundColor(accent),
                Print(format!("  {:<12}", cmd.name)),
                SetForegroundColor(Color::DarkGrey),
                Print(format!(" {}", cmd.description)),
                ResetColor
            );
            drawn_hints += 1;
        }
        if matches.len() > max_show {
            let _ = queue!(
                out,
                Print("\r\n"),
                Clear(ClearType::CurrentLine),
                SetForegroundColor(Color::DarkGrey),
                Print(format!("  ... and {} more", matches.len() - max_show)),
                ResetColor
            );
            drawn_hints += 1;
        }
        let _ = queue!(out, crossterm::cursor::MoveUp(drawn_hints as u16));
    }

    let target_col = 2 + cursor;
    let _ = queue!(out, MoveToColumn(target_col as u16));
    let _ = out.flush();
    drawn_hints
}

fn clear_hint_lines(hint_lines: usize) {
    if hint_lines == 0 {
        return;
    }
    let mut out = io::stdout();
    for _ in 0..hint_lines {
        let _ = queue!(out, Print("\r\n"), Clear(ClearType::CurrentLine));
    }
    let _ = queue!(out, crossterm::cursor::MoveUp(hint_lines as u16));
    let _ = out.flush();
}

pub fn read_command_line(accent: Color, history: &[String]) -> Result<String, String> {
    if !io::stdin().is_terminal() {
        print!("> ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        let n = io::stdin()
            .read_line(&mut line)
            .map_err(|e| format!("Failed reading stdin: {e}"))?;
        if n == 0 {
            return Ok("/exit".to_string());
        }
        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
        println!("{trimmed}");
        return Ok(trimmed);
    }
    let _guard = RawModeGuard::enter()?;
    let mut out = io::stdout();
    let _ = execute!(out, Show);

    let mut buf: Vec<char> = Vec::new();
    let mut cursor: usize = 0;
    let mut hist_idx: Option<usize> = None;
    let mut saved_draft: Vec<char> = Vec::new();
    let mut hint_lines = redraw_command_prompt(accent, &buf, cursor, 0);

    loop {
        match event::read().map_err(|e| format!("Failed reading input: {e}"))? {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press,
                ..
            }) => match code {
                KeyCode::Enter => {
                    clear_hint_lines(hint_lines);
                    let line: String = buf.iter().collect();
                    let _ = queue!(
                        out,
                        MoveToColumn(0),
                        Clear(ClearType::CurrentLine),
                        SetForegroundColor(accent),
                        SetAttribute(Attribute::Bold),
                        Print("> "),
                        SetAttribute(Attribute::Reset),
                        ResetColor,
                        Print(&line),
                        Print("\r\n")
                    );
                    let _ = out.flush();
                    return Ok(line);
                }
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    clear_hint_lines(hint_lines);
                    let _ = execute!(out, Print("^C\r\n"));
                    return Ok(String::new());
                }
                KeyCode::Char('d') if modifiers.contains(KeyModifiers::CONTROL) => {
                    if buf.is_empty() {
                        clear_hint_lines(hint_lines);
                        let _ = execute!(out, Print("\r\n"));
                        return Ok("/exit".to_string());
                    }
                }
                KeyCode::Tab => {
                    let s: String = buf.iter().collect();
                    if s.starts_with('/') && !s.contains(' ') {
                        let matches = matching_commands(&s);
                        if let Some(first) = matches.first() {
                            let completed = format!("{} ", first.name);
                            buf = completed.chars().collect();
                            cursor = buf.len();
                            hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                        }
                    }
                }
                KeyCode::Backspace => {
                    if cursor > 0 {
                        cursor -= 1;
                        buf.remove(cursor);
                        hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                    }
                }
                KeyCode::Delete => {
                    if cursor < buf.len() {
                        buf.remove(cursor);
                        hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                    }
                }
                KeyCode::Left => {
                    if cursor > 0 {
                        cursor -= 1;
                        hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                    }
                }
                KeyCode::Right => {
                    if cursor < buf.len() {
                        cursor += 1;
                        hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                    }
                }
                KeyCode::Home => {
                    cursor = 0;
                    hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                }
                KeyCode::End => {
                    cursor = buf.len();
                    hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                }
                KeyCode::Up => {
                    if !history.is_empty() {
                        match hist_idx {
                            None => {
                                saved_draft = buf.clone();
                                hist_idx = Some(history.len() - 1);
                            }
                            Some(i) if i > 0 => {
                                hist_idx = Some(i - 1);
                            }
                            _ => {}
                        }
                        if let Some(i) = hist_idx {
                            buf = history[i].chars().collect();
                            cursor = buf.len();
                            hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                        }
                    }
                }
                KeyCode::Down => {
                    if let Some(i) = hist_idx {
                        if i + 1 < history.len() {
                            hist_idx = Some(i + 1);
                            buf = history[i + 1].chars().collect();
                        } else {
                            hist_idx = None;
                            buf = saved_draft.clone();
                        }
                        cursor = buf.len();
                        hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                    }
                }
                KeyCode::Char(c) if !modifiers.contains(KeyModifiers::CONTROL) => {
                    buf.insert(cursor, c);
                    cursor += 1;
                    hint_lines = redraw_command_prompt(accent, &buf, cursor, hint_lines);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

pub fn prompt_line(accent: Color, label: &str, default: Option<&str>) -> Result<Option<String>, String> {
    if !io::stdin().is_terminal() {
        print!("{label}: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        let n = io::stdin()
            .read_line(&mut line)
            .map_err(|e| format!("Input error: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
        if trimmed.is_empty()
            && let Some(d) = default
        {
            return Ok(Some(d.to_string()));
        }
        return Ok(Some(trimmed));
    }
    let _guard = RawModeGuard::enter()?;
    let mut out = io::stdout();
    let _ = execute!(out, Show);

    let mut buf: Vec<char> = default.map(|d| d.chars().collect()).unwrap_or_default();
    let mut cursor = buf.len();

    let draw = |out: &mut io::Stdout, buf: &[char], cursor: usize| {
        let s: String = buf.iter().collect();
        let _ = queue!(
            out,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            SetForegroundColor(accent),
            Print(label),
            ResetColor,
            Print(": "),
            Print(&s),
            MoveToColumn((label.chars().count() + 2 + cursor) as u16)
        );
        let _ = out.flush();
    };

    draw(&mut out, &buf, cursor);

    loop {
        match event::read().map_err(|e| format!("Input error: {e}"))? {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press,
                ..
            }) => match code {
                KeyCode::Enter => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(Some(buf.iter().collect()));
                }
                KeyCode::Esc => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(None);
                }
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(None);
                }
                KeyCode::Backspace => {
                    if cursor > 0 {
                        cursor -= 1;
                        buf.remove(cursor);
                        draw(&mut out, &buf, cursor);
                    }
                }
                KeyCode::Delete => {
                    if cursor < buf.len() {
                        buf.remove(cursor);
                        draw(&mut out, &buf, cursor);
                    }
                }
                KeyCode::Left => {
                    if cursor > 0 {
                        cursor -= 1;
                        draw(&mut out, &buf, cursor);
                    }
                }
                KeyCode::Right => {
                    if cursor < buf.len() {
                        cursor += 1;
                        draw(&mut out, &buf, cursor);
                    }
                }
                KeyCode::Home => {
                    cursor = 0;
                    draw(&mut out, &buf, cursor);
                }
                KeyCode::End => {
                    cursor = buf.len();
                    draw(&mut out, &buf, cursor);
                }
                KeyCode::Char(c) if !modifiers.contains(KeyModifiers::CONTROL) => {
                    buf.insert(cursor, c);
                    cursor += 1;
                    draw(&mut out, &buf, cursor);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

pub fn prompt_password(accent: Color, label: &str) -> Result<Option<String>, String> {
    if !io::stdin().is_terminal() {
        return prompt_line(accent, label, None);
    }
    let _guard = RawModeGuard::enter()?;
    let mut out = io::stdout();
    let _ = execute!(out, Show);

    let mut buf: Vec<char> = Vec::new();
    let draw = |out: &mut io::Stdout, len: usize| {
        let stars = "*".repeat(len);
        let _ = queue!(
            out,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            SetForegroundColor(accent),
            Print(label),
            ResetColor,
            Print(": "),
            Print(&stars)
        );
        let _ = out.flush();
    };
    draw(&mut out, 0);

    loop {
        match event::read().map_err(|e| format!("Input error: {e}"))? {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press,
                ..
            }) => match code {
                KeyCode::Enter => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(Some(buf.iter().collect()));
                }
                KeyCode::Esc => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(None);
                }
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    let _ = execute!(out, Print("\r\n"));
                    return Ok(None);
                }
                KeyCode::Backspace => {
                    if !buf.is_empty() {
                        buf.pop();
                        draw(&mut out, buf.len());
                    }
                }
                KeyCode::Char(c) if !modifiers.contains(KeyModifiers::CONTROL) => {
                    buf.push(c);
                    draw(&mut out, buf.len());
                }
                _ => {}
            },
            _ => {}
        }
    }
}

pub fn prompt_confirm(accent: Color, question: &str, default_yes: bool) -> Result<bool, String> {
    let suffix = if default_yes { "[Y/n]" } else { "[y/N]" };
    let val = prompt_line(accent, &format!("{question} {suffix}"), None)?;
    match val {
        None => Ok(false),
        Some(s) => {
            let t = s.trim().to_ascii_lowercase();
            if t.is_empty() {
                Ok(default_yes)
            } else {
                Ok(t == "y" || t == "yes" || t == "д" || t == "да")
            }
        }
    }
}

fn truncate_for_cols(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 4 {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

pub fn prompt_select(
    accent: Color,
    title: &str,
    items: &[String],
    initial: usize,
) -> Result<Option<usize>, String> {
    if items.is_empty() {
        return Ok(None);
    }
    if !io::stdin().is_terminal() {
        println!("{title}");
        for (i, item) in items.iter().enumerate() {
            println!("  {:>2}. {item}", i + 1);
        }
        print!("Select number [1-{}]: ", items.len());
        let _ = io::stdout().flush();
        let mut line = String::new();
        let n = io::stdin()
            .read_line(&mut line)
            .map_err(|e| format!("Input error: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let t = line.trim();
        if t.is_empty() {
            return Ok(Some(initial.min(items.len() - 1)));
        }
        if let Ok(num) = t.parse::<usize>()
            && num >= 1
            && num <= items.len()
        {
            return Ok(Some(num - 1));
        }
        return Ok(None);
    }
    let _guard = RawModeGuard::enter()?;
    let mut out = io::stdout();
    let _ = execute!(out, Hide);

    let mut selected = initial.min(items.len() - 1);
    let (term_cols, term_rows) = terminal::size()
        .map(|(w, h)| (w as usize, h as usize))
        .unwrap_or((100, 24));
    let max_visible = 12usize.min(items.len()).min(term_rows.saturating_sub(4).max(3));
    let mut scroll_offset = 0usize;
    let total_lines = max_visible + 2; // title + items + footer
    let max_item_chars = term_cols.saturating_sub(8).max(20);
    let title_clean = truncate_for_cols(title, term_cols.saturating_sub(2).max(20));

    let draw_menu = |out: &mut io::Stdout,
                     selected: usize,
                     scroll_offset: &mut usize,
                     redraw: bool| {
        if selected < *scroll_offset {
            *scroll_offset = selected;
        } else if selected >= *scroll_offset + max_visible {
            *scroll_offset = selected + 1 - max_visible;
        }

        if redraw {
            let _ = queue!(out, crossterm::cursor::MoveUp(total_lines as u16));
        }

        let _ = queue!(
            out,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            SetForegroundColor(accent),
            SetAttribute(Attribute::Bold),
            Print(&title_clean),
            SetAttribute(Attribute::Reset),
            ResetColor,
            Print("\r\n")
        );

        for row in 0..max_visible {
            let idx = *scroll_offset + row;
            let _ = queue!(out, MoveToColumn(0), Clear(ClearType::CurrentLine));
            if idx < items.len() {
                let marker = if idx == selected { "› " } else { "  " };
                let num = format!("{:>2}. ", idx + 1);
                let label = truncate_for_cols(&items[idx], max_item_chars);
                if idx == selected {
                    let _ = queue!(
                        out,
                        SetForegroundColor(accent),
                        SetAttribute(Attribute::Bold),
                        Print(marker),
                        Print(num),
                        Print(&label),
                        SetAttribute(Attribute::Reset),
                        ResetColor
                    );
                } else {
                    let _ = queue!(
                        out,
                        SetForegroundColor(Color::DarkGrey),
                        Print(marker),
                        Print(num),
                        ResetColor,
                        Print(&label)
                    );
                }
            }
            let _ = queue!(out, Print("\r\n"));
        }

        let footer = truncate_for_cols(
            &format!(
                "[Up/Down: move | {}Enter: confirm | Esc: cancel] ({}/{})",
                if items.len() <= 9 { "1-9: pick | " } else { "" },
                selected + 1,
                items.len()
            ),
            term_cols.saturating_sub(2).max(20),
        );
        let _ = queue!(
            out,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            SetForegroundColor(Color::DarkGrey),
            Print(&footer),
            ResetColor,
            Print("\r\n")
        );
        let _ = out.flush();
    };

    draw_menu(&mut out, selected, &mut scroll_offset, false);

    loop {
        match event::read().map_err(|e| format!("Input error: {e}"))? {
            Event::Key(KeyEvent {
                code,
                modifiers,
                kind: KeyEventKind::Press,
                ..
            }) => match code {
                KeyCode::Up | KeyCode::Char('k') => {
                    if selected == 0 {
                        selected = items.len() - 1;
                    } else {
                        selected -= 1;
                    }
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    selected = (selected + 1) % items.len();
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::PageUp => {
                    selected = selected.saturating_sub(max_visible);
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::PageDown => {
                    selected = (selected + max_visible).min(items.len() - 1);
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::Home => {
                    selected = 0;
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::End => {
                    selected = items.len() - 1;
                    draw_menu(&mut out, selected, &mut scroll_offset, true);
                }
                KeyCode::Enter => {
                    let _ = execute!(out, Show);
                    return Ok(Some(selected));
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    let _ = execute!(out, Show);
                    return Ok(None);
                }
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    let _ = execute!(out, Show);
                    return Ok(None);
                }
                KeyCode::Char(d) if d.is_ascii_digit() && d != '0' => {
                    let num = (d as u8 - b'1') as usize;
                    if num < items.len() && items.len() <= 9 {
                        let _ = execute!(out, Show);
                        return Ok(Some(num));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
