use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl LauncherPaths {
    pub fn resolve() -> Self {
        if let Some(proj) = ProjectDirs::from("io", "mccli", "mc-cli-launcher") {
            Self {
                config_dir: proj.config_dir().to_path_buf(),
                data_dir: proj.data_local_dir().to_path_buf(),
                cache_dir: proj.cache_dir().to_path_buf(),
            }
        } else {
            let base = PathBuf::from(".mc-cli-launcher");
            Self {
                config_dir: base.join("config"),
                data_dir: base.join("data"),
                cache_dir: base.join("cache"),
            }
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        let dirs = [
            &self.config_dir,
            &self.data_dir,
            &self.cache_dir,
            &self.instances_root(),
            &self.mc_common_dir(),
            &self.versions_dir(),
            &self.libraries_dir(),
            &self.assets_dir(),
            &self.assets_indexes_dir(),
            &self.assets_objects_dir(),
            &self.runtimes_dir(),
            &self.tools_dir(),
        ];
        for d in dirs {
            fs::create_dir_all(d)
                .map_err(|e| format!("Failed to create directory {}: {e}", d.display()))?;
        }
        self.ensure_launcher_profiles_json()?;
        Ok(())
    }

    pub fn ensure_launcher_profiles_json(&self) -> Result<(), String> {
        let lp = self.mc_common_dir().join("launcher_profiles.json");
        if !lp.exists() {
            let stub = serde_json::json!({
                "profiles": {},
                "settings": {},
                "version": 3
            });
            fs::write(&lp, serde_json::to_string_pretty(&stub).unwrap())
                .map_err(|e| format!("Failed to create launcher_profiles.json: {e}"))?;
        }
        Ok(())
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.config_dir.join("accounts.json")
    }

    pub fn instances_file(&self) -> PathBuf {
        self.config_dir.join("instances.json")
    }

    pub fn instances_root(&self) -> PathBuf {
        self.data_dir.join("instances")
    }

    pub fn mc_common_dir(&self) -> PathBuf {
        self.data_dir.join("mc_common")
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.mc_common_dir().join("versions")
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.mc_common_dir().join("libraries")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.mc_common_dir().join("assets")
    }

    pub fn assets_indexes_dir(&self) -> PathBuf {
        self.assets_dir().join("indexes")
    }

    pub fn assets_objects_dir(&self) -> PathBuf {
        self.assets_dir().join("objects")
    }

    pub fn runtimes_dir(&self) -> PathBuf {
        self.data_dir.join("runtimes")
    }

    pub fn tools_dir(&self) -> PathBuf {
        self.data_dir.join("tools")
    }

    pub fn authlib_injector_path(&self) -> PathBuf {
        self.tools_dir().join("authlib-injector.jar")
    }

    pub fn version_manifest_cache(&self) -> PathBuf {
        self.cache_dir.join("version_manifest_v2.json")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AccountKind {
    Offline,
    Microsoft {
        access_token: String,
        refresh_token: Option<String>,
        xuid: Option<String>,
        expires_at_unix: u64,
    },
    ElyBy {
        access_token: String,
        client_token: String,
        login_identity: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: AccountKind,
}

impl Account {
    pub fn kind_label(&self) -> &'static str {
        match &self.kind {
            AccountKind::Offline => "Offline",
            AccountKind::Microsoft { .. } => "Microsoft",
            AccountKind::ElyBy { .. } => "Ely.by",
        }
    }

    pub fn access_token(&self) -> &str {
        match &self.kind {
            AccountKind::Offline => "0",
            AccountKind::Microsoft { access_token, .. } => access_token.as_str(),
            AccountKind::ElyBy { access_token, .. } => access_token.as_str(),
        }
    }

    pub fn user_type(&self) -> &'static str {
        match &self.kind {
            AccountKind::Offline => "legacy",
            AccountKind::Microsoft { .. } => "msa",
            AccountKind::ElyBy { .. } => "mojang",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountsStore {
    pub accounts: Vec<Account>,
    pub active_account_id: Option<String>,
}

impl AccountsStore {
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read accounts {}: {e}", path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse accounts {}: {e}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create accounts dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize accounts: {e}"))?;
        fs::write(path, json)
            .map_err(|e| format!("Failed to write accounts {}: {e}", path.display()))
    }

    pub fn active_account(&self) -> Option<&Account> {
        let id = self.active_account_id.as_deref()?;
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn active_account_mut(&mut self) -> Option<&mut Account> {
        let id = self.active_account_id.clone()?;
        self.accounts.iter_mut().find(|a| a.id == id)
    }

    pub fn upsert_and_activate(&mut self, account: Account) {
        let id = account.id.clone();
        if let Some(existing) = self.accounts.iter_mut().find(|a| a.id == id) {
            *existing = account;
        } else {
            self.accounts.push(account);
        }
        self.active_account_id = Some(id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModLoaderKind {
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl ModLoaderKind {
    pub const ALL: [ModLoaderKind; 5] = [
        ModLoaderKind::Vanilla,
        ModLoaderKind::Fabric,
        ModLoaderKind::Quilt,
        ModLoaderKind::Forge,
        ModLoaderKind::NeoForge,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            ModLoaderKind::Vanilla => "Vanilla",
            ModLoaderKind::Fabric => "Fabric",
            ModLoaderKind::Quilt => "Quilt",
            ModLoaderKind::Forge => "Forge",
            ModLoaderKind::NeoForge => "NeoForge",
        }
    }

    pub fn modrinth_slug(&self) -> Option<&'static str> {
        match self {
            ModLoaderKind::Vanilla => None,
            ModLoaderKind::Fabric => Some("fabric"),
            ModLoaderKind::Quilt => Some("quilt"),
            ModLoaderKind::Forge => Some("forge"),
            ModLoaderKind::NeoForge => Some("neoforge"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: ModLoaderKind,
    pub loader_version: Option<String>,
    pub created_at_unix: u64,
    pub last_played_unix: Option<u64>,
}

impl Instance {
    pub fn instance_dir(&self, paths: &LauncherPaths) -> PathBuf {
        paths.instances_root().join(&self.id)
    }

    pub fn mods_dir(&self, paths: &LauncherPaths) -> PathBuf {
        self.instance_dir(paths).join("mods")
    }

    pub fn natives_dir(&self, paths: &LauncherPaths) -> PathBuf {
        self.instance_dir(paths).join("natives")
    }

    pub fn ensure_structure(&self, paths: &LauncherPaths) -> Result<(), String> {
        let root = self.instance_dir(paths);
        for sub in ["", "mods", "config", "natives", "logs", "crash-reports", "saves"] {
            let p = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            fs::create_dir_all(&p)
                .map_err(|e| format!("Failed to create instance dir {}: {e}", p.display()))?;
        }
        Ok(())
    }

    pub fn loader_summary(&self) -> String {
        match &self.loader_version {
            Some(v) => format!("{} ({})", self.loader.display_name(), v),
            None => self.loader.display_name().to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstancesStore {
    pub instances: Vec<Instance>,
    pub active_instance_id: Option<String>,
}

impl InstancesStore {
    pub fn load_or_default(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read instances {}: {e}", path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse instances {}: {e}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create instances dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize instances: {e}"))?;
        fs::write(path, json)
            .map_err(|e| format!("Failed to write instances {}: {e}", path.display()))
    }

    pub fn active_instance(&self) -> Option<&Instance> {
        let id = self.active_instance_id.as_deref()?;
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn find_by_query(&self, query: &str) -> Option<&Instance> {
        let q = query.trim();
        if q.is_empty() {
            return self.active_instance();
        }
        if let Ok(num) = q.parse::<usize>()
            && num >= 1
            && num <= self.instances.len()
        {
            return Some(&self.instances[num - 1]);
        }
        self.instances
            .iter()
            .find(|i| i.id.eq_ignore_ascii_case(q) || i.name.eq_ignore_ascii_case(q))
    }

    pub fn slugify_unique(&self, name: &str) -> String {
        let mut base: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else if c == '-' || c == '_' || c == ' ' {
                    '-'
                } else {
                    '-'
                }
            })
            .collect();
        while base.contains("--") {
            base = base.replace("--", "-");
        }
        let base = base.trim_matches('-').to_string();
        let base = if base.is_empty() {
            "instance".to_string()
        } else {
            base
        };
        let mut candidate = base.clone();
        let mut n = 2usize;
        while self.instances.iter().any(|i| i.id == candidate) {
            candidate = format!("{base}-{n}");
            n += 1;
        }
        candidate
    }

    pub fn add_and_select(&mut self, inst: Instance) {
        let id = inst.id.clone();
        self.instances.push(inst);
        self.active_instance_id = Some(id);
    }

    pub fn mark_played(&mut self, id: &str) {
        if let Some(inst) = self.instances.iter_mut().find(|i| i.id == id) {
            inst.last_played_unix = Some(now_unix());
        }
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn system_username() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PLAYER".to_string())
}
