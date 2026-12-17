mod auth;
mod commands;
mod java;
mod modloaders;
mod modrinth;
mod mojang;
mod profiles;
mod runner;
mod settings;
mod ui;

use std::time::Duration;

use commands::{AppState, CommandOutcome, dispatch_command};
use profiles::{AccountsStore, InstancesStore, LauncherPaths};
use settings::Settings;

async fn animate_to(accent: crossterm::style::Color, from_pct: u8, to_pct: u8, detail: &str) {
    let mut p = from_pct;
    while p < to_pct {
        p = (p + 3).min(to_pct);
        ui::draw_loading_line(accent, "Loading", p, detail);
        tokio::time::sleep(Duration::from_millis(22)).await;
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("mc-cli-launcher {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if let Err(err) = run_launcher().await {
        ui::println_err(&format!("Fatal error: {err}"));
        std::process::exit(1);
    }
}

async fn run_launcher() -> Result<(), String> {
    // Cleanup old self-update backup if present
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old");
        if old.is_file() {
            let _ = std::fs::remove_file(old);
        }
    }

    let paths = LauncherPaths::resolve();
    paths.ensure_dirs()?;

    let settings = match Settings::load_or_create(&paths.settings_file()) {
        Ok(s) => s,
        Err(err) => {
            ui::println_warn(&format!("{err}; falling back to defaults."));
            Settings::default()
        }
    };
    let accent = settings.accent_color.to_crossterm_color();

    // Step 1: Boot Screen
    ui::print_boot_header(accent);
    tokio::time::sleep(Duration::from_millis(160)).await;
    ui::print_boot_core(accent);
    tokio::time::sleep(Duration::from_millis(140)).await;

    ui::draw_loading_line(accent, "Loading", 4, "Initializing directories...");
    animate_to(accent, 4, 22, "Checking configuration...").await;

    // Step 2: Load profiles & settings
    let accounts = AccountsStore::load_or_default(&paths.accounts_file())?;
    let instances = InstancesStore::load_or_default(&paths.instances_file())?;
    let _ram = settings::query_system_ram();
    animate_to(accent, 22, 46, "Checking version cache...").await;

    // Step 3: Build HTTP client & check version manifest cache
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed initializing HTTP client: {e}"))?;

    let manifest_cache = paths.version_manifest_cache();
    if !manifest_cache.is_file() {
        let quick_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| client.clone());
        let _ = mojang::fetch_version_manifest(&quick_client, &manifest_cache, false).await;
    }
    animate_to(accent, 46, 70, "Scanning Java runtimes...").await;

    // Step 4: Check available Java runtimes
    let javas = java::find_local_javas(&paths);
    let java_note = if javas.is_empty() {
        "No local Java (auto-download ready)".to_string()
    } else {
        let majors: Vec<String> = javas.iter().map(|(_, m)| format!("Java {m}")).collect();
        format!("Detected: {}", majors.join(", "))
    };
    animate_to(accent, 70, 88, &java_note).await;

    // Step 5: Check active account session
    let session_note = match accounts.active_account() {
        Some(acc) => format!("Session: {} [{}]", acc.username, acc.kind_label()),
        None => "No active account (/auth)".to_string(),
    };
    animate_to(accent, 88, 100, &session_note).await;
    tokio::time::sleep(Duration::from_millis(120)).await;

    ui::finish_boot_and_wait_enter(accent)?;

    let mut state = AppState {
        paths,
        settings,
        accounts,
        instances,
        client,
        history: Vec::new(),
    };

    state.render_dashboard();

    // Interactive command loop
    loop {
        let accent_now = state.accent();
        let line = ui::read_command_line(accent_now, &state.history)?;
        if line.trim().is_empty() {
            continue;
        }
        match dispatch_command(&mut state, &line).await {
            CommandOutcome::Continue => {}
            CommandOutcome::Exit => {
                ui::println_dim("Goodbye!");
                break;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_offline_uuid_matches_mojang_v3() {
        // Known Mojang OfflinePlayer:Notch MD5 UUIDv3: b50ad385-829d-3141-a216-7e7d7539ba7f
        assert_eq!(
            auth::offline_uuid("Notch"),
            "b50ad385829d3141a2167e7d7539ba7f"
        );
    }

    #[test]
    fn test_maven_coords_to_rel_path() {
        assert_eq!(
            mojang::maven_coords_to_rel_path("net.fabricmc:fabric-loader:0.16.9"),
            Some("net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar".to_string())
        );
        assert_eq!(
            mojang::maven_coords_to_rel_path("org.lwjgl:lwjgl:3.3.3:natives-windows"),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar".to_string())
        );
        assert_eq!(
            mojang::maven_coords_to_rel_path("net.neoforged:fancymodloader:4.0.24@jar"),
            Some("net/neoforged/fancymodloader/4.0.24/fancymodloader-4.0.24.jar".to_string())
        );
    }

    #[test]
    fn test_java_version_parsing() {
        let java8 = "java version \"1.8.0_411\"\nJava(TM) SE Runtime Environment";
        assert_eq!(java::parse_java_major_from_output(java8), Some(8));

        let java17 = "openjdk version \"17.0.12\" 2024-07-16";
        assert_eq!(java::parse_java_major_from_output(java17), Some(17));

        let java21 = "openjdk version \"21.0.5\" 2024-10-15 LTS";
        assert_eq!(java::parse_java_major_from_output(java21), Some(21));
    }

    #[test]
    fn test_infer_java_major() {
        assert_eq!(java::infer_java_major_from_mc_version("1.12.2"), 8);
        assert_eq!(java::infer_java_major_from_mc_version("1.16.5"), 8);
        assert_eq!(java::infer_java_major_from_mc_version("1.17.1"), 16);
        assert_eq!(java::infer_java_major_from_mc_version("1.20.1"), 17);
        assert_eq!(java::infer_java_major_from_mc_version("1.20.5"), 21);
        assert_eq!(java::infer_java_major_from_mc_version("1.21.4"), 21);
    }

    #[test]
    fn test_progress_bar_width_is_constant() {
        for pct in [0, 22, 50, 77, 100] {
            let (f, e) = ui::render_progress_bar(pct, 16);
            assert_eq!(f.chars().count() + e.chars().count(), 32);
        }
    }

    #[test]
    fn test_instances_slugify_and_empty_query() {
        let mut store = InstancesStore::default();
        assert!(store.find_by_query("1").is_none());
        let s1 = store.slugify_unique("Survival Pack!");
        assert_eq!(s1, "survival-pack");
        store.add_and_select(profiles::Instance {
            id: s1.clone(),
            name: "Survival Pack!".to_string(),
            mc_version: "1.21.1".to_string(),
            loader: profiles::ModLoaderKind::Fabric,
            loader_version: Some("0.16.9".to_string()),
            created_at_unix: 0,
            last_played_unix: None,
        });
        let s2 = store.slugify_unique("Survival Pack!");
        assert_eq!(s2, "survival-pack-2");
        assert_eq!(
            store.find_by_query("1").map(|i| i.id.as_str()),
            Some("survival-pack")
        );
        assert_eq!(
            store.find_by_query("Survival Pack!").map(|i| i.id.as_str()),
            Some("survival-pack")
        );
    }
}
