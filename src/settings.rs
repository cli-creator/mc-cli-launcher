use std::fs;
use std::path::Path;

use crossterm::style::Color;
use serde::{Deserialize, Serialize};
use sysinfo::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentColor {
    Cyan,
    Green,
    Amber,
    Purple,
    Monochrome,
}

impl AccentColor {
    pub const ALL: [AccentColor; 5] = [
        AccentColor::Cyan,
        AccentColor::Green,
        AccentColor::Amber,
        AccentColor::Purple,
        AccentColor::Monochrome,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            AccentColor::Cyan => "Cyan",
            AccentColor::Green => "Green",
            AccentColor::Amber => "Amber",
            AccentColor::Purple => "Purple",
            AccentColor::Monochrome => "White / Monochrome",
        }
    }

    pub fn to_crossterm_color(&self) -> Color {
        match self {
            AccentColor::Cyan => Color::Cyan,
            AccentColor::Green => Color::Green,
            AccentColor::Amber => Color::Rgb {
                r: 255,
                g: 191,
                b: 0,
            },
            AccentColor::Purple => Color::Rgb {
                r: 185,
                g: 120,
                b: 255,
            },
            AccentColor::Monochrome => Color::White,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuMode {
    Auto,
    Discrete,
    Integrated,
}

impl GpuMode {
    pub const ALL: [GpuMode; 3] = [GpuMode::Auto, GpuMode::Discrete, GpuMode::Integrated];

    pub fn name(&self) -> &'static str {
        match self {
            GpuMode::Auto => "Auto (System Default)",
            GpuMode::Discrete => "Discrete GPU (dGPU / High Performance)",
            GpuMode::Integrated => "Integrated GPU (iGPU / Power Saving)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            GpuMode::Auto => "Auto",
            GpuMode::Discrete => "dGPU",
            GpuMode::Integrated => "iGPU",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JavaMode {
    Auto,
    Manual,
}

impl JavaMode {
    pub const ALL: [JavaMode; 2] = [JavaMode::Auto, JavaMode::Manual];

    pub fn name(&self) -> &'static str {
        match self {
            JavaMode::Auto => "Auto (Detect system / Adoptium API download)",
            JavaMode::Manual => "Manual (Custom Java path & JVM args)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            JavaMode::Auto => "Auto",
            JavaMode::Manual => "Manual",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub accent_color: AccentColor,
    pub ram_min_mb: u64,
    pub ram_max_mb: u64,
    pub gpu_mode: GpuMode,
    pub java_mode: JavaMode,
    pub custom_java_path: Option<String>,
    pub custom_jvm_args: Vec<String>,
    pub msa_client_id: String,
    pub github_repo: String,
}

impl Default for Settings {
    fn default() -> Self {
        let ram = query_system_ram();
        let recommended_max = if ram.total_mb >= 16384 {
            4096
        } else if ram.total_mb >= 8192 {
            3072
        } else {
            2048
        };
        Self {
            accent_color: AccentColor::Cyan,
            ram_min_mb: 512,
            ram_max_mb: recommended_max,
            gpu_mode: GpuMode::Auto,
            java_mode: JavaMode::Auto,
            custom_java_path: None,
            custom_jvm_args: vec![
                "-XX:+UnlockExperimentalVMOptions".to_string(),
                "-XX:+UseG1GC".to_string(),
                "-XX:G1NewSizePercent=20".to_string(),
                "-XX:G1ReservePercent=20".to_string(),
                "-XX:MaxGCPauseMillis=50".to_string(),
                "-XX:G1HeapRegionSize=32M".to_string(),
            ],
            msa_client_id: std::env::var("MC_MSA_CLIENT_ID")
                .unwrap_or_else(|_| "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb".to_string()),
            github_repo: std::env::var("MC_LAUNCHER_REPO")
                .unwrap_or_else(|_| "cli-creator/mc-cli-launcher".to_string()),
        }
    }
}

impl Settings {
    pub fn load_or_create(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            let defaults = Self::default();
            defaults.save(path)?;
            return Ok(defaults);
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read settings {}: {e}", path.display()))?;
        let mut parsed: Settings = serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse settings {}: {e}", path.display()))?;
        if parsed.ram_max_mb < 512 {
            parsed.ram_max_mb = 512;
        }
        if parsed.ram_min_mb < 256 {
            parsed.ram_min_mb = 256;
        }
        if parsed.ram_min_mb > parsed.ram_max_mb {
            parsed.ram_min_mb = parsed.ram_max_mb;
        }
        Ok(parsed)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create settings dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        fs::write(path, json)
            .map_err(|e| format!("Failed to write settings {}: {e}", path.display()))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SystemRamInfo {
    pub total_mb: u64,
    pub available_mb: u64,
}

pub fn query_system_ram() -> SystemRamInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_mb = sys.total_memory() / (1024 * 1024);
    let available_mb = sys.available_memory() / (1024 * 1024);
    SystemRamInfo {
        total_mb: total_mb.max(1024),
        available_mb,
    }
}
