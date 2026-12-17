use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use crossterm::style::Color;
use serde::Deserialize;

use crate::auth;
use crate::modloaders;
use crate::modrinth;
use crate::mojang;
use crate::profiles::{
    AccountsStore, Instance, InstancesStore, LauncherPaths, ModLoaderKind, now_unix,
};
use crate::runner;
use crate::settings::{AccentColor, GpuMode, JavaMode, Settings, query_system_ram};
use crate::ui;

pub struct AppState {
    pub paths: LauncherPaths,
    pub settings: Settings,
    pub accounts: AccountsStore,
    pub instances: InstancesStore,
    pub client: reqwest::Client,
    pub history: Vec<String>,
}

pub enum CommandOutcome {
    Continue,
    Exit,
}

impl AppState {
    pub fn accent(&self) -> Color {
        self.settings.accent_color.to_crossterm_color()
    }

    pub fn render_dashboard(&self) {
        ui::render_dashboard(
            &self.settings,
            self.accounts.active_account(),
            self.instances.active_instance(),
        );
    }
}

pub async fn dispatch_command(state: &mut AppState, raw_input: &str) -> CommandOutcome {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return CommandOutcome::Continue;
    }

    if state.history.last().map(|s| s.as_str()) != Some(trimmed) {
        state.history.push(trimmed.to_string());
    }

    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();

    if !cmd.starts_with('/') {
        ui::println_warn("Commands must start with '/'. Type /help for a list of commands.");
        return CommandOutcome::Continue;
    }

    let res = match cmd.as_str() {
        "/help" => {
            cmd_help(state);
            Ok(CommandOutcome::Continue)
        }
        "/auth" => cmd_auth(state).await.map(|_| CommandOutcome::Continue),
        "/instances" => cmd_instances(state).map(|_| CommandOutcome::Continue),
        "/create" => cmd_create(state).await.map(|_| CommandOutcome::Continue),
        "/play" => cmd_play(state, arg).await.map(|_| CommandOutcome::Continue),
        "/mods" => cmd_mods(state).await.map(|_| CommandOutcome::Continue),
        "/settings" => cmd_settings(state).map(|_| CommandOutcome::Continue),
        "/update" => cmd_update(state).await.map(|_| CommandOutcome::Continue),
        "/clear" => {
            state.render_dashboard();
            Ok(CommandOutcome::Continue)
        }
        "/exit" | "/quit" => Ok(CommandOutcome::Exit),
        _ => {
            ui::println_warn(&format!(
                "Unknown command '{cmd}'. Type /help to see available commands."
            ));
            Ok(CommandOutcome::Continue)
        }
    };

    match res {
        Ok(outcome) => outcome,
        Err(err) => {
            ui::println_err(&format!("Error: {err}"));
            CommandOutcome::Continue
        }
    }
}

fn cmd_help(state: &AppState) {
    let accent = state.accent();
    println!();
    ui::println_accent(accent, "Available Slash Commands:");
    for spec in ui::COMMANDS {
        ui::print_accent(accent, &format!("  {:<24}", spec.usage));
        println!("{}", spec.description);
    }
    println!();
}

async fn cmd_auth(state: &mut AppState) -> Result<(), String> {
    let accent = state.accent();
    println!();
    if let Some(active) = state.accounts.active_account() {
        ui::println_dim(&format!(
            "Current account: {} [{}]",
            active.username,
            active.kind_label()
        ));
    }

    let mut options = vec![
        "Offline account (username only)".to_string(),
        "Microsoft account (OAuth 2.0 Device Code Flow)".to_string(),
        "Ely.by account (with auto authlib-injector.jar)".to_string(),
    ];
    let has_saved = !state.accounts.accounts.is_empty();
    if has_saved {
        options.push("Switch between saved accounts".to_string());
    }
    options.push("Back".to_string());

    let Some(choice) = ui::prompt_select(accent, "Account Authentication (/auth)", &options, 0)?
    else {
        return Ok(());
    };

    if choice == options.len() - 1 {
        return Ok(());
    }

    if has_saved && choice == 3 {
        let saved_labels: Vec<String> = state
            .accounts
            .accounts
            .iter()
            .map(|a| {
                let mark = if state.accounts.active_account_id.as_deref() == Some(a.id.as_str()) {
                    " (active)"
                } else {
                    ""
                };
                format!("{} [{}]{mark}", a.username, a.kind_label())
            })
            .collect();
        if let Some(idx) = ui::prompt_select(accent, "Select saved account", &saved_labels, 0)? {
            let chosen_id = state.accounts.accounts[idx].id.clone();
            state.accounts.active_account_id = Some(chosen_id);
            state.accounts.save(&state.paths.accounts_file())?;
            state.render_dashboard();
            if let Some(acc) = state.accounts.active_account() {
                ui::println_ok(&format!(
                    "Switched account to {} [{}].",
                    acc.username,
                    acc.kind_label()
                ));
            }
        }
        return Ok(());
    }

    let new_account = match choice {
        0 => {
            let Some(nick) = ui::prompt_line(accent, "Enter Minecraft username", None)? else {
                return Ok(());
            };
            let trimmed = nick.trim();
            if trimmed.is_empty() {
                return Err("Username cannot be empty.".to_string());
            }
            if trimmed.len() > 32 {
                return Err("Username is too long (max 32 characters).".to_string());
            }
            auth::sign_in_offline(trimmed)
        }
        1 => {
            ui::println_dim(&format!(
                "Using Microsoft OAuth Client ID: {}",
                state.settings.msa_client_id
            ));
            auth::sign_in_microsoft(&state.client, &state.settings.msa_client_id, accent).await?
        }
        2 => {
            let Some(login) = ui::prompt_line(accent, "Ely.by username or email", None)? else {
                return Ok(());
            };
            let login_trimmed = login.trim();
            if login_trimmed.is_empty() {
                return Err("Ely.by login cannot be empty.".to_string());
            }
            let Some(pass) = ui::prompt_password(accent, "Ely.by password")? else {
                return Ok(());
            };
            let acc =
                auth::sign_in_ely_by(&state.client, login_trimmed, &pass, accent).await?;
            let _ = auth::ensure_authlib_injector(
                &state.client,
                &state.paths.authlib_injector_path(),
                accent,
            )
            .await?;
            acc
        }
        _ => return Ok(()),
    };

    let display_user = new_account.username.clone();
    let display_kind = new_account.kind_label();
    state.accounts.upsert_and_activate(new_account);
    state.accounts.save(&state.paths.accounts_file())?;

    state.render_dashboard();
    ui::println_ok(&format!(
        "Signed in as {display_user} [{display_kind}]. Banner updated."
    ));
    Ok(())
}

fn cmd_instances(state: &mut AppState) -> Result<(), String> {
    if state.instances.instances.is_empty() {
        println!("No instances found. To create one, type /create");
        return Ok(());
    }

    let accent = state.accent();
    println!();
    ui::println_accent(accent, "Minecraft Instances:");
    let mut items = Vec::with_capacity(state.instances.instances.len() + 1);
    let mut initial_idx = 0usize;

    for (idx, inst) in state.instances.instances.iter().enumerate() {
        let is_active = state.instances.active_instance_id.as_deref() == Some(inst.id.as_str());
        if is_active {
            initial_idx = idx;
        }
        let active_tag = if is_active { " [ACTIVE]" } else { "" };
        println!(
            "  {}. {}  |  MC {}  |  {}{}",
            idx + 1,
            inst.name,
            inst.mc_version,
            inst.loader_summary(),
            active_tag
        );
        items.push(format!(
            "{} — MC {} ({}){active_tag}",
            inst.name,
            inst.mc_version,
            inst.loader_summary()
        ));
    }
    items.push("Cancel (keep current)".to_string());
    println!();

    if let Some(selected) = ui::prompt_select(
        accent,
        "Select an instance to set active (Esc to keep)",
        &items,
        initial_idx,
    )? && selected < state.instances.instances.len()
    {
        let chosen = &state.instances.instances[selected];
        state.instances.active_instance_id = Some(chosen.id.clone());
        let name = chosen.name.clone();
        state.instances.save(&state.paths.instances_file())?;
        state.render_dashboard();
        ui::println_ok(&format!("Active instance set to '{name}'."));
    }

    Ok(())
}

async fn cmd_create(state: &mut AppState) -> Result<(), String> {
    let accent = state.accent();
    println!();
    ui::println_accent(accent, "Create New Minecraft Instance (/create)");

    // 1. Instance Name
    let Some(raw_name) = ui::prompt_line(accent, "1/4 Instance name", None)? else {
        ui::println_dim("Instance creation cancelled.");
        return Ok(());
    };
    let name = raw_name.trim().to_string();
    if name.is_empty() {
        return Err("Instance name cannot be empty.".to_string());
    }

    // 2. Category & Version Selection
    let categories = vec![
        "Release (stable Minecraft versions)".to_string(),
        "Snapshot (latest snapshots & pre-releases)".to_string(),
        "All versions (Release + Snapshot + Old)".to_string(),
    ];
    let Some(cat_idx) = ui::prompt_select(accent, "2/4 Select Minecraft version category", &categories, 0)? else {
        ui::println_dim("Instance creation cancelled.");
        return Ok(());
    };

    ui::println_dim("Fetching Minecraft version_manifest_v2.json...");
    let manifest = mojang::fetch_version_manifest(
        &state.client,
        &state.paths.version_manifest_cache(),
        false,
    )
    .await?;

    let filtered: Vec<mojang::VersionEntry> = manifest
        .versions
        .into_iter()
        .filter(|v| match cat_idx {
            0 => v.version_type == "release",
            1 => v.version_type == "snapshot",
            _ => true,
        })
        .collect();

    if filtered.is_empty() {
        return Err("No Minecraft versions matched the selected category.".to_string());
    }

    let search_filter = ui::prompt_line(
        accent,
        "Filter version by text (or press Enter to browse list)",
        None,
    )?
    .unwrap_or_default()
    .trim()
    .to_ascii_lowercase();

    let matching_versions: Vec<mojang::VersionEntry> = if search_filter.is_empty() {
        filtered
    } else {
        filtered
            .into_iter()
            .filter(|v| v.id.to_ascii_lowercase().contains(&search_filter))
            .collect()
    };

    if matching_versions.is_empty() {
        return Err(format!("No Minecraft versions matched '{search_filter}'."));
    }

    let version_labels: Vec<String> = matching_versions
        .iter()
        .take(150)
        .map(|v| {
            let date = v.release_time.get(..10).unwrap_or(&v.release_time);
            format!("{:<18} [{}]  ({})", v.id, v.version_type, date)
        })
        .collect();

    let Some(ver_idx) = ui::prompt_select(accent, "Select Minecraft version", &version_labels, 0)?
    else {
        ui::println_dim("Instance creation cancelled.");
        return Ok(());
    };
    let mc_version = matching_versions[ver_idx].id.clone();

    // 3. Modloader Selection
    let loader_labels: Vec<String> = ModLoaderKind::ALL
        .iter()
        .map(|l| l.display_name().to_string())
        .collect();
    let Some(loader_idx) = ui::prompt_select(accent, "3/4 Select modloader", &loader_labels, 0)?
    else {
        ui::println_dim("Instance creation cancelled.");
        return Ok(());
    };
    let loader = ModLoaderKind::ALL[loader_idx];

    let loader_version: Option<String> = if loader == ModLoaderKind::Vanilla {
        None
    } else {
        ui::println_dim(&format!(
            "Fetching latest {} versions for MC {mc_version}...",
            loader.display_name()
        ));
        let options = modloaders::fetch_loader_versions(&state.client, loader, &mc_version).await?;
        let rec = options.iter().find(|o| o.recommended).unwrap_or(&options[0]);
        let recommended_ver = rec.version.clone();
        let mode_choices = vec![
            format!("Auto-select recommended ({})", rec.label),
            "Choose specific loader version from list".to_string(),
        ];
        let Some(mode_idx) = ui::prompt_select(
            accent,
            &format!("{} Version Selection", loader.display_name()),
            &mode_choices,
            0,
        )?
        else {
            ui::println_dim("Instance creation cancelled.");
            return Ok(());
        };
        if mode_idx == 0 {
            Some(recommended_ver)
        } else {
            let labels: Vec<String> = options.iter().take(60).map(|o| o.label.clone()).collect();
            let Some(lv_idx) = ui::prompt_select(
                accent,
                &format!("Select {} version", loader.display_name()),
                &labels,
                0,
            )?
            else {
                ui::println_dim("Instance creation cancelled.");
                return Ok(());
            };
            Some(options[lv_idx].version.clone())
        }
    };

    // 4. Confirmation & Isolated Directory Creation
    let slug = state.instances.slugify_unique(&name);
    let inst = Instance {
        id: slug,
        name,
        mc_version,
        loader,
        loader_version,
        created_at_unix: now_unix(),
        last_played_unix: None,
    };

    println!();
    ui::println_accent(accent, "4/4 Instance Summary:");
    println!("  Name     : {}", inst.name);
    println!("  Minecraft: {}", inst.mc_version);
    println!("  Loader   : {}", inst.loader_summary());
    println!("  Directory: {}", inst.instance_dir(&state.paths).display());

    if !ui::prompt_confirm(accent, "Create this instance?", true)? {
        ui::println_dim("Instance creation cancelled.");
        return Ok(());
    }

    inst.ensure_structure(&state.paths)?;
    let inst_name = inst.name.clone();
    let inst_dir = inst.instance_dir(&state.paths);
    state.instances.add_and_select(inst);
    state.instances.save(&state.paths.instances_file())?;

    state.render_dashboard();
    ui::println_ok(&format!(
        "Instance '{inst_name}' created and set active at {}",
        inst_dir.display()
    ));
    ui::println_dim("Type /play to download files and launch, or /mods to install mods.");
    Ok(())
}

async fn cmd_play(state: &mut AppState, arg: &str) -> Result<(), String> {
    if state.instances.instances.is_empty() {
        println!("No instances found. To create one, type /create");
        return Ok(());
    }

    let accent = state.accent();
    let instance_id = if !arg.trim().is_empty() {
        let found = state.instances.find_by_query(arg).ok_or_else(|| {
            format!("Instance '{arg}' not found. Run /instances to see available instances.")
        })?;
        let id = found.id.clone();
        state.instances.active_instance_id = Some(id.clone());
        state.instances.save(&state.paths.instances_file())?;
        id
    } else if let Some(active) = state.instances.active_instance() {
        active.id.clone()
    } else {
        let labels: Vec<String> = state
            .instances
            .instances
            .iter()
            .map(|i| format!("{} — MC {} ({})", i.name, i.mc_version, i.loader_summary()))
            .collect();
        let Some(idx) = ui::prompt_select(accent, "Choose instance to play", &labels, 0)? else {
            return Ok(());
        };
        let id = state.instances.instances[idx].id.clone();
        state.instances.active_instance_id = Some(id.clone());
        state.instances.save(&state.paths.instances_file())?;
        id
    };

    runner::launch_instance(
        &state.client,
        &state.settings,
        &state.paths,
        &mut state.accounts,
        &mut state.instances,
        &instance_id,
        accent,
    )
    .await
}

async fn cmd_mods(state: &mut AppState) -> Result<(), String> {
    let Some(inst) = state.instances.active_instance().cloned() else {
        ui::println_warn("No active instance selected. Use /instances or /create first.");
        return Ok(());
    };

    let accent = state.accent();
    let mods_dir = inst.mods_dir(&state.paths);
    fs::create_dir_all(&mods_dir)
        .map_err(|e| format!("Failed creating mods dir {}: {e}", mods_dir.display()))?;

    if inst.loader == ModLoaderKind::Vanilla {
        ui::println_warn(&format!(
            "Active instance '{}' uses Vanilla. Mods require Fabric, Quilt, Forge, or NeoForge.",
            inst.name
        ));
    }

    loop {
        println!();
        let menu = vec![
            "Search & Install mods (Modrinth)".to_string(),
            "List installed mods".to_string(),
            "Check & Update installed mods (Modrinth)".to_string(),
            "Remove an installed mod".to_string(),
            "Back".to_string(),
        ];
        let title = format!(
            "Mod Manager — {} ({} • {})",
            inst.name,
            inst.mc_version,
            inst.loader.display_name()
        );
        let Some(choice) = ui::prompt_select(accent, &title, &menu, 0)? else {
            break;
        };

        match choice {
            0 => {
                let Some(query) = ui::prompt_line(accent, "Search Modrinth mods", None)? else {
                    continue;
                };
                let q = query.trim();
                if q.is_empty() {
                    continue;
                }
                ui::println_dim("Searching Modrinth API...");
                let res =
                    modrinth::search_mods(&state.client, q, &inst.mc_version, inst.loader, 15)
                        .await?;
                if res.hits.is_empty() {
                    ui::println_warn("No matching mods found for this MC version and loader.");
                    continue;
                }
                let mut labels: Vec<String> = res
                    .hits
                    .iter()
                    .map(|h| {
                        let desc = h.description.chars().take(48).collect::<String>();
                        format!("{} (by {}) — {}... [{} dl]", h.title, h.author, desc, h.downloads)
                    })
                    .collect();
                labels.push("Cancel".to_string());

                if let Some(pick) = ui::prompt_select(
                    accent,
                    &format!("Results ({} total hits)", res.total_hits),
                    &labels,
                    0,
                )? && pick < res.hits.len()
                {
                    let hit = &res.hits[pick];
                    ui::println_dim(&format!("Installing '{}' and dependencies...", hit.title));
                    let installed = modrinth::install_mod_recursive(
                        &state.client,
                        &hit.project_id,
                        &inst.mc_version,
                        inst.loader,
                        &mods_dir,
                        accent,
                    )
                    .await?;
                    if !installed.is_empty() {
                        ui::println_ok(&format!("Installed: {}", installed.join(", ")));
                    }
                }
            }
            1 => {
                let installed = modrinth::list_installed_mods(&mods_dir)?;
                if installed.is_empty() {
                    ui::println_dim("No .jar mods installed in this instance yet.");
                } else {
                    ui::println_accent(accent, &format!("Installed Mods ({}):", installed.len()));
                    for (i, m) in installed.iter().enumerate() {
                        println!(
                            "  {:>2}. {} ({:.1} KB)",
                            i + 1,
                            m.filename,
                            m.size_bytes as f64 / 1024.0
                        );
                    }
                }
            }
            2 => {
                ui::println_dim("Checking Modrinth for mod updates via SHA-1...");
                let plans = modrinth::check_mod_updates(
                    &state.client,
                    &mods_dir,
                    &inst.mc_version,
                    inst.loader,
                )
                .await?;
                if plans.is_empty() {
                    ui::println_ok("All installed mods are up to date!");
                } else {
                    ui::println_accent(accent, &format!("Available updates ({}):", plans.len()));
                    for p in &plans {
                        println!(
                            "  • {}  ->  {} ({})",
                            p.old_mod.filename, p.new_file.filename, p.new_version.version_number
                        );
                    }
                    if ui::prompt_confirm(accent, "Download and apply all updates?", true)? {
                        let count =
                            modrinth::apply_mod_updates(&state.client, &mods_dir, plans, accent)
                                .await?;
                        ui::println_ok(&format!("Updated {count} mod(s)."));
                    }
                }
            }
            3 => {
                let installed = modrinth::list_installed_mods(&mods_dir)?;
                if installed.is_empty() {
                    ui::println_dim("No mods to remove.");
                    continue;
                }
                let mut labels: Vec<String> = installed
                    .iter()
                    .map(|m| format!("{} ({:.1} KB)", m.filename, m.size_bytes as f64 / 1024.0))
                    .collect();
                labels.push("Cancel".to_string());
                if let Some(idx) = ui::prompt_select(accent, "Select mod to remove", &labels, 0)?
                    && idx < installed.len()
                {
                    let target = &installed[idx];
                    if ui::prompt_confirm(
                        accent,
                        &format!("Delete {}?", target.filename),
                        false,
                    )? {
                        fs::remove_file(&target.path)
                            .map_err(|e| format!("Failed deleting mod: {e}"))?;
                        ui::println_ok(&format!("Removed {}.", target.filename));
                    }
                }
            }
            _ => break,
        }
    }

    Ok(())
}

fn cmd_settings(state: &mut AppState) -> Result<(), String> {
    loop {
        let accent = state.accent();
        let ram_info = query_system_ram();
        println!();
        let menu = vec![
            format!("Theme / Accent Color  [{}]", state.settings.accent_color.name()),
            format!(
                "RAM Allocation        [-Xms{}M / -Xmx{}M | System: {} MB free / {} MB total]",
                state.settings.ram_min_mb,
                state.settings.ram_max_mb,
                ram_info.available_mb,
                ram_info.total_mb
            ),
            format!("GPU Selection         [{}]", state.settings.gpu_mode.name()),
            format!("Java / JVM Mode       [{}]", state.settings.java_mode.name()),
            format!(
                "Advanced (Client ID / GitHub Repo)"
            ),
            "Back".to_string(),
        ];

        let Some(choice) = ui::prompt_select(accent, "Launcher Settings (/settings)", &menu, 0)?
        else {
            break;
        };

        match choice {
            0 => {
                let colors: Vec<String> = AccentColor::ALL
                    .iter()
                    .map(|c| {
                        let mark = if *c == state.settings.accent_color {
                            " (current)"
                        } else {
                            ""
                        };
                        format!("{}{mark}", c.name())
                    })
                    .collect();
                let current_idx = AccentColor::ALL
                    .iter()
                    .position(|c| *c == state.settings.accent_color)
                    .unwrap_or(0);
                if let Some(idx) =
                    ui::prompt_select(accent, "Select Theme / Accent Color", &colors, current_idx)?
                {
                    state.settings.accent_color = AccentColor::ALL[idx];
                    state.settings.save(&state.paths.settings_file())?;
                    state.render_dashboard();
                    ui::println_ok(&format!(
                        "Accent color changed to {}.",
                        state.settings.accent_color.name()
                    ));
                }
            }
            1 => {
                let ram_choices = vec![
                    "2048 MB (2 GB) — Lightweight / Vanilla".to_string(),
                    "4096 MB (4 GB) — Recommended for most modpacks".to_string(),
                    "6144 MB (6 GB) — Medium/Heavy modpacks".to_string(),
                    "8192 MB (8 GB) — Heavy modpacks & shaders".to_string(),
                    "Custom (-Xms and -Xmx in MB)".to_string(),
                    "Cancel".to_string(),
                ];
                let title = format!(
                    "RAM Allocation (System RAM: {} MB total, {} MB available)",
                    ram_info.total_mb, ram_info.available_mb
                );
                if let Some(idx) = ui::prompt_select(accent, &title, &ram_choices, 1)? {
                    let (new_min, new_max) = match idx {
                        0 => (512, 2048),
                        1 => (1024, 4096),
                        2 => (1024, 6144),
                        3 => (2048, 8192),
                        4 => {
                            let cur_max = state.settings.ram_max_mb.to_string();
                            let Some(max_str) =
                                ui::prompt_line(accent, "Max RAM (-Xmx in MB)", Some(&cur_max))?
                            else {
                                continue;
                            };
                            let max_mb: u64 = max_str
                                .trim()
                                .parse()
                                .map_err(|_| "Invalid number for Max RAM (MB).".to_string())?;
                            if max_mb < 512 {
                                return Err("Max RAM must be at least 512 MB.".to_string());
                            }
                            if max_mb > ram_info.total_mb {
                                return Err(format!(
                                    "Max RAM ({max_mb} MB) exceeds system total RAM ({} MB).",
                                    ram_info.total_mb
                                ));
                            }
                            let cur_min = state.settings.ram_min_mb.min(max_mb).to_string();
                            let Some(min_str) =
                                ui::prompt_line(accent, "Min RAM (-Xms in MB)", Some(&cur_min))?
                            else {
                                continue;
                            };
                            let min_mb: u64 = min_str
                                .trim()
                                .parse()
                                .map_err(|_| "Invalid number for Min RAM (MB).".to_string())?;
                            if min_mb < 256 || min_mb > max_mb {
                                return Err(format!(
                                    "Min RAM must be between 256 MB and Max RAM ({max_mb} MB)."
                                ));
                            }
                            (min_mb, max_mb)
                        }
                        _ => continue,
                    };
                    if new_max > ram_info.total_mb {
                        ui::println_warn(&format!(
                            "Warning: Selected {new_max} MB exceeds total physical RAM ({} MB).",
                            ram_info.total_mb
                        ));
                    }
                    state.settings.ram_min_mb = new_min;
                    state.settings.ram_max_mb = new_max;
                    state.settings.save(&state.paths.settings_file())?;
                    ui::println_ok(&format!(
                        "RAM allocation updated: -Xms{new_min}M -Xmx{new_max}M"
                    ));
                }
            }
            2 => {
                let gpus: Vec<String> = GpuMode::ALL
                    .iter()
                    .map(|g| {
                        let mark = if *g == state.settings.gpu_mode {
                            " (current)"
                        } else {
                            ""
                        };
                        format!("{}{mark}", g.name())
                    })
                    .collect();
                let current_idx = GpuMode::ALL
                    .iter()
                    .position(|g| *g == state.settings.gpu_mode)
                    .unwrap_or(0);
                if let Some(idx) =
                    ui::prompt_select(accent, "Select GPU Preference", &gpus, current_idx)?
                {
                    state.settings.gpu_mode = GpuMode::ALL[idx];
                    state.settings.save(&state.paths.settings_file())?;
                    ui::println_ok(&format!(
                        "GPU selection set to {}.",
                        state.settings.gpu_mode.name()
                    ));
                }
            }
            3 => {
                let modes: Vec<String> = JavaMode::ALL
                    .iter()
                    .map(|m| {
                        let mark = if *m == state.settings.java_mode {
                            " (current)"
                        } else {
                            ""
                        };
                        format!("{}{mark}", m.name())
                    })
                    .collect();
                let current_idx = JavaMode::ALL
                    .iter()
                    .position(|m| *m == state.settings.java_mode)
                    .unwrap_or(0);
                if let Some(idx) =
                    ui::prompt_select(accent, "Select Java / JVM Mode", &modes, current_idx)?
                {
                    let selected_mode = JavaMode::ALL[idx];
                    state.settings.java_mode = selected_mode;
                    if selected_mode == JavaMode::Manual {
                        let default_path = state.settings.custom_java_path.as_deref();
                        let bin_hint = if cfg!(target_os = "windows") {
                            "Path to java.exe / javaw.exe"
                        } else {
                            "Path to java binary"
                        };
                        if let Some(p) = ui::prompt_line(accent, bin_hint, default_path)? {
                            let clean = p.trim().trim_matches('"').to_string();
                            if !clean.is_empty() {
                                if !Path::new(&clean).is_file() {
                                    ui::println_warn(&format!(
                                        "Warning: file not found at {clean} (saved anyway)."
                                    ));
                                }
                                state.settings.custom_java_path = Some(clean);
                            }
                        }
                        let cur_args = state.settings.custom_jvm_args.join(" ");
                        if let Some(args_line) = ui::prompt_line(
                            accent,
                            "Custom JVM arguments (space-separated)",
                            Some(&cur_args),
                        )? {
                            state.settings.custom_jvm_args = args_line
                                .split_whitespace()
                                .map(|s| s.to_string())
                                .collect();
                        }
                    }
                    state.settings.save(&state.paths.settings_file())?;
                    ui::println_ok(&format!(
                        "Java / JVM mode saved ({}).",
                        state.settings.java_mode.name()
                    ));
                }
            }
            4 => {
                let cid_cur = state.settings.msa_client_id.clone();
                if let Some(cid) =
                    ui::prompt_line(accent, "Microsoft Azure Client ID", Some(&cid_cur))?
                    && !cid.trim().is_empty()
                {
                    state.settings.msa_client_id = cid.trim().to_string();
                }
                let repo_cur = state.settings.github_repo.clone();
                if let Some(repo) = ui::prompt_line(
                    accent,
                    "GitHub Updates Repo (owner/repo)",
                    Some(&repo_cur),
                )? && !repo.trim().is_empty()
                {
                    state.settings.github_repo = repo.trim().to_string();
                }
                state.settings.save(&state.paths.settings_file())?;
                ui::println_ok("Advanced settings saved.");
            }
            _ => break,
        }
    }

    state.render_dashboard();
    Ok(())
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn parse_semver_tuple(raw: &str) -> (u64, u64, u64) {
    let clean = raw.trim().trim_start_matches('v').split('-').next().unwrap_or("0");
    let mut parts = clean.split('.').filter_map(|p| p.parse::<u64>().ok());
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

async fn cmd_update(state: &mut AppState) -> Result<(), String> {
    let accent = state.accent();
    let current_ver = env!("CARGO_PKG_VERSION");
    let repo = state.settings.github_repo.trim();

    println!();
    ui::println_accent(accent, "Launcher Self-Update (/update)");
    ui::println_dim(&format!("Current version: v{current_ver}"));
    ui::println_dim(&format!("Checking GitHub Releases for '{repo}'..."));

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = state
        .client
        .get(&url)
        .header("User-Agent", "mc-cli-launcher")
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed contacting GitHub Releases API: {e}"))?;

    if resp.status().as_u16() == 404 {
        ui::println_warn(&format!(
            "No published GitHub releases found for '{repo}' (HTTP 404)."
        ));
        ui::println_dim("You can configure a custom owner/repo in /settings -> Advanced.");
        return Ok(());
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let latest_tuple = parse_semver_tuple(&release.tag_name);
    let current_tuple = parse_semver_tuple(current_ver);

    if latest_tuple <= current_tuple {
        ui::println_ok(&format!(
            "You are already on the latest version (v{current_ver} >= {}).",
            release.tag_name
        ));
        return Ok(());
    }

    ui::println_ok(&format!(
        "New release available: {} ({})",
        release.tag_name,
        release.name.as_deref().unwrap_or("")
    ));
    if let Some(html) = &release.html_url {
        ui::println_dim(&format!("Release page: {html}"));
    }
    if let Some(body) = &release.body {
        let preview: Vec<&str> = body.lines().take(6).collect();
        if !preview.is_empty() {
            println!("{}", preview.join("\n"));
        }
    }

    let target_asset = release.assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        if cfg!(target_os = "windows") {
            lower.ends_with(".exe")
                && (lower.contains("windows") || lower.contains("win"))
                && !lower.contains("setup")
                && !lower.contains("installer")
        } else if cfg!(target_os = "linux") {
            lower.contains("linux")
                && !lower.ends_with(".sha256")
                && !lower.ends_with(".appimage")
                && !lower.ends_with(".pkg.tar.zst")
                && !lower.ends_with(".tar.gz")
        } else {
            lower.contains("macos") || lower.contains("darwin")
        }
    });

    let Some(asset) = target_asset else {
        ui::println_warn("No matching binary asset found in release for this OS.");
        return Ok(());
    };

    if !ui::prompt_confirm(
        accent,
        &format!("Download and install {} ({:.2} MB)?", asset.name, asset.size as f64 / 1_048_576.0),
        true,
    )? {
        return Ok(());
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Cannot resolve current executable path: {e}"))?;
    let download_tmp = current_exe.with_extension("new");

    let mut dl_resp = state
        .client
        .get(&asset.browser_download_url)
        .header("User-Agent", "mc-cli-launcher")
        .send()
        .await
        .map_err(|e| format!("Failed downloading update: {e}"))?;

    if !dl_resp.status().is_success() {
        return Err(format!("Update download returned HTTP {}", dl_resp.status()));
    }

    let total = dl_resp.content_length().unwrap_or(asset.size);
    let mut file = fs::File::create(&download_tmp)
        .map_err(|e| format!("Cannot write update binary {}: {e}", download_tmp.display()))?;
    let mut written = 0u64;
    while let Some(chunk) = dl_resp
        .chunk()
        .await
        .map_err(|e| format!("Update stream error: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Write error: {e}"))?;
        written += chunk.len() as u64;
        let pct = if total > 0 {
            ((written * 100) / total).min(100) as u8
        } else {
            50
        };
        ui::draw_loading_line(accent, "Updating", pct, &asset.name);
    }
    drop(file);
    println!();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&download_tmp)
            .map_err(|e| format!("Metadata error: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&download_tmp, perms)
            .map_err(|e| format!("Failed setting executable permission: {e}"))?;
    }

    let backup_exe = current_exe.with_extension("old");
    if backup_exe.exists() {
        let _ = fs::remove_file(&backup_exe);
    }
    fs::rename(&current_exe, &backup_exe)
        .map_err(|e| format!("Failed moving current executable: {e}"))?;
    if let Err(err) = fs::rename(&download_tmp, &current_exe) {
        let _ = fs::rename(&backup_exe, &current_exe);
        return Err(format!("Failed replacing executable: {err}"));
    }

    ui::println_ok(&format!(
        "Updated to {}! Please restart the launcher to run the new version.",
        release.tag_name
    ));
    Ok(())
}
