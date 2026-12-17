use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crossterm::style::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::profiles::LauncherPaths;
use crate::ui;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(rename = "mainClass")]
    pub main_class: Option<String>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<VersionArguments>,
    #[serde(default)]
    pub libraries: Vec<LibraryEntry>,
    pub downloads: Option<VersionDownloads>,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexInfo>,
    pub assets: Option<String>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersionInfo>,
    pub logging: Option<LoggingSection>,
    #[serde(rename = "type")]
    pub version_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionArguments {
    #[serde(default)]
    pub game: Vec<Value>,
    #[serde(default)]
    pub jvm: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    pub url: Option<String>,
    pub downloads: Option<LibraryDownloads>,
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Vec<RuleEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<DownloadArtifact>,
    pub classifiers: Option<HashMap<String, DownloadArtifact>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadArtifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleEntry {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDownloads {
    pub client: Option<DownloadArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndexInfo {
    pub id: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaVersionInfo {
    pub component: Option<String>,
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingSection {
    pub client: Option<ClientLogging>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientLogging {
    pub argument: Option<String>,
    pub file: Option<LoggingFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexFile {
    pub objects: HashMap<String, AssetObject>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
}

#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub label: String,
}

pub fn current_os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn current_os_arch_matches(rule_arch: &str) -> bool {
    let target = std::env::consts::ARCH;
    match rule_arch {
        "x86" | "i386" | "i686" => target == "x86",
        "x64" | "x86_64" | "amd64" => target == "x86_64",
        "arm64" | "aarch64" => target == "aarch64",
        _ => target == rule_arch,
    }
}

pub fn evaluate_rules(rules: &[RuleEntry]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let os_name = current_os_name();
    let mut allowed = false;

    for rule in rules {
        // Feature rules (demo user, custom resolution, quick play) are disabled by default
        if let Some(features) = &rule.features
            && features.values().any(|&v| v)
        {
            continue;
        }

        let os_matches = match &rule.os {
            None => true,
            Some(os) => {
                let name_ok = os
                    .name
                    .as_deref()
                    .map(|n| n.eq_ignore_ascii_case(os_name))
                    .unwrap_or(true);
                let arch_ok = os
                    .arch
                    .as_deref()
                    .map(current_os_arch_matches)
                    .unwrap_or(true);
                name_ok && arch_ok
            }
        };

        if os_matches {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

pub fn maven_coords_to_rel_path(coords: &str) -> Option<String> {
    let (main_part, ext) = match coords.split_once('@') {
        Some((m, e)) => (m, e),
        None => (coords, "jar"),
    };
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied().filter(|s| !s.is_empty());

    let filename = match classifier {
        Some(c) => format!("{artifact}-{version}-{c}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{group}/{artifact}/{version}/{filename}"))
}

pub fn compute_sha1_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Read error {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub fn file_matches_sha1(path: &Path, expected_sha1: Option<&str>) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() == 0 {
        return false;
    }
    match expected_sha1 {
        Some(expected) if !expected.is_empty() => compute_sha1_file(path)
            .map(|actual| actual.eq_ignore_ascii_case(expected))
            .unwrap_or(false),
        _ => true,
    }
}

pub async fn fetch_version_manifest(
    client: &reqwest::Client,
    cache_path: &Path,
    force_refresh: bool,
) -> Result<VersionManifest, String> {
    if !force_refresh && cache_path.is_file() {
        if let Ok(meta) = fs::metadata(cache_path)
            && let Ok(modified) = meta.modified()
            && modified.elapsed().map(|d| d.as_secs() < 3600).unwrap_or(false)
            && let Ok(raw) = fs::read_to_string(cache_path)
            && let Ok(parsed) = serde_json::from_str::<VersionManifest>(&raw)
        {
            return Ok(parsed);
        }
    }

    match client.get(VERSION_MANIFEST_URL).send().await {
        Ok(res) if res.status().is_success() => {
            let text = res
                .text()
                .await
                .map_err(|e| format!("Failed reading Mojang manifest body: {e}"))?;
            let parsed: VersionManifest = serde_json::from_str(&text)
                .map_err(|e| format!("Failed parsing Mojang manifest JSON: {e}"))?;
            if let Some(parent) = cache_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(cache_path, &text);
            Ok(parsed)
        }
        Ok(res) => {
            if let Ok(raw) = fs::read_to_string(cache_path)
                && let Ok(parsed) = serde_json::from_str::<VersionManifest>(&raw)
            {
                return Ok(parsed);
            }
            Err(format!("Mojang manifest returned HTTP {}", res.status()))
        }
        Err(err) => {
            if let Ok(raw) = fs::read_to_string(cache_path)
                && let Ok(parsed) = serde_json::from_str::<VersionManifest>(&raw)
            {
                return Ok(parsed);
            }
            Err(format!("Failed fetching Mojang version manifest: {err}"))
        }
    }
}

pub async fn ensure_vanilla_version_json(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    mc_version: &str,
) -> Result<VersionJson, String> {
    let ver_dir = paths.versions_dir().join(mc_version);
    let json_path = ver_dir.join(format!("{mc_version}.json"));

    if json_path.is_file() {
        let raw = fs::read_to_string(&json_path)
            .map_err(|e| format!("Failed reading {}: {e}", json_path.display()))?;
        return serde_json::from_str(&raw)
            .map_err(|e| format!("Failed parsing {}: {e}", json_path.display()));
    }

    let manifest = fetch_version_manifest(client, &paths.version_manifest_cache(), false).await?;
    let entry = manifest
        .versions
        .into_iter()
        .find(|v| v.id == mc_version)
        .ok_or_else(|| format!("Minecraft version '{mc_version}' not found in manifest"))?;

    let text = client
        .get(&entry.url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading {mc_version}.json: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Error fetching {mc_version}.json: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed reading {mc_version}.json body: {e}"))?;

    let parsed: VersionJson = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid version JSON for {mc_version}: {e}"))?;
    fs::create_dir_all(&ver_dir)
        .map_err(|e| format!("Failed creating version dir {}: {e}", ver_dir.display()))?;
    fs::write(&json_path, &text)
        .map_err(|e| format!("Failed writing {}: {e}", json_path.display()))?;

    Ok(parsed)
}

pub async fn resolve_merged_version_json(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    version_id: &str,
    mc_version_fallback: &str,
) -> Result<VersionJson, String> {
    let json_path = paths
        .versions_dir()
        .join(version_id)
        .join(format!("{version_id}.json"));

    let child: VersionJson = if json_path.is_file() {
        let raw = fs::read_to_string(&json_path)
            .map_err(|e| format!("Failed reading {}: {e}", json_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Failed parsing {}: {e}", json_path.display()))?
    } else {
        ensure_vanilla_version_json(client, paths, mc_version_fallback).await?
    };

    if let Some(parent_id) = child.inherits_from.clone() {
        let parent = ensure_vanilla_version_json(client, paths, &parent_id).await?;
        Ok(merge_version_jsons(child, parent))
    } else {
        Ok(child)
    }
}

pub fn merge_version_jsons(child: VersionJson, parent: VersionJson) -> VersionJson {
    let mut libraries = child.libraries;
    libraries.extend(parent.libraries);

    let arguments = match (parent.arguments, child.arguments) {
        (Some(mut p_args), Some(c_args)) => {
            p_args.game.extend(c_args.game);
            p_args.jvm.extend(c_args.jvm);
            Some(p_args)
        }
        (Some(p), None) => Some(p),
        (None, Some(c)) => Some(c),
        (None, None) => None,
    };

    VersionJson {
        id: child.id,
        inherits_from: None,
        main_class: child.main_class.or(parent.main_class),
        minecraft_arguments: child.minecraft_arguments.or(parent.minecraft_arguments),
        arguments,
        libraries,
        downloads: child.downloads.or(parent.downloads),
        asset_index: child.asset_index.or(parent.asset_index),
        assets: child.assets.or(parent.assets),
        java_version: child.java_version.or(parent.java_version),
        logging: child.logging.or(parent.logging),
        version_type: child.version_type.or(parent.version_type),
    }
}

pub struct ResolvedLibraries {
    pub classpath: Vec<PathBuf>,
    pub native_jars: Vec<PathBuf>,
    pub download_tasks: Vec<DownloadTask>,
}

fn is_modern_native_classifier(coords: &str) -> Option<&'static str> {
    if coords.contains(":natives-windows") {
        Some("windows")
    } else if coords.contains(":natives-linux") {
        Some("linux")
    } else if coords.contains(":natives-macos") || coords.contains(":natives-osx") {
        Some("osx")
    } else {
        None
    }
}

fn modern_native_arch_ok(coords: &str) -> bool {
    let arch = std::env::consts::ARCH;
    if coords.contains("-x86_64") || coords.contains("-x64") {
        arch == "x86_64"
    } else if coords.contains("-arm64") || coords.contains("-aarch64") {
        arch == "aarch64"
    } else if coords.contains("-x86") {
        arch == "x86"
    } else {
        // Default natives-windows / natives-linux without suffix target x86_64
        arch == "x86_64"
    }
}

pub fn collect_libraries(paths: &LauncherPaths, version: &VersionJson) -> ResolvedLibraries {
    let os_name = current_os_name();
    let arch_bits = if std::env::consts::ARCH == "x86" {
        "32"
    } else {
        "64"
    };
    let lib_root = paths.libraries_dir();

    let mut classpath = Vec::new();
    let mut native_jars = Vec::new();
    let mut download_tasks = Vec::new();
    let mut seen_cp = HashSet::new();
    let mut seen_tasks = HashSet::new();

    for lib in &version.libraries {
        if !evaluate_rules(&lib.rules) {
            continue;
        }

        // Primary artifact
        let mut artifact_rel_path: Option<String> = None;
        let mut artifact_url: Option<String> = None;
        let mut artifact_sha1: Option<String> = None;

        if let Some(dl) = &lib.downloads
            && let Some(art) = &dl.artifact
        {
            let rel = art
                .path
                .clone()
                .or_else(|| maven_coords_to_rel_path(&lib.name));
            artifact_rel_path = rel;
            if !art.url.is_empty() {
                artifact_url = Some(art.url.clone());
            }
            artifact_sha1 = art.sha1.clone();
        } else if let Some(rel) = maven_coords_to_rel_path(&lib.name) {
            artifact_rel_path = Some(rel.clone());
            if let Some(base) = &lib.url {
                let base_trimmed = base.trim_end_matches('/');
                artifact_url = Some(format!("{base_trimmed}/{rel}"));
            } else {
                // Default fallback for legacy/unannotated libs: Minecraft libraries repo
                artifact_url = Some(format!("https://libraries.minecraft.net/{rel}"));
            }
        }

        if let Some(rel) = artifact_rel_path {
            let dest = lib_root.join(&rel);
            let is_native_pkg = is_modern_native_classifier(&lib.name);

            if let Some(native_os) = is_native_pkg {
                if native_os == os_name && modern_native_arch_ok(&lib.name) {
                    native_jars.push(dest.clone());
                    if let Some(url) = artifact_url
                        && seen_tasks.insert(dest.clone())
                    {
                        download_tasks.push(DownloadTask {
                            url,
                            dest,
                            sha1: artifact_sha1,
                            label: lib.name.clone(),
                        });
                    }
                }
            } else {
                if seen_cp.insert(dest.clone()) {
                    classpath.push(dest.clone());
                }
                // Only enqueue download if file doesn't exist locally (e.g. Forge processed jars
                // exist locally with empty url and shouldn't be redownloaded)
                if let Some(url) = artifact_url
                    && seen_tasks.insert(dest.clone())
                {
                    download_tasks.push(DownloadTask {
                        url,
                        dest,
                        sha1: artifact_sha1,
                        label: lib.name.clone(),
                    });
                }
            }
        }

        // Legacy classifier natives (MC <= 1.18.2)
        if let Some(natives_map) = &lib.natives
            && let Some(classifier_tmpl) = natives_map.get(os_name)
        {
            let classifier = classifier_tmpl.replace("${arch}", arch_bits);
            if let Some(dl) = &lib.downloads
                && let Some(classifiers) = &dl.classifiers
                && let Some(native_art) = classifiers.get(&classifier)
            {
                let rel = native_art.path.clone().unwrap_or_else(|| {
                    maven_coords_to_rel_path(&format!("{}:{classifier}", lib.name))
                        .unwrap_or_else(|| format!("natives/{classifier}.jar"))
                });
                let dest = lib_root.join(rel);
                native_jars.push(dest.clone());
                if !native_art.url.is_empty() && seen_tasks.insert(dest.clone()) {
                    download_tasks.push(DownloadTask {
                        url: native_art.url.clone(),
                        dest,
                        sha1: native_art.sha1.clone(),
                        label: format!("{}:{classifier}", lib.name),
                    });
                }
            }
        }
    }

    ResolvedLibraries {
        classpath,
        native_jars,
        download_tasks,
    }
}

pub async fn download_many_with_progress(
    client: &reqwest::Client,
    tasks: Vec<DownloadTask>,
    accent: Color,
    stage_label: &str,
) -> Result<(), String> {
    // Filter out already valid files first
    let total = tasks.len();
    if total == 0 {
        ui::draw_loading_line(accent, stage_label, 100, "Up to date");
        println!();
        return Ok(());
    }

    let pending: Vec<DownloadTask> = tasks
        .into_iter()
        .filter(|t| !file_matches_sha1(&t.dest, t.sha1.as_deref()))
        .collect();

    if pending.is_empty() {
        ui::draw_loading_line(
            accent,
            stage_label,
            100,
            &format!("{total}/{total} verified (SHA-1)"),
        );
        println!();
        return Ok(());
    }

    let already_ok = total - pending.len();
    let done = Arc::new(AtomicUsize::new(already_ok));
    let sem = Arc::new(Semaphore::new(16));
    let mut set = JoinSet::new();

    ui::draw_loading_line(
        accent,
        stage_label,
        ((already_ok * 100) / total) as u8,
        &format!("{already_ok}/{total}"),
    );

    for task in pending {
        let client = client.clone();
        let sem = sem.clone();
        let done = done.clone();

        set.spawn(async move {
            let _permit = sem
                .acquire_owned()
                .await
                .map_err(|e| format!("Semaphore closed: {e}"))?;

            download_single_with_retry(&client, &task).await?;
            let current = done.fetch_add(1, Ordering::Relaxed) + 1;
            Ok::<(usize, String), String>((current, task.label))
        });
    }

    while let Some(res) = set.join_next().await {
        match res {
            Ok(Ok((current, _label))) => {
                let pct = ((current * 100) / total).min(100) as u8;
                ui::draw_loading_line(
                    accent,
                    stage_label,
                    pct,
                    &format!("{current}/{total} files"),
                );
            }
            Ok(Err(err)) => {
                println!();
                return Err(err);
            }
            Err(join_err) => {
                println!();
                return Err(format!("Download worker panicked: {join_err}"));
            }
        }
    }

    ui::draw_loading_line(
        accent,
        stage_label,
        100,
        &format!("{total}/{total} verified"),
    );
    println!();
    Ok(())
}

async fn download_single_with_retry(
    client: &reqwest::Client,
    task: &DownloadTask,
) -> Result<(), String> {
    if let Some(parent) = task.dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating dir {}: {e}", parent.display()))?;
    }

    let mut last_err = String::new();
    for attempt in 1..=3 {
        match download_once(client, task).await {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = err;
                if attempt < 3 {
                    tokio::time::sleep(std::time::Duration::from_millis(300 * attempt as u64)).await;
                }
            }
        }
    }

    Err(format!(
        "Failed downloading {} ({}): {last_err}",
        task.label, task.url
    ))
}

async fn download_once(client: &reqwest::Client, task: &DownloadTask) -> Result<(), String> {
    let mut resp = client
        .get(&task.url)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let tmp_path = task.dest.with_extension("part");
    let mut file = fs::File::create(&tmp_path)
        .map_err(|e| format!("Cannot create {}: {e}", tmp_path.display()))?;
    let mut hasher = Sha1::new();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read error: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Write error {}: {e}", tmp_path.display()))?;
        hasher.update(&chunk);
    }
    drop(file);

    if let Some(expected) = &task.sha1
        && !expected.is_empty()
    {
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "SHA-1 mismatch (expected {expected}, got {actual})"
            ));
        }
    }

    if task.dest.exists() {
        let _ = fs::remove_file(&task.dest);
    }
    fs::rename(&tmp_path, &task.dest)
        .map_err(|e| format!("Failed finalizing {}: {e}", task.dest.display()))?;
    Ok(())
}

pub async fn download_assets_for_version(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    version: &VersionJson,
    accent: Color,
) -> Result<String, String> {
    let Some(idx_info) = &version.asset_index else {
        return Ok(version.assets.clone().unwrap_or_else(|| "legacy".to_string()));
    };

    let index_path = paths
        .assets_indexes_dir()
        .join(format!("{}.json", idx_info.id));

    if !file_matches_sha1(&index_path, idx_info.sha1.as_deref()) {
        let task = DownloadTask {
            url: idx_info.url.clone(),
            dest: index_path.clone(),
            sha1: idx_info.sha1.clone(),
            label: format!("asset-index-{}", idx_info.id),
        };
        download_single_with_retry(client, &task).await?;
    }

    let raw = fs::read_to_string(&index_path)
        .map_err(|e| format!("Failed reading asset index {}: {e}", index_path.display()))?;
    let parsed: AssetIndexFile = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid asset index JSON {}: {e}", index_path.display()))?;

    let mut tasks = Vec::with_capacity(parsed.objects.len());
    let mut seen_hashes = HashSet::new();
    let objects_dir = paths.assets_objects_dir();

    for (name, obj) in parsed.objects {
        if obj.hash.len() < 2 || !seen_hashes.insert(obj.hash.clone()) {
            continue;
        }
        let prefix = &obj.hash[..2];
        let dest = objects_dir.join(prefix).join(&obj.hash);
        let url = format!("https://resources.download.minecraft.net/{prefix}/{}", obj.hash);
        tasks.push(DownloadTask {
            url,
            dest,
            sha1: Some(obj.hash),
            label: name,
        });
    }

    download_many_with_progress(client, tasks, accent, "Assets").await?;
    Ok(idx_info.id.clone())
}

pub fn extract_natives(native_jars: &[PathBuf], natives_dir: &Path) -> Result<(), String> {
    if natives_dir.exists() {
        let _ = fs::remove_dir_all(natives_dir);
    }
    fs::create_dir_all(natives_dir)
        .map_err(|e| format!("Failed creating natives dir {}: {e}", natives_dir.display()))?;

    for jar_path in native_jars {
        if !jar_path.is_file() {
            continue;
        }
        let file = fs::File::open(jar_path)
            .map_err(|e| format!("Failed opening native jar {}: {e}", jar_path.display()))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("Invalid native zip {}: {e}", jar_path.display()))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Zip read error: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            if name.starts_with("META-INF/")
                || name.ends_with(".git")
                || name.ends_with(".sha1")
                || name.ends_with(".md5")
            {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let is_native_lib = lower.ends_with(".dll")
                || lower.ends_with(".so")
                || lower.ends_with(".dylib")
                || lower.ends_with(".jnilib");
            if !is_native_lib {
                continue;
            }
            let Some(file_name) = Path::new(&name).file_name() else {
                continue;
            };
            let out_path = natives_dir.join(file_name);
            let mut out_file = fs::File::create(&out_path)
                .map_err(|e| format!("Failed writing native {}: {e}", out_path.display()))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed extracting native {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
}
