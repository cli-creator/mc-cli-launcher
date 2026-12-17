use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crossterm::style::Color;
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tar::Archive;

use crate::mojang::VersionJson;
use crate::profiles::LauncherPaths;
use crate::settings::{JavaMode, Settings};
use crate::ui;

#[derive(Debug, Deserialize)]
struct AdoptiumAsset {
    #[serde(default)]
    binary: Option<AdoptiumBinary>,
    #[serde(default)]
    binaries: Vec<AdoptiumBinary>,
    release_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: Option<AdoptiumPackage>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    name: String,
    link: String,
    checksum: Option<String>,
    size: Option<u64>,
}

pub fn detect_required_java_major(version: &VersionJson, mc_version: &str) -> u32 {
    if let Some(jv) = &version.java_version {
        return jv.major_version;
    }
    infer_java_major_from_mc_version(mc_version)
}

pub fn infer_java_major_from_mc_version(mc_version: &str) -> u32 {
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|p| p.split('-').next()?.parse::<u32>().ok())
        .collect();
    match parts.as_slice() {
        [1, minor, patch, ..] => {
            if *minor >= 21 || (*minor == 20 && *patch >= 5) {
                21
            } else if *minor >= 18 {
                17
            } else if *minor == 17 {
                16
            } else {
                8
            }
        }
        [1, minor] => {
            if *minor >= 21 {
                21
            } else if *minor >= 18 {
                17
            } else if *minor == 17 {
                16
            } else {
                8
            }
        }
        [major, ..] if *major >= 25 => 21,
        _ => 21,
    }
}

pub fn java_exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    }
}

pub fn probe_java_major(java_bin: &Path) -> Option<u32> {
    if !java_bin.is_file() {
        return None;
    }
    let output = Command::new(java_bin).arg("-version").output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    parse_java_major_from_output(&combined)
}

pub fn parse_java_major_from_output(output: &str) -> Option<u32> {
    for line in output.lines() {
        if let Some(start) = line.find('"') {
            let rest = &line[start + 1..];
            if let Some(end) = rest.find('"') {
                let ver = &rest[..end];
                let clean = ver.split(['-', '_', '+']).next().unwrap_or(ver);
                let mut nums = clean.split('.').filter_map(|s| s.parse::<u32>().ok());
                if let Some(first) = nums.next() {
                    if first == 1 {
                        return nums.next();
                    }
                    return Some(first);
                }
            }
        }
    }
    None
}

pub fn find_local_javas(paths: &LauncherPaths) -> Vec<(PathBuf, u32)> {
    let mut candidates = Vec::new();
    let exe = java_exe_name();

    // 1. Managed runtimes in launcher data dir
    if let Ok(entries) = fs::read_dir(paths.runtimes_dir()) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_java_bins_under(&p, exe, 3, &mut candidates);
            }
        }
    }

    // 2. JAVA_HOME
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        let bin = PathBuf::from(jh).join("bin").join(exe);
        candidates.push(bin);
    }

    // 3. PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let bin = dir.join(exe);
            if bin.is_file() {
                candidates.push(bin);
            }
        }
    }

    // 4. Common installation directories
    #[cfg(target_os = "windows")]
    {
        for base in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Zulu",
            r"C:\Program Files\BellSoft",
            r"C:\Program Files\Amazon Corretto",
        ] {
            let base_p = Path::new(base);
            if base_p.is_dir() {
                collect_java_bins_under(base_p, exe, 3, &mut candidates);
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        for base in ["/usr/lib/jvm", "/opt/java", "/usr/java"] {
            let base_p = Path::new(base);
            if base_p.is_dir() {
                collect_java_bins_under(base_p, exe, 3, &mut candidates);
            }
        }
    }

    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cand in candidates {
        let canonical = fs::canonicalize(&cand).unwrap_or(cand);
        if !seen.insert(canonical.clone()) {
            continue;
        }
        if let Some(major) = probe_java_major(&canonical) {
            found.push((canonical, major));
        }
    }
    found
}

fn collect_java_bins_under(dir: &Path, exe: &str, depth: usize, out: &mut Vec<PathBuf>) {
    let direct = dir.join("bin").join(exe);
    if direct.is_file() {
        out.push(direct);
    }
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_java_bins_under(&p, exe, depth - 1, out);
            }
        }
    }
}

pub async fn ensure_java_for_launch(
    settings: &Settings,
    paths: &LauncherPaths,
    client: &reqwest::Client,
    required_major: u32,
    accent: Color,
) -> Result<PathBuf, String> {
    if settings.java_mode == JavaMode::Manual {
        let custom = settings
            .custom_java_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "Java mode is set to Manual, but no Java path is configured. Check /settings."
                    .to_string()
            })?;
        let p = PathBuf::from(custom);
        if !p.is_file() {
            return Err(format!("Configured Java binary not found: {}", p.display()));
        }
        if let Some(found_major) = probe_java_major(&p) {
            if found_major != required_major {
                ui::println_warn(&format!(
                    "Warning: Manual Java is Java {found_major}, while this Minecraft version recommends Java {required_major}."
                ));
            }
        }
        return Ok(p);
    }

    ensure_auto_java_major(paths, client, required_major, accent).await
}

pub async fn ensure_auto_java_major(
    paths: &LauncherPaths,
    client: &reqwest::Client,
    required_major: u32,
    accent: Color,
) -> Result<PathBuf, String> {
    let locals = find_local_javas(paths);

    // Prefer exact managed runtime or matching system Java
    let managed_prefix = paths.runtimes_dir().join(format!("java-{required_major}"));
    if let Some((path, _)) = locals
        .iter()
        .find(|(p, m)| *m == required_major && p.starts_with(&managed_prefix))
    {
        return Ok(path.clone());
    }
    if let Some((path, _)) = locals.iter().find(|(_, m)| *m == required_major) {
        return Ok(path.clone());
    }

    // Otherwise download from Adoptium API v3
    download_adoptium_java(paths, client, required_major, accent).await
}

fn adoptium_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    }
}

fn adoptium_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "x86" => "x86",
        "aarch64" => "aarch64",
        other => other,
    }
}

async fn download_adoptium_java(
    paths: &LauncherPaths,
    client: &reqwest::Client,
    major: u32,
    accent: Color,
) -> Result<PathBuf, String> {
    let os = adoptium_os();
    let arch = adoptium_arch();

    ui::println_dim(&format!(
        "Java {major} not found locally. Querying Eclipse Adoptium API ({os}/{arch})..."
    ));

    let mut pkg_opt: Option<(AdoptiumPackage, String)> = None;
    for image_type in ["jre", "jdk"] {
        let url = format!(
            "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture={arch}&image_type={image_type}&os={os}&vendor=eclipse"
        );
        let Ok(resp) = client
            .get(&url)
            .header("User-Agent", "mc-cli-launcher")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(assets) = resp.json::<Vec<AdoptiumAsset>>().await
            && let Some(first) = assets.into_iter().next()
        {
            let release_name = first.release_name.unwrap_or_else(|| format!("Java {major}"));
            let bin_opt = first
                .binary
                .filter(|b| b.package.is_some())
                .or_else(|| first.binaries.into_iter().find(|b| b.package.is_some()));
            if let Some(bin) = bin_opt
                && let Some(pkg) = bin.package
            {
                pkg_opt = Some((pkg, release_name));
                break;
            }
        }
    }

    let (pkg, release_name) = pkg_opt.ok_or_else(|| {
        format!("Could not find an Adoptium Java {major} package for {os}/{arch}")
    })?;

    let target_dir = paths.runtimes_dir().join(format!("java-{major}"));
    if target_dir.exists() {
        let _ = fs::remove_dir_all(&target_dir);
    }
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed creating runtime dir {}: {e}", target_dir.display()))?;

    let archive_path = paths.cache_dir.join(&pkg.name);
    let mut resp = client
        .get(&pkg.link)
        .header("User-Agent", "mc-cli-launcher")
        .send()
        .await
        .map_err(|e| format!("Failed downloading Java {major}: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Adoptium download returned HTTP {}", resp.status()));
    }

    let total_bytes = resp.content_length().or(pkg.size).unwrap_or(0);
    let mut out_file = fs::File::create(&archive_path)
        .map_err(|e| format!("Cannot create archive {}: {e}", archive_path.display()))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream error downloading Java {major}: {e}"))?
    {
        out_file
            .write_all(&chunk)
            .map_err(|e| format!("Write error: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        let pct = if total_bytes > 0 {
            ((downloaded * 100) / total_bytes).min(100) as u8
        } else {
            50
        };
        ui::draw_loading_line(
            accent,
            &format!("Java {major}"),
            pct,
            &format!("{release_name} ({:.1} MB)", downloaded as f64 / 1_048_576.0),
        );
    }
    drop(out_file);

    if let Some(expected_sha) = &pkg.checksum {
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !actual.eq_ignore_ascii_case(expected_sha) {
            let _ = fs::remove_file(&archive_path);
            println!();
            return Err(format!(
                "Java {major} SHA-256 mismatch: expected {expected_sha}, got {actual}"
            ));
        }
    }

    ui::draw_loading_line(accent, &format!("Java {major}"), 100, "Extracting...");

    if pkg.name.ends_with(".zip") {
        extract_zip_archive(&archive_path, &target_dir)?;
    } else if pkg.name.ends_with(".tar.gz") || pkg.name.ends_with(".tgz") {
        extract_targz_archive(&archive_path, &target_dir)?;
    } else {
        println!();
        return Err(format!("Unsupported Java archive format: {}", pkg.name));
    }

    let _ = fs::remove_file(&archive_path);
    println!();

    let mut found_bins = Vec::new();
    collect_java_bins_under(&target_dir, java_exe_name(), 3, &mut found_bins);
    let java_bin = found_bins.into_iter().next().ok_or_else(|| {
        format!(
            "Extracted Java {major}, but could not locate {} inside {}",
            java_exe_name(),
            target_dir.display()
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Some(bin_dir) = java_bin.parent()
            && let Ok(entries) = fs::read_dir(bin_dir)
        {
            for e in entries.flatten() {
                if let Ok(meta) = e.metadata()
                    && meta.is_file()
                {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = fs::set_permissions(e.path(), perms);
                }
            }
        }
    }

    ui::println_ok(&format!(
        "Java {major} installed at {}",
        java_bin.display()
    ));
    Ok(java_bin)
}

fn extract_zip_archive(archive_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path)
        .map_err(|e| format!("Failed opening zip {}: {e}", archive_path.display()))?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("Zip error: {e}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = target_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed creating dir {}: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating dir {}: {e}", parent.display()))?;
            }
            let mut out = fs::File::create(&out_path)
                .map_err(|e| format!("Failed creating {}: {e}", out_path.display()))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Failed extracting {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
}

fn extract_targz_archive(archive_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path)
        .map_err(|e| format!("Failed opening tar.gz {}: {e}", archive_path.display()))?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);
    archive
        .unpack(target_dir)
        .map_err(|e| format!("Failed unpacking tar.gz: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_adoptium_latest_singular_binary() {
        let sample = r#"[{
            "binary": {
                "image_type": "jre",
                "os": "windows",
                "package": {
                    "checksum": "e15ee1e54a5a3b38027a09cedfa87bc3348d7dd3ce50866dd3d9671d7fffc6c1",
                    "link": "https://example.com/jre21.zip",
                    "name": "OpenJDK21U-jre_x64_windows_hotspot.zip",
                    "size": 45000000
                }
            },
            "release_name": "jdk-21.0.13.1+2"
        }]"#;
        let parsed: Vec<AdoptiumAsset> = serde_json::from_str(sample).unwrap();
        let pkg = parsed[0].binary.as_ref().unwrap().package.as_ref().unwrap();
        assert_eq!(pkg.name, "OpenJDK21U-jre_x64_windows_hotspot.zip");
        assert_eq!(parsed[0].release_name.as_deref(), Some("jdk-21.0.13.1+2"));
    }
}
