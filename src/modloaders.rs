use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crossterm::style::Color;
use serde::Deserialize;

use crate::java;
use crate::mojang::{
    self, DownloadTask, VersionJson, download_many_with_progress, ensure_vanilla_version_json,
};
use crate::profiles::{LauncherPaths, ModLoaderKind};
use crate::settings::Settings;
use crate::ui;

#[derive(Debug, Clone)]
pub struct LoaderVersionOption {
    pub version: String,
    pub label: String,
    pub recommended: bool,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct FabricLoaderMeta {
    version: String,
    #[serde(default)]
    stable: bool,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderEntry {
    loader: QuiltLoaderMeta,
}

#[derive(Debug, Deserialize)]
struct QuiltLoaderMeta {
    version: String,
}

#[derive(Debug, Deserialize)]
struct ForgePromotions {
    promos: HashMap<String, String>,
}

pub async fn fetch_loader_versions(
    client: &reqwest::Client,
    loader: ModLoaderKind,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>, String> {
    match loader {
        ModLoaderKind::Vanilla => Ok(Vec::new()),
        ModLoaderKind::Fabric => fetch_fabric_versions(client, mc_version).await,
        ModLoaderKind::Quilt => fetch_quilt_versions(client, mc_version).await,
        ModLoaderKind::Forge => fetch_forge_versions(client, mc_version).await,
        ModLoaderKind::NeoForge => fetch_neoforge_versions(client, mc_version).await,
    }
}

async fn fetch_fabric_versions(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>, String> {
    let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Fabric Meta API request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Fabric Meta API returned {} for MC {mc_version}",
            resp.status()
        ));
    }

    let entries: Vec<FabricLoaderEntry> = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Fabric Meta JSON: {e}"))?;

    if entries.is_empty() {
        return Err(format!("No Fabric loader builds found for MC {mc_version}"));
    }

    // Put stable builds first, preserving API newest-first order
    let mut stable = Vec::new();
    let mut unstable = Vec::new();
    for (idx, e) in entries.into_iter().enumerate() {
        let ver = e.loader.version;
        let is_rec = e.loader.stable && stable.is_empty();
        let tag = if e.loader.stable { "stable" } else { "beta" };
        let opt = LoaderVersionOption {
            label: if is_rec {
                format!("{ver} [{tag} - recommended]")
            } else {
                format!("{ver} [{tag}]")
            },
            version: ver,
            recommended: is_rec || idx == 0,
        };
        if e.loader.stable {
            stable.push(opt);
        } else {
            unstable.push(opt);
        }
    }
    stable.extend(unstable);
    Ok(stable)
}

async fn fetch_quilt_versions(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>, String> {
    let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Quilt Meta API request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Quilt Meta API returned {} for MC {mc_version}",
            resp.status()
        ));
    }

    let entries: Vec<QuiltLoaderEntry> = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Quilt Meta JSON: {e}"))?;

    if entries.is_empty() {
        return Err(format!("No Quilt loader builds found for MC {mc_version}"));
    }

    let mut out = Vec::with_capacity(entries.len());
    for (idx, e) in entries.into_iter().enumerate() {
        let ver = e.loader.version;
        let is_beta = ver.contains("beta");
        let rec = idx == 0;
        let label = if rec {
            format!("{ver} [recommended]")
        } else if is_beta {
            format!("{ver} [beta]")
        } else {
            ver.clone()
        };
        out.push(LoaderVersionOption {
            version: ver,
            label,
            recommended: rec,
        });
    }
    Ok(out)
}

fn extract_xml_versions(xml: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + "<version>".len()..];
        if let Some(end) = after.find("</version>") {
            let v = after[..end].trim();
            if !v.is_empty() {
                versions.push(v.to_string());
            }
            rest = &after[end + "</version>".len()..];
        } else {
            break;
        }
    }
    versions
}

async fn fetch_forge_versions(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>, String> {
    let mut recommended_ver: Option<String> = None;
    let mut latest_ver: Option<String> = None;

    if let Ok(promo_res) = client
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .send()
        .await
        && promo_res.status().is_success()
        && let Ok(promos) = promo_res.json::<ForgePromotions>().await
    {
        recommended_ver = promos
            .promos
            .get(&format!("{mc_version}-recommended"))
            .cloned();
        latest_ver = promos.promos.get(&format!("{mc_version}-latest")).cloned();
    }

    let mut all_matching = Vec::new();
    if let Ok(meta_res) = client
        .get("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml")
        .send()
        .await
        && meta_res.status().is_success()
        && let Ok(xml) = meta_res.text().await
    {
        let prefix = format!("{mc_version}-");
        for full in extract_xml_versions(&xml) {
            if let Some(fv) = full.strip_prefix(&prefix) {
                all_matching.push(fv.to_string());
            }
        }
    }
    all_matching.reverse();

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(rec) = recommended_ver
        && seen.insert(rec.clone())
    {
        out.push(LoaderVersionOption {
            label: format!("{rec} [recommended]"),
            version: rec,
            recommended: true,
        });
    }
    if let Some(lat) = latest_ver
        && seen.insert(lat.clone())
    {
        let is_rec = out.is_empty();
        out.push(LoaderVersionOption {
            label: format!("{lat} [latest]"),
            version: lat,
            recommended: is_rec,
        });
    }
    for fv in all_matching {
        if seen.insert(fv.clone()) {
            let is_rec = out.is_empty();
            out.push(LoaderVersionOption {
                label: fv.clone(),
                version: fv,
                recommended: is_rec,
            });
        }
    }

    if out.is_empty() {
        return Err(format!("No Forge versions found for Minecraft {mc_version}"));
    }
    Ok(out)
}

fn neoforge_prefix_for_mc(mc_version: &str) -> String {
    if let Some(rest) = mc_version.strip_prefix("1.") {
        let mut parts = rest.split('.');
        let minor = parts.next().unwrap_or("0");
        let patch = parts.next().unwrap_or("0");
        format!("{minor}.{patch}.")
    } else {
        format!("{mc_version}.")
    }
}

async fn fetch_neoforge_versions(
    client: &reqwest::Client,
    mc_version: &str,
) -> Result<Vec<LoaderVersionOption>, String> {
    let resp = client
        .get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| format!("NeoForge Maven metadata request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("NeoForge Maven returned {}", resp.status()));
    }
    let xml = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading NeoForge metadata: {e}"))?;

    let prefix = neoforge_prefix_for_mc(mc_version);
    let mut matching: Vec<String> = extract_xml_versions(&xml)
        .into_iter()
        .filter(|v| v.starts_with(&prefix))
        .collect();
    matching.reverse();

    if matching.is_empty() {
        return Err(format!(
            "No NeoForge releases found for Minecraft {mc_version} (expected prefix {prefix}*)"
        ));
    }

    let mut stable = Vec::new();
    let mut beta = Vec::new();
    for v in matching {
        if v.contains("-beta") || v.contains("-alpha") {
            beta.push(v);
        } else {
            stable.push(v);
        }
    }
    stable.extend(beta);

    let out = stable
        .into_iter()
        .enumerate()
        .map(|(i, v)| LoaderVersionOption {
            label: if i == 0 {
                format!("{v} [recommended]")
            } else {
                v.clone()
            },
            version: v,
            recommended: i == 0,
        })
        .collect();
    Ok(out)
}

pub fn expected_profile_id(
    mc_version: &str,
    loader: ModLoaderKind,
    loader_version: Option<&str>,
) -> String {
    match (loader, loader_version) {
        (ModLoaderKind::Vanilla, _) => mc_version.to_string(),
        (ModLoaderKind::Fabric, Some(lv)) => format!("fabric-loader-{lv}-{mc_version}"),
        (ModLoaderKind::Quilt, Some(lv)) => format!("quilt-loader-{lv}-{mc_version}"),
        (ModLoaderKind::Forge, Some(lv)) => format!("{mc_version}-forge-{lv}"),
        (ModLoaderKind::NeoForge, Some(lv)) => format!("neoforge-{lv}"),
        (_, None) => mc_version.to_string(),
    }
}

pub async fn ensure_loader_installed(
    client: &reqwest::Client,
    settings: &Settings,
    paths: &LauncherPaths,
    mc_version: &str,
    loader: ModLoaderKind,
    loader_version: Option<&str>,
    accent: Color,
) -> Result<String, String> {
    let vanilla = ensure_vanilla_version_json(client, paths, mc_version).await?;

    if loader == ModLoaderKind::Vanilla {
        return Ok(mc_version.to_string());
    }

    let lv = loader_version.ok_or_else(|| {
        format!(
            "No version specified for modloader {}",
            loader.display_name()
        )
    })?;

    match loader {
        ModLoaderKind::Vanilla => Ok(mc_version.to_string()),
        ModLoaderKind::Fabric => install_fabric_profile(client, paths, mc_version, lv).await,
        ModLoaderKind::Quilt => install_quilt_profile(client, paths, mc_version, lv).await,
        ModLoaderKind::Forge => {
            install_forge_or_neoforge(
                client,
                settings,
                paths,
                &vanilla,
                mc_version,
                lv,
                false,
                accent,
            )
            .await
        }
        ModLoaderKind::NeoForge => {
            install_forge_or_neoforge(
                client,
                settings,
                paths,
                &vanilla,
                mc_version,
                lv,
                true,
                accent,
            )
            .await
        }
    }
}

async fn install_fabric_profile(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    mc_version: &str,
    loader_version: &str,
) -> Result<String, String> {
    let expected_id = expected_profile_id(mc_version, ModLoaderKind::Fabric, Some(loader_version));
    let expected_json = paths
        .versions_dir()
        .join(&expected_id)
        .join(format!("{expected_id}.json"));
    if expected_json.is_file() {
        return Ok(expected_id);
    }

    let url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
    );
    download_and_save_profile_json(client, paths, &url).await
}

async fn install_quilt_profile(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    mc_version: &str,
    loader_version: &str,
) -> Result<String, String> {
    let expected_id = expected_profile_id(mc_version, ModLoaderKind::Quilt, Some(loader_version));
    let expected_json = paths
        .versions_dir()
        .join(&expected_id)
        .join(format!("{expected_id}.json"));
    if expected_json.is_file() {
        return Ok(expected_id);
    }

    let url = format!(
        "https://meta.quiltmc.org/v3/versions/loader/{mc_version}/{loader_version}/profile/json"
    );
    download_and_save_profile_json(client, paths, &url).await
}

async fn download_and_save_profile_json(
    client: &reqwest::Client,
    paths: &LauncherPaths,
    url: &str,
) -> Result<String, String> {
    let text = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading loader profile JSON: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Loader profile endpoint error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed reading loader profile body: {e}"))?;

    let parsed: VersionJson = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid loader profile JSON: {e}"))?;
    let id = parsed.id.clone();

    let dir = paths.versions_dir().join(&id);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed creating version dir {}: {e}", dir.display()))?;
    let json_path = dir.join(format!("{id}.json"));
    fs::write(&json_path, &text)
        .map_err(|e| format!("Failed writing {}: {e}", json_path.display()))?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
async fn install_forge_or_neoforge(
    client: &reqwest::Client,
    settings: &Settings,
    paths: &LauncherPaths,
    vanilla: &VersionJson,
    mc_version: &str,
    loader_version: &str,
    is_neoforge: bool,
    accent: Color,
) -> Result<String, String> {
    let expected_id = if is_neoforge {
        format!("neoforge-{loader_version}")
    } else {
        format!("{mc_version}-forge-{loader_version}")
    };

    if find_installed_forge_profile(paths, mc_version, loader_version, is_neoforge).is_some() {
        return Ok(find_installed_forge_profile(paths, mc_version, loader_version, is_neoforge)
            .unwrap_or(expected_id));
    }

    paths.ensure_launcher_profiles_json()?;

    // Ensure vanilla client jar exists first (installers inspect it)
    if let Some(dl) = &vanilla.downloads
        && let Some(client_art) = &dl.client
    {
        let client_jar = paths
            .versions_dir()
            .join(mc_version)
            .join(format!("{mc_version}.jar"));
        download_many_with_progress(
            client,
            vec![DownloadTask {
                url: client_art.url.clone(),
                dest: client_jar,
                sha1: client_art.sha1.clone(),
                label: format!("minecraft-{mc_version}.jar"),
            }],
            accent,
            "Vanilla Jar",
        )
        .await?;
    }

    let (installer_url, installer_name) = if is_neoforge {
        (
            format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
            ),
            format!("neoforge-{loader_version}-installer.jar"),
        )
    } else {
        (
            format!(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/{mc_version}-{loader_version}/forge-{mc_version}-{loader_version}-installer.jar"
            ),
            format!("forge-{mc_version}-{loader_version}-installer.jar"),
        )
    };

    let installer_path = paths.cache_dir.join("installers").join(&installer_name);
    download_many_with_progress(
        client,
        vec![DownloadTask {
            url: installer_url,
            dest: installer_path.clone(),
            sha1: None,
            label: installer_name.clone(),
        }],
        accent,
        if is_neoforge {
            "NeoForge Installer"
        } else {
            "Forge Installer"
        },
    )
    .await?;

    let req_java = mojang::VersionJson::clone(vanilla);
    let java_major = java::detect_required_java_major(&req_java, mc_version);
    let java_bin =
        java::ensure_java_for_launch(settings, paths, client, java_major, accent).await?;

    ui::println_dim(&format!(
        "Running headless {} installer (this may take a minute)...",
        if is_neoforge { "NeoForge" } else { "Forge" }
    ));

    let mc_common = paths.mc_common_dir();
    let output = Command::new(&java_bin)
        .arg("-Djava.awt.headless=true")
        .arg("-jar")
        .arg(&installer_path)
        .arg("--installClient")
        .arg(&mc_common)
        .output()
        .map_err(|e| format!("Failed launching installer with {}: {e}", java_bin.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "Installer exited with code {:?}.\n{}\n{}",
            output.status.code(),
            stdout.lines().rev().take(10).collect::<Vec<_>>().join("\n"),
            stderr.lines().rev().take(10).collect::<Vec<_>>().join("\n"),
        ));
    }

    if let Some(found_id) =
        find_installed_forge_profile(paths, mc_version, loader_version, is_neoforge)
    {
        ui::println_ok(&format!("Installed profile: {found_id}"));
        Ok(found_id)
    } else {
        Err(format!(
            "Installer completed, but profile JSON for {expected_id} was not found in {}",
            paths.versions_dir().display()
        ))
    }
}

fn find_installed_forge_profile(
    paths: &LauncherPaths,
    mc_version: &str,
    loader_version: &str,
    is_neoforge: bool,
) -> Option<String> {
    let candidates = if is_neoforge {
        vec![
            format!("neoforge-{loader_version}"),
            format!("{mc_version}-neoforge-{loader_version}"),
        ]
    } else {
        vec![
            format!("{mc_version}-forge-{loader_version}"),
            format!("{mc_version}-Forge{loader_version}"),
        ]
    };

    for cand in candidates {
        let p = paths
            .versions_dir()
            .join(&cand)
            .join(format!("{cand}.json"));
        if p.is_file() {
            return Some(cand);
        }
    }

    let entries = fs::read_dir(paths.versions_dir()).ok()?;
    let keyword = if is_neoforge { "neoforge" } else { "forge" };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(name) = dir.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.contains(keyword) && lower.contains(&loader_version.to_ascii_lowercase()) {
            let json_path: PathBuf = dir.join(format!("{name}.json"));
            if json_path.is_file() {
                return Some(name.to_string());
            }
        }
    }
    None
}
