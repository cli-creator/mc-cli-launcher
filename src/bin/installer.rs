use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crossterm::cursor::MoveToColumn;
use crossterm::execute;
use crossterm::queue;
use crossterm::style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor};
use crossterm::terminal::{Clear, ClearType};
use figlet_rs::FIGfont;
use serde::Deserialize;

const REPO: &str = "cli-creator/mc-cli-launcher";

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn draw_progress(prefix: &str, pct: u8, detail: &str) {
    let cells = 16usize;
    let filled = ((pct.min(100) as usize * cells) + 50) / 100;
    let empty = cells.saturating_sub(filled);
    let filled_s = "░░".repeat(filled);
    let empty_s = " •".repeat(empty);

    let mut out = io::stdout();
    if !out.is_terminal() {
        if pct == 0 || pct == 50 || pct == 100 {
            println!("{prefix} [{filled_s}{empty_s}] {pct:>3}%  {detail}");
        }
        return;
    }

    let _ = queue!(
        out,
        MoveToColumn(0),
        Clear(ClearType::CurrentLine),
        Print(prefix),
        Print(" ["),
        SetForegroundColor(Color::Cyan),
        Print(&filled_s),
        SetForegroundColor(Color::DarkGrey),
        Print(&empty_s),
        ResetColor,
        Print(format!("] {:>3}%", pct.min(100))),
        SetForegroundColor(Color::DarkGrey),
        Print(format!("  {detail}")),
        ResetColor
    );
    let _ = out.flush();
}

fn print_banner() {
    if io::stdout().is_terminal() {
        let mut out = io::stdout();
        let _ = execute!(out, Clear(ClearType::All), crossterm::cursor::MoveTo(0, 0));
    }
    let mut out = io::stdout();
    let _ = execute!(out, SetForegroundColor(Color::Cyan), SetAttribute(Attribute::Bold));
    if let Ok(font) = FIGfont::standard()
        && let Some(fig) = font.convert("MC-CLI SETUP")
    {
        println!("{fig}");
    } else {
        println!("=== mc-cli-launcher SETUP ===");
    }
    let _ = execute!(out, SetAttribute(Attribute::Reset), ResetColor);
    println!("Official Downloader & Installer for mc-cli-launcher");
    println!("Repository: https://github.com/{REPO}");
    println!("────────────────────────────────────────────────────────────────────────\n");
}

fn prompt_input(label: &str, default_val: &str) -> String {
    print!("{label} [{default_val}]: ");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
    let trimmed = buf.trim().trim_matches('"');
    if trimmed.is_empty() {
        default_val.to_string()
    } else {
        trimmed.to_string()
    }
}

fn prompt_yes_no(label: &str, default_yes: bool) -> bool {
    let hint = if default_yes { "Y/n" } else { "y/N" };
    print!("{label} [{hint}]: ");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
    let t = buf.trim().to_ascii_lowercase();
    if t.is_empty() {
        default_yes
    } else {
        t == "y" || t == "yes" || t == "д" || t == "да"
    }
}

fn default_install_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data)
                .join("Programs")
                .join("mc-cli-launcher");
        }
        PathBuf::from(r"C:\mc-cli-launcher")
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("bin");
        }
        PathBuf::from("/usr/local/bin")
    }
}

fn target_bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "mc-cli-launcher.exe"
    } else {
        "mc-cli-launcher"
    }
}

#[cfg(target_os = "windows")]
fn setup_windows_integration(install_dir: &Path, exe_path: &Path, version: &str, add_path: bool, add_shortcut: bool) {
    let dir_str = install_dir.to_string_lossy().to_string();
    let exe_str = exe_path.to_string_lossy().to_string();

    if add_path {
        let ps_path = format!(
            "$p = [Environment]::GetEnvironmentVariable('Path','User'); if ($p -notlike '*{0}*') {{ [Environment]::SetEnvironmentVariable('Path', ($p.TrimEnd(';') + ';{0}'), 'User') }}",
            dir_str.replace('\'', "''")
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_path])
            .status();
    }

    if add_shortcut {
        let ps_shortcut = format!(
            "$ws = New-Object -ComObject WScript.Shell; $lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'mc-cli-launcher.lnk'; $s = $ws.CreateShortcut($lnk); $s.TargetPath = '{0}'; $s.WorkingDirectory = '{1}'; $s.Description = 'Terminal Minecraft Launcher in Rust'; $s.Save()",
            exe_str.replace('\'', "''"),
            dir_str.replace('\'', "''")
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_shortcut])
            .status();
    }

    let reg_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\mc-cli-launcher";
    let clean_ver = version.trim_start_matches('v');
    let uninstall_cmd = format!(
        "cmd /c rmdir /s /q \"{}\" & reg delete \"{}\" /f",
        dir_str, reg_key
    );
    let _ = Command::new("reg").args(["add", reg_key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "mc-cli-launcher", "/f"]).status();
    let _ = Command::new("reg").args(["add", reg_key, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", clean_ver, "/f"]).status();
    let _ = Command::new("reg").args(["add", reg_key, "/v", "Publisher", "/t", "REG_SZ", "/d", "cli-creator", "/f"]).status();
    let _ = Command::new("reg").args(["add", reg_key, "/v", "InstallLocation", "/t", "REG_SZ", "/d", &dir_str, "/f"]).status();
    let _ = Command::new("reg").args(["add", reg_key, "/v", "UninstallString", "/t", "REG_SZ", "/d", &uninstall_cmd, "/f"]).status();
}

#[cfg(target_os = "windows")]
fn run_uninstall(install_dir: &Path) -> Result<(), String> {
    if install_dir.exists() {
        fs::remove_dir_all(install_dir)
            .map_err(|e| format!("Failed removing {}: {e}", install_dir.display()))?;
    }
    let reg_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\mc-cli-launcher";
    let _ = Command::new("reg").args(["delete", reg_key, "/f"]).status();
    let ps_rm = "$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'mc-cli-launcher.lnk'; if (Test-Path $lnk) { Remove-Item $lnk -Force }";
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_rm])
        .status();
    println!("Uninstalled mc-cli-launcher from {}.", install_dir.display());
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("mc-cli-launcher-setup {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let auto_yes = args.iter().any(|a| a == "--yes" || a == "-y" || a == "--silent");
    let do_uninstall = args.iter().any(|a| a == "--uninstall");

    if do_uninstall {
        #[cfg(target_os = "windows")]
        if let Err(err) = run_uninstall(&default_install_dir()) {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
        return;
    }

    if let Err(err) = run_setup(auto_yes).await {
        let mut out = io::stdout();
        let _ = execute!(out, SetForegroundColor(Color::Red));
        eprintln!("\nInstallation failed: {err}");
        let _ = execute!(out, ResetColor);
        if !auto_yes && io::stdin().is_terminal() {
            println!("Press Enter to exit...");
            let mut tmp = String::new();
            let _ = io::stdin().read_line(&mut tmp);
        }
        std::process::exit(1);
    }
}

async fn run_setup(auto_yes: bool) -> Result<(), String> {
    print_banner();

    let default_dir = default_install_dir();
    let install_dir = if auto_yes {
        default_dir
    } else {
        let chosen = prompt_input(
            "Install directory",
            &default_dir.to_string_lossy(),
        );
        PathBuf::from(chosen)
    };

    let (add_path, add_shortcut) = if auto_yes {
        (true, true)
    } else {
        let p = prompt_yes_no("Add to User PATH (run 'mc-cli-launcher' anywhere)?", true);
        let s = if cfg!(target_os = "windows") {
            prompt_yes_no("Create Start Menu shortcut?", true)
        } else {
            false
        };
        (p, s)
    };

    println!();
    draw_progress("Fetching ", 10, "Querying latest GitHub release...");

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let release_url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let resp = client
        .get(&release_url)
        .header("User-Agent", "mc-cli-launcher-setup")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed contacting GitHub API: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases API returned HTTP {}", resp.status()));
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub Release JSON: {e}"))?;

    let asset = release
        .assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            if cfg!(target_os = "windows") {
                lower.ends_with(".exe")
                    && (lower.contains("windows") || lower.contains("win"))
                    && !lower.contains("setup")
                    && !lower.contains("installer")
            } else {
                lower.contains("linux")
                    && !lower.ends_with(".sha256")
                    && !lower.ends_with(".appimage")
                    && !lower.ends_with(".pkg.tar.zst")
            }
        })
        .ok_or_else(|| format!("No compatible launcher binary found in release {}", release.tag_name))?;

    draw_progress(
        "Download ",
        0,
        &format!("{} ({})", asset.name, release.tag_name),
    );

    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Cannot create {}: {e}", install_dir.display()))?;

    let dest_exe = install_dir.join(target_bin_name());
    let tmp_exe = dest_exe.with_extension("part");

    let mut dl = client
        .get(&asset.browser_download_url)
        .header("User-Agent", "mc-cli-launcher-setup")
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !dl.status().is_success() {
        return Err(format!("Download returned HTTP {}", dl.status()));
    }

    let total = dl.content_length().unwrap_or(asset.size);
    let mut file =
        fs::File::create(&tmp_exe).map_err(|e| format!("Cannot create temp file: {e}"))?;
    let mut written = 0u64;

    while let Some(chunk) = dl
        .chunk()
        .await
        .map_err(|e| format!("Stream read error: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("File write error: {e}"))?;
        written += chunk.len() as u64;
        let pct = if total > 0 {
            ((written * 100) / total).min(100) as u8
        } else {
            50
        };
        draw_progress(
            "Download ",
            pct,
            &format!("{:.1} MB", written as f64 / 1_048_576.0),
        );
    }
    drop(file);

    if dest_exe.exists() {
        let _ = fs::remove_file(&dest_exe);
    }
    fs::rename(&tmp_exe, &dest_exe)
        .map_err(|e| format!("Failed installing {}: {e}", dest_exe.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&dest_exe)
            .map_err(|e| format!("Metadata error: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&dest_exe, perms)
            .map_err(|e| format!("chmod error: {e}"))?;
    }

    draw_progress("Download ", 100, &format!("Installed {}", release.tag_name));
    println!();

    #[cfg(target_os = "windows")]
    setup_windows_integration(&install_dir, &dest_exe, &release.tag_name, add_path, add_shortcut);

    #[cfg(not(target_os = "windows"))]
    let _ = (add_path, add_shortcut);

    let mut out = io::stdout();
    let _ = execute!(out, SetForegroundColor(Color::Green), SetAttribute(Attribute::Bold));
    println!("\nInstallation complete!");
    let _ = execute!(out, SetAttribute(Attribute::Reset), ResetColor);
    println!("Installed binary: {}", dest_exe.display());
    println!("You can now run 'mc-cli-launcher' from a new terminal window.");

    if !auto_yes && io::stdin().is_terminal() && prompt_yes_no("\nLaunch mc-cli-launcher now?", true) {
        let mut child = Command::new(&dest_exe)
            .spawn()
            .map_err(|e| format!("Failed starting {}: {e}", dest_exe.display()))?;
        let _ = child.wait();
    }

    Ok(())
}
