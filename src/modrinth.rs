use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crossterm::style::Color;
use serde::Deserialize;

use crate::mojang::{DownloadTask, compute_sha1_file, download_many_with_progress};
use crate::profiles::ModLoaderKind;
use crate::ui;

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = "mc-cli-launcher/0.1.0 (terminal-rust-launcher)";

#[derive(Debug, Clone, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<SearchHit>,
    pub total_hits: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SearchHit {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub downloads: u64,
    pub author: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModVersion {
    pub id: String,
    pub version_number: String,
    pub version_type: String,
    pub files: Vec<ModFile>,
    #[serde(default)]
    pub dependencies: Vec<ModDependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub hashes: ModHashes,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModHashes {
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModDependency {
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub filename: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub sha1: String,
}

pub async fn search_mods(
    client: &reqwest::Client,
    query: &str,
    mc_version: &str,
    loader: ModLoaderKind,
    limit: usize,
) -> Result<SearchResponse, String> {
    let mut facets: Vec<Vec<String>> = vec![
        vec!["project_type:mod".to_string()],
        vec![format!("versions:{mc_version}")],
    ];
    if let Some(slug) = loader.modrinth_slug() {
        facets.push(vec![format!("categories:{slug}")]);
    }
    let facets_json = serde_json::to_string(&facets)
        .map_err(|e| format!("Failed encoding Modrinth facets: {e}"))?;

    let limit_str = limit.to_string();
    let resp = client
        .get(format!("{MODRINTH_API}/search"))
        .header("User-Agent", USER_AGENT)
        .query(&[
            ("query", query),
            ("facets", facets_json.as_str()),
            ("limit", limit_str.as_str()),
            ("index", "relevance"),
        ])
        .send()
        .await
        .map_err(|e| format!("Modrinth search request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Modrinth search error {status}: {body}"));
    }

    resp.json::<SearchResponse>()
        .await
        .map_err(|e| format!("Invalid Modrinth search JSON: {e}"))
}

pub async fn fetch_compatible_versions(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: &str,
    loader: ModLoaderKind,
) -> Result<Vec<ModVersion>, String> {
    let game_versions = serde_json::to_string(&[mc_version])
        .map_err(|e| format!("JSON encode error: {e}"))?;

    let mut req = client
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .header("User-Agent", USER_AGENT)
        .query(&[("game_versions", game_versions.as_str())]);

    let loaders_json;
    if let Some(slug) = loader.modrinth_slug() {
        loaders_json = serde_json::to_string(&[slug])
            .map_err(|e| format!("JSON encode error: {e}"))?;
        req = req.query(&[("loaders", loaders_json.as_str())]);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Modrinth version lookup failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Modrinth versions returned {}", resp.status()));
    }

    resp.json::<Vec<ModVersion>>()
        .await
        .map_err(|e| format!("Invalid Modrinth versions JSON: {e}"))
}

pub async fn install_mod_recursive(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: &str,
    loader: ModLoaderKind,
    mods_dir: &Path,
    accent: Color,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(mods_dir)
        .map_err(|e| format!("Failed creating mods dir {}: {e}", mods_dir.display()))?;

    let installed_hashes: HashSet<String> = list_installed_mods(mods_dir)?
        .into_iter()
        .map(|m| m.sha1.to_ascii_lowercase())
        .collect();

    let mut visited_projects = HashSet::new();
    let mut queue = vec![project_id.to_string()];
    let mut tasks = Vec::new();
    let mut installed_names = Vec::new();

    while let Some(pid) = queue.pop() {
        if !visited_projects.insert(pid.clone()) {
            continue;
        }
        let versions = fetch_compatible_versions(client, &pid, mc_version, loader).await?;
        let chosen = versions
            .iter()
            .find(|v| v.version_type == "release")
            .or_else(|| versions.first())
            .ok_or_else(|| {
                format!(
                    "No compatible version found on Modrinth for project '{pid}' ({mc_version} / {})",
                    loader.display_name()
                )
            })?;

        let file = chosen
            .files
            .iter()
            .find(|f| f.primary && f.filename.ends_with(".jar"))
            .or_else(|| chosen.files.iter().find(|f| f.filename.ends_with(".jar")))
            .or_else(|| chosen.files.first())
            .ok_or_else(|| format!("No downloadable file in Modrinth version {}", chosen.id))?;

        let already_present = file
            .hashes
            .sha1
            .as_deref()
            .map(|h| installed_hashes.contains(&h.to_ascii_lowercase()))
            .unwrap_or(false)
            || mods_dir.join(&file.filename).is_file();

        if !already_present {
            tasks.push(DownloadTask {
                url: file.url.clone(),
                dest: mods_dir.join(&file.filename),
                sha1: file.hashes.sha1.clone(),
                label: file.filename.clone(),
            });
            installed_names.push(format!("{} ({})", file.filename, chosen.version_number));
        }

        for dep in &chosen.dependencies {
            if dep.dependency_type == "required"
                && let Some(dep_pid) = &dep.project_id
                && !visited_projects.contains(dep_pid)
            {
                queue.push(dep_pid.clone());
            }
        }
    }

    if tasks.is_empty() {
        ui::println_dim("Selected mod and required dependencies are already installed.");
        return Ok(Vec::new());
    }

    download_many_with_progress(client, tasks, accent, "Mods").await?;
    Ok(installed_names)
}

pub fn list_installed_mods(mods_dir: &Path) -> Result<Vec<InstalledMod>, String> {
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut mods = Vec::new();
    let entries = fs::read_dir(mods_dir)
        .map_err(|e| format!("Failed reading mods dir {}: {e}", mods_dir.display()))?;

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".jar") {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let sha1 = compute_sha1_file(&p).unwrap_or_default();
        mods.push(InstalledMod {
            filename: name.to_string(),
            path: p,
            size_bytes,
            sha1,
        });
    }
    mods.sort_by(|a, b| a.filename.to_ascii_lowercase().cmp(&b.filename.to_ascii_lowercase()));
    Ok(mods)
}

pub struct ModUpdatePlan {
    pub old_mod: InstalledMod,
    pub new_version: ModVersion,
    pub new_file: ModFile,
}

pub async fn check_mod_updates(
    client: &reqwest::Client,
    mods_dir: &Path,
    mc_version: &str,
    loader: ModLoaderKind,
) -> Result<Vec<ModUpdatePlan>, String> {
    let installed = list_installed_mods(mods_dir)?;
    if installed.is_empty() {
        return Ok(Vec::new());
    }

    let hashes: Vec<String> = installed
        .iter()
        .filter(|m| !m.sha1.is_empty())
        .map(|m| m.sha1.clone())
        .collect();
    if hashes.is_empty() {
        return Ok(Vec::new());
    }

    let loaders: Vec<&str> = loader.modrinth_slug().into_iter().collect();
    let body = serde_json::json!({
        "hashes": hashes,
        "algorithm": "sha1",
        "loaders": loaders,
        "game_versions": [mc_version]
    });

    let resp = client
        .post(format!("{MODRINTH_API}/version_files/update"))
        .header("User-Agent", USER_AGENT)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Modrinth update check failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Modrinth update API returned {status}: {text}"));
    }

    let map: HashMap<String, ModVersion> = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Modrinth update JSON: {e}"))?;

    let mut plans = Vec::new();
    for m in installed {
        if let Some(new_ver) = map.get(&m.sha1) {
            let file_opt = new_ver
                .files
                .iter()
                .find(|f| f.primary && f.filename.ends_with(".jar"))
                .or_else(|| new_ver.files.iter().find(|f| f.filename.ends_with(".jar")))
                .or_else(|| new_ver.files.first())
                .cloned();
            if let Some(new_file) = file_opt {
                let same_hash = new_file
                    .hashes
                    .sha1
                    .as_deref()
                    .map(|h| h.eq_ignore_ascii_case(&m.sha1))
                    .unwrap_or(false);
                if !same_hash {
                    plans.push(ModUpdatePlan {
                        old_mod: m,
                        new_version: new_ver.clone(),
                        new_file,
                    });
                }
            }
        }
    }

    Ok(plans)
}

pub async fn apply_mod_updates(
    client: &reqwest::Client,
    mods_dir: &Path,
    plans: Vec<ModUpdatePlan>,
    accent: Color,
) -> Result<usize, String> {
    if plans.is_empty() {
        return Ok(0);
    }

    let mut tasks = Vec::with_capacity(plans.len());
    let mut old_paths = Vec::with_capacity(plans.len());
    for plan in &plans {
        old_paths.push(plan.old_mod.path.clone());
        tasks.push(DownloadTask {
            url: plan.new_file.url.clone(),
            dest: mods_dir.join(&plan.new_file.filename),
            sha1: plan.new_file.hashes.sha1.clone(),
            label: plan.new_file.filename.clone(),
        });
    }

    download_many_with_progress(client, tasks, accent, "Updating").await?;

    for (plan, old_path) in plans.iter().zip(old_paths.iter()) {
        let new_path = mods_dir.join(&plan.new_file.filename);
        if old_path != &new_path && old_path.is_file() {
            let _ = fs::remove_file(old_path);
        }
    }

    Ok(plans.len())
}
