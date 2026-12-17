use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::SystemTime;

use crossterm::style::Color;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::auth;
use crate::java;
use crate::modloaders;
use crate::mojang::{
    self, DownloadTask, collect_libraries, download_assets_for_version,
    download_many_with_progress, evaluate_rules, extract_natives, resolve_merged_version_json,
};
use crate::profiles::{Account, AccountKind, AccountsStore, InstancesStore, LauncherPaths};
use crate::settings::{GpuMode, JavaMode, Settings};
use crate::ui;

pub async fn launch_instance(
    client: &reqwest::Client,
    settings: &Settings,
    paths: &LauncherPaths,
    accounts: &mut AccountsStore,
    instances: &mut InstancesStore,
    instance_id: &str,
    accent: Color,
) -> Result<(), String> {
    let instance = instances
        .instances
        .iter()
        .find(|i| i.id == instance_id)
        .cloned()
        .ok_or_else(|| "Selected instance not found.".to_string())?;

    instance.ensure_structure(paths)?;
    let instance_dir = instance.instance_dir(paths);
    let natives_dir = instance.natives_dir(paths);

    // 1. Account verification / refresh
    if accounts.active_account().is_none() {
        ui::println_warn("No active account selected.");
        let name = ui::prompt_line(accent, "Enter offline nickname (or Esc to cancel and run /auth)", None)?
            .ok_or_else(|| "Launch cancelled. Sign in using /auth first.".to_string())?;
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Username cannot be empty. Run /auth first.".to_string());
        }
        let acc = auth::sign_in_offline(trimmed);
        accounts.upsert_and_activate(acc);
        accounts.save(&paths.accounts_file())?;
    }

    let mut authlib_agent_path: Option<PathBuf> = None;
    if let Some(active) = accounts.active_account_mut() {
        match &active.kind {
            AccountKind::Microsoft { .. } => {
                ui::println_dim("Checking Microsoft session...");
                if auth::refresh_microsoft_if_needed(client, &settings.msa_client_id, active).await?
                {
                    ui::println_ok("Microsoft token refreshed.");
                }
            }
            AccountKind::ElyBy { .. } => {
                ui::println_dim("Validating Ely.by session...");
                auth::validate_or_refresh_ely_by(client, active).await?;
                let agent =
                    auth::ensure_authlib_injector(client, &paths.authlib_injector_path(), accent)
                        .await?;
                authlib_agent_path = Some(agent);
            }
            AccountKind::Offline => {}
        }
    }
    accounts.save(&paths.accounts_file())?;
    let active_account: Account = accounts
        .active_account()
        .cloned()
        .ok_or_else(|| "Missing active account".to_string())?;

    println!();
    ui::println_accent(
        accent,
        &format!(
            "Preparing {} ({} • {})...",
            instance.name,
            instance.mc_version,
            instance.loader_summary()
        ),
    );

    // 2. Ensure loader profile JSON exists (and run Forge/NeoForge installer if needed)
    let profile_id = modloaders::ensure_loader_installed(
        client,
        settings,
        paths,
        &instance.mc_version,
        instance.loader,
        instance.loader_version.as_deref(),
        accent,
    )
    .await?;

    // 3. Resolve merged VersionJson
    let version =
        resolve_merged_version_json(client, paths, &profile_id, &instance.mc_version).await?;

    // 4. Download Vanilla client jar + libraries
    let resolved_libs = collect_libraries(paths, &version);
    let mut core_tasks = resolved_libs.download_tasks;

    let client_jar_path = paths
        .versions_dir()
        .join(&instance.mc_version)
        .join(format!("{}.jar", instance.mc_version));
    if let Some(dl) = &version.downloads
        && let Some(client_art) = &dl.client
    {
        core_tasks.push(DownloadTask {
            url: client_art.url.clone(),
            dest: client_jar_path.clone(),
            sha1: client_art.sha1.clone(),
            label: format!("{}.jar", instance.mc_version),
        });
    }

    let mut logging_xml_path: Option<PathBuf> = None;
    let mut logging_arg_tmpl: Option<String> = None;
    if let Some(logging) = &version.logging
        && let Some(cli_log) = &logging.client
        && let Some(file) = &cli_log.file
    {
        let log_dest = paths.assets_dir().join("log_configs").join(&file.id);
        logging_xml_path = Some(log_dest.clone());
        logging_arg_tmpl = cli_log.argument.clone();
        core_tasks.push(DownloadTask {
            url: file.url.clone(),
            dest: log_dest,
            sha1: file.sha1.clone(),
            label: file.id.clone(),
        });
    }

    download_many_with_progress(client, core_tasks, accent, "Libraries").await?;

    // 5. Download assets
    let assets_index_id = download_assets_for_version(client, paths, &version, accent).await?;

    // 6. Extract natives
    ui::println_dim("Extracting native libraries...");
    extract_natives(&resolved_libs.native_jars, &natives_dir)?;

    // 7. Resolve Java binary
    let required_java = java::detect_required_java_major(&version, &instance.mc_version);
    let java_bin =
        java::ensure_java_for_launch(settings, paths, client, required_java, accent).await?;

    // 8. Build classpath
    let main_class = version
        .main_class
        .clone()
        .unwrap_or_else(|| "net.minecraft.client.main.Main".to_string());

    let mut cp_entries = resolved_libs.classpath;
    let uses_bootstrap_launcher = main_class.contains("BootstrapLauncher");
    if !uses_bootstrap_launcher && client_jar_path.is_file() {
        cp_entries.push(client_jar_path.clone());
    }

    let sep = if cfg!(target_os = "windows") { ";" } else { ":" };
    let classpath_str = cp_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(sep);

    // 9. Build placeholders map
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("${auth_player_name}", active_account.username.clone());
    vars.insert("${version_name}", profile_id.clone());
    vars.insert(
        "${game_directory}",
        instance_dir.to_string_lossy().to_string(),
    );
    vars.insert(
        "${assets_root}",
        paths.assets_dir().to_string_lossy().to_string(),
    );
    vars.insert("${assets_index_name}", assets_index_id);
    vars.insert("${auth_uuid}", active_account.uuid.clone());
    vars.insert(
        "${auth_access_token}",
        active_account.access_token().to_string(),
    );
    vars.insert("${user_type}", active_account.user_type().to_string());
    vars.insert(
        "${version_type}",
        version
            .version_type
            .clone()
            .unwrap_or_else(|| "release".to_string()),
    );
    vars.insert(
        "${natives_directory}",
        natives_dir.to_string_lossy().to_string(),
    );
    vars.insert("${launcher_name}", "mc-cli-launcher".to_string());
    vars.insert(
        "${launcher_version}",
        env!("CARGO_PKG_VERSION").to_string(),
    );
    vars.insert("${classpath}", classpath_str);
    vars.insert(
        "${library_directory}",
        paths.libraries_dir().to_string_lossy().to_string(),
    );
    vars.insert("${classpath_separator}", sep.to_string());
    vars.insert("${user_properties}", "{}".to_string());
    vars.insert("${clientid}", settings.msa_client_id.clone());
    let xuid = match &active_account.kind {
        AccountKind::Microsoft { xuid, .. } => xuid.clone().unwrap_or_else(|| "0".to_string()),
        _ => "0".to_string(),
    };
    vars.insert("${auth_xuid}", xuid);

    // 10. Assemble JVM and Game arguments
    let mut jvm_args: Vec<String> = Vec::new();
    jvm_args.push(format!("-Xms{}M", settings.ram_min_mb));
    jvm_args.push(format!("-Xmx{}M", settings.ram_max_mb));

    if let Some(agent_jar) = authlib_agent_path {
        jvm_args.push(format!("-javaagent:{}=ely.by", agent_jar.display()));
    }

    if settings.java_mode == JavaMode::Manual {
        for arg in &settings.custom_jvm_args {
            let trimmed = arg.trim();
            if !trimmed.is_empty()
                && !trimmed.starts_with("-Xmx")
                && !trimmed.starts_with("-Xms")
            {
                jvm_args.push(trimmed.to_string());
            }
        }
    }

    if let Some(args) = &version.arguments {
        let mut parsed_jvm = evaluate_arg_list(&args.jvm, &vars);
        if !parsed_jvm.iter().any(|a| a.starts_with("-Djava.library.path=")) {
            jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
        }
        jvm_args.append(&mut parsed_jvm);
    } else {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.display()));
        jvm_args.push("-cp".to_string());
        jvm_args.push(vars.get("${classpath}").cloned().unwrap_or_default());
    }

    if let (Some(log_path), Some(arg_tmpl)) = (logging_xml_path, logging_arg_tmpl)
        && log_path.is_file()
    {
        jvm_args.push(arg_tmpl.replace("${path}", &log_path.to_string_lossy()));
    }

    let mut game_args: Vec<String> = Vec::new();
    if let Some(args) = &version.arguments {
        game_args.extend(evaluate_arg_list(&args.game, &vars));
    } else if let Some(legacy_str) = &version.minecraft_arguments {
        for token in legacy_str.split_whitespace() {
            game_args.push(substitute_vars(token, &vars));
        }
    }

    // 11. Spawn process with GPU hints & capture logs
    let mut cmd = Command::new(&java_bin);
    cmd.current_dir(&instance_dir)
        .args(&jvm_args)
        .arg(&main_class)
        .args(&game_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let gpu_note = apply_gpu_preferences(&mut cmd, settings.gpu_mode, &java_bin);

    ui::println_dim(&format!("Java     : {}", java_bin.display()));
    ui::println_dim(&format!(
        "Memory   : -Xms{}M -Xmx{}M",
        settings.ram_min_mb, settings.ram_max_mb
    ));
    ui::println_dim(&format!("GPU      : {gpu_note}"));
    ui::println_accent(accent, "Launching Minecraft...");
    println!();

    instances.mark_played(&instance.id);
    let _ = instances.save(&paths.instances_file());

    let launch_time = SystemTime::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed starting Java process {}: {e}", java_bin.display()))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(bool, String)>();

    if let Some(out_stream) = stdout {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(out_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_out.send((false, line));
            }
        });
    }

    if let Some(err_stream) = stderr {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(err_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_err.send((true, line));
            }
        });
    }
    drop(tx);

    let mut recent_lines: VecDeque<String> = VecDeque::with_capacity(260);
    while let Some((is_err, line)) = rx.recv().await {
        if recent_lines.len() >= 250 {
            recent_lines.pop_front();
        }
        recent_lines.push_back(line.clone());

        if is_err || line.contains("ERROR") || line.contains("FATAL") || line.contains("Exception") {
            ui::println_err(&format!("[MC/ERR] {line}"));
        } else if line.contains("WARN") {
            ui::println_warn(&format!("[MC/WRN] {line}"));
        } else {
            println!("[MC] {line}");
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for Minecraft process: {e}"))?;

    println!();
    if status.success() {
        ui::println_ok("Minecraft exited cleanly (code 0).");
    } else {
        let code = status.code().unwrap_or(-1);
        analyze_and_report_crash(&instance_dir, code, &recent_lines, launch_time, accent);
    }

    Ok(())
}

fn evaluate_arg_list(raw: &[Value], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw {
        match item {
            Value::String(s) => out.push(substitute_vars(s, vars)),
            Value::Object(obj) => {
                let rules: Vec<mojang::RuleEntry> = obj
                    .get("rules")
                    .and_then(|r| serde_json::from_value(r.clone()).ok())
                    .unwrap_or_default();
                if !evaluate_rules(&rules) {
                    continue;
                }
                match obj.get("value") {
                    Some(Value::String(s)) => out.push(substitute_vars(s, vars)),
                    Some(Value::Array(arr)) => {
                        for elem in arr {
                            if let Some(s) = elem.as_str() {
                                out.push(substitute_vars(s, vars));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

fn substitute_vars(input: &str, vars: &HashMap<&str, String>) -> String {
    let mut s = input.to_string();
    for (k, v) in vars {
        if s.contains(k) {
            s = s.replace(k, v);
        }
    }
    s
}

fn apply_gpu_preferences(cmd: &mut Command, gpu_mode: GpuMode, java_bin: &Path) -> String {
    #[cfg(target_os = "linux")]
    {
        let _ = java_bin;
        match gpu_mode {
            GpuMode::Auto => "Auto (no GPU override env vars)".to_string(),
            GpuMode::Discrete => {
                cmd.env("__NV_PRIME_RENDER_OFFLOAD", "1");
                cmd.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
                cmd.env("__VK_LAYER_NV_optimus", "NVIDIA_only");
                cmd.env("DRI_PRIME", "1");
                "Discrete (__NV_PRIME_RENDER_OFFLOAD=1, DRI_PRIME=1)".to_string()
            }
            GpuMode::Integrated => {
                cmd.env("DRI_PRIME", "0");
                cmd.env("__NV_PRIME_RENDER_OFFLOAD", "0");
                "Integrated (DRI_PRIME=0)".to_string()
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let java_str = java_bin.to_string_lossy().to_string();
        let reg_key = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
        match gpu_mode {
            GpuMode::Auto => {
                let _ = std::process::Command::new("reg")
                    .args(["delete", reg_key, "/v", &java_str, "/f"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                "Auto (system default)".to_string()
            }
            GpuMode::Discrete => {
                cmd.env("SHIM_MCCOMPAT", "0x800000001");
                // ABOVE_NORMAL_PRIORITY_CLASS (0x00008000)
                cmd.creation_flags(0x0000_8000);
                let _ = std::process::Command::new("reg")
                    .args([
                        "add",
                        reg_key,
                        "/v",
                        &java_str,
                        "/t",
                        "REG_SZ",
                        "/d",
                        "GpuPreference=2;",
                        "/f",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                "Discrete (Windows GpuPreference=2 + SHIM_MCCOMPAT + AboveNormal priority)"
                    .to_string()
            }
            GpuMode::Integrated => {
                let _ = std::process::Command::new("reg")
                    .args([
                        "add",
                        reg_key,
                        "/v",
                        &java_str,
                        "/t",
                        "REG_SZ",
                        "/d",
                        "GpuPreference=1;",
                        "/f",
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                "Integrated (Windows GpuPreference=1)".to_string()
            }
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (cmd, java_bin);
        format!("{} (platform default)", gpu_mode.short_label())
    }
}

fn analyze_and_report_crash(
    instance_dir: &Path,
    exit_code: i32,
    recent_lines: &VecDeque<String>,
    launch_time: SystemTime,
    accent: Color,
) {
    ui::println_err(&format!(
        "═══════════════════════════════════════════════════════════════"
    ));
    ui::println_err(&format!("Minecraft crashed / exited with code {exit_code}!"));

    let mut report_text = String::new();
    let crash_dir = instance_dir.join("crash-reports");
    let mut latest_crash: Option<(SystemTime, PathBuf)> = None;

    if let Ok(entries) = fs::read_dir(&crash_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && modified >= launch_time
            {
                let replace = latest_crash
                    .as_ref()
                    .map(|(t, _)| modified > *t)
                    .unwrap_or(true);
                if replace {
                    latest_crash = Some((modified, p));
                }
            }
        }
    }

    if let Some((_, ref crash_path)) = latest_crash {
        ui::println_accent(
            accent,
            &format!("Crash report saved at: {}", crash_path.display()),
        );
        if let Ok(txt) = fs::read_to_string(crash_path) {
            report_text = txt;
        }
    }

    let combined_log = format!(
        "{}\n{}",
        report_text,
        recent_lines.iter().cloned().collect::<Vec<_>>().join("\n")
    );
    let lower = combined_log.to_ascii_lowercase();

    let mut hints = Vec::new();
    if lower.contains("unsupportedclassversionerror") || lower.contains("compiled by a more recent version of the java runtime") {
        hints.push("Incompatible Java version detected (UnsupportedClassVersionError). Switch Java Mode to Auto or select the proper JDK/JRE in /settings.");
    }
    if lower.contains("outofmemoryerror") || lower.contains("java heap space") || lower.contains("gc overhead limit exceeded") {
        hints.push("Minecraft ran out of memory (OutOfMemoryError). Increase RAM (-Xmx) in /settings.");
    }
    if lower.contains("mixinapplyerror") || lower.contains("mixinprepareerror") {
        hints.push("A mod Mixin failed to apply. One of your installed mods is incompatible with this Minecraft/loader version or conflicts with another mod.");
    }
    if lower.contains("modresolutionexception") || lower.contains("missing or unsupported mandatory dependencies") || lower.contains("requires version") {
        hints.push("Mod dependency/version conflict detected. Check required mod dependencies (such as Fabric API) or remove incompatible mods via /mods.");
    }
    if lower.contains("glfw error") || lower.contains("pixel format not accelerated") || lower.contains("opengl") && lower.contains("failed") {
        hints.push("OpenGL / GLFW graphics initialization failed. Check GPU drivers or switch GPU mode (dGPU/iGPU) in /settings.");
    }
    if lower.contains("unrecognized vm option") || lower.contains("could not create the java virtual machine") {
        hints.push("Invalid JVM argument detected. Check your Custom JVM Arguments in /settings.");
    }
    if lower.contains("classnotfoundexception") || lower.contains("noclassdeffounderror") {
        hints.push("Missing Java class or library (ClassNotFoundException). Try relaunching to re-verify libraries or check mod dependencies.");
    }

    if let Some(desc_line) = report_text
        .lines()
        .find(|l| l.trim_start().starts_with("Description:"))
    {
        ui::println_warn(&format!("Crash {}", desc_line.trim()));
    }

    if hints.is_empty() {
        ui::println_warn("Cause could not be matched to a known pattern. Recent error lines:");
        for line in recent_lines
            .iter()
            .filter(|l| {
                l.contains("Exception")
                    || l.contains("Error")
                    || l.contains("ERROR")
                    || l.contains("FATAL")
                    || l.contains("Caused by")
            })
            .take(10)
        {
            println!("  {line}");
        }
    } else {
        ui::println_accent(accent, "Diagnosis:");
        for h in hints {
            println!("  • {h}");
        }
    }
    ui::println_err("═══════════════════════════════════════════════════════════════");
}
