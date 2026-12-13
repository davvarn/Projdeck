use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortBy {
    #[default]
    ModifiedDesc,
    ModifiedAsc,
    NameAsc,
    NameDesc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CaseStyle {
    #[default]
    Keep,
    KebabCase,
    SnakeCase,
    PascalCase,
    CamelCase,
    TitleCase,
    Lowercase,
    Uppercase,
}

impl CaseStyle {
    pub const ALL: &'static [CaseStyle] = &[
        CaseStyle::Keep,
        CaseStyle::KebabCase,
        CaseStyle::SnakeCase,
        CaseStyle::PascalCase,
        CaseStyle::CamelCase,
        CaseStyle::TitleCase,
        CaseStyle::Lowercase,
        CaseStyle::Uppercase,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CaseStyle::Keep => "Keep original",
            CaseStyle::KebabCase => "kebab-case",
            CaseStyle::SnakeCase => "snake_case",
            CaseStyle::PascalCase => "PascalCase",
            CaseStyle::CamelCase => "camelCase",
            CaseStyle::TitleCase => "Title Case",
            CaseStyle::Lowercase => "lowercase",
            CaseStyle::Uppercase => "UPPERCASE",
        }
    }
}

/// RGB accent color stored cleanly in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccentColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl AccentColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_color32(self) -> eframe::egui::Color32 {
        eframe::egui::Color32::from_rgb(self.r, self.g, self.b)
    }

    /// Curated modern palette for tab customization.
    pub const PRESETS: &'static [(&'static str, AccentColor)] = &[
        ("Amber", AccentColor::new(245, 158, 11)),
        ("Blue", AccentColor::new(59, 130, 246)),
        ("Emerald", AccentColor::new(16, 185, 129)),
        ("Violet", AccentColor::new(139, 92, 246)),
        ("Rose", AccentColor::new(244, 63, 94)),
        ("Cyan", AccentColor::new(6, 182, 212)),
        ("Indigo", AccentColor::new(99, 102, 241)),
        ("Orange", AccentColor::new(249, 115, 22)),
        ("Teal", AccentColor::new(20, 184, 166)),
        ("Pink", AccentColor::new(236, 72, 153)),
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabConfig {
    pub id: String,
    pub name: String,
    /// Short icon badge text (e.g. "3D", "APP", "WEB", or an emoji/symbol).
    pub badge: String,
    pub description: String,
    pub accent: AccentColor,
    /// One or more root directories on disk that belong to this purpose tab.
    pub root_folders: Vec<PathBuf>,
    /// How many folder levels below each root represent individual projects (1 = direct children, 2 = category/project).
    #[serde(default = "default_scan_depth")]
    pub scan_depth: u8,
    /// Default naming convention pre-selected when opening the Batch Renamer in this tab.
    #[serde(default)]
    pub default_case: CaseStyle,
}

fn default_scan_depth() -> u8 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub favorite: bool,
    pub tags: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub view_mode: ViewMode,
    pub sort_by: SortBy,
    pub tabs: Vec<TabConfig>,
    /// Metadata keyed by normalized path string so we never pollute user project folders.
    #[serde(default)]
    pub project_meta: HashMap<String, ProjectMeta>,
    /// Folder names skipped during scanning.
    #[serde(default = "default_ignored_folders")]
    pub ignored_folders: Vec<String>,
}

pub fn default_ignored_folders() -> Vec<String> {
    vec![
        ".git".into(),
        ".svn".into(),
        ".hg".into(),
        ".vscode".into(),
        ".idea".into(),
        "node_modules".into(),
        "target".into(),
        "dist".into(),
        "build".into(),
        "__pycache__".into(),
        ".venv".into(),
        "venv".into(),
        "$RECYCLE.BIN".into(),
        "System Volume Information".into(),
    ]
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            view_mode: ViewMode::Grid,
            sort_by: SortBy::ModifiedDesc,
            tabs: default_tabs(),
            project_meta: HashMap::new(),
            ignored_folders: default_ignored_folders(),
        }
    }
}

pub fn default_tabs() -> Vec<TabConfig> {
    vec![
        TabConfig {
            id: "3d-cad".into(),
            name: "3D / CAD".into(),
            badge: "3D".into(),
            description: "3D models, CAD assemblies, prints, STL/STEP/OpenSCAD & Blender projects".into(),
            accent: AccentColor::new(245, 158, 11), // Amber
            root_folders: Vec::new(),
            scan_depth: 2,
            default_case: CaseStyle::SnakeCase,
        },
        TabConfig {
            id: "app-dev".into(),
            name: "App Development".into(),
            badge: "APP".into(),
            description: "Desktop, mobile, and native applications (Rust, Flutter, Swift, Kotlin, C#)".into(),
            accent: AccentColor::new(59, 130, 246), // Blue
            root_folders: Vec::new(),
            scan_depth: 1,
            default_case: CaseStyle::KebabCase,
        },
        TabConfig {
            id: "web-dev".into(),
            name: "Website Development".into(),
            badge: "WEB".into(),
            description: "Websites, web apps, landing pages, APIs, and full-stack projects".into(),
            accent: AccentColor::new(16, 185, 129), // Emerald
            root_folders: Vec::new(),
            scan_depth: 1,
            default_case: CaseStyle::KebabCase,
        },
        TabConfig {
            id: "tools-scripts".into(),
            name: "Tools & Scripts".into(),
            badge: "CLI".into(),
            description: "Utilities, automation scripts, plugins, and developer tools".into(),
            accent: AccentColor::new(139, 92, 246), // Violet
            root_folders: Vec::new(),
            scan_depth: 1,
            default_case: CaseStyle::KebabCase,
        },
        TabConfig {
            id: "design-media".into(),
            name: "Design & Media".into(),
            badge: "ART".into(),
            description: "Graphics, UI mockups, branding assets, audio, and video projects".into(),
            accent: AccentColor::new(244, 63, 94), // Rose
            root_folders: Vec::new(),
            scan_depth: 1,
            default_case: CaseStyle::TitleCase,
        },
    ]
}

pub fn config_path() -> PathBuf {
    config_path_for("projdeck")
}

fn legacy_config_path() -> PathBuf {
    config_path_for("project-organizer")
}

fn config_path_for(app_dir: &str) -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join(app_dir).join("config.json");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(app_dir)
            .join("config.json");
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join(app_dir).join("config.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join(app_dir)
                .join("config.json");
        }
    }

    PathBuf::from(format!("{app_dir}-config.json"))
}

pub fn normalize_path_key(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        let raw = fs::read_to_string(&path).or_else(|_| fs::read_to_string(legacy_config_path()));
        if let Ok(raw) = raw {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
                if cfg.tabs.is_empty() {
                    cfg.tabs = default_tabs();
                }
                if cfg.ignored_folders.is_empty() {
                    cfg.ignored_folders = default_ignored_folders();
                }
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))?;
        Ok(())
    }

    pub fn meta_for(&self, path: &Path) -> ProjectMeta {
        self.project_meta
            .get(&normalize_path_key(path))
            .cloned()
            .unwrap_or_default()
    }

    pub fn meta_for_mut(&mut self, path: &Path) -> &mut ProjectMeta {
        self.project_meta
            .entry(normalize_path_key(path))
            .or_default()
    }

    /// Migrate stored metadata (favorite, tags, note) AND any tab root folders when a folder
    /// (including a parent/ancestor folder higher up in the hierarchy!) is renamed.
    pub fn migrate_meta_path(&mut self, old_path: &Path, new_path: &Path) {
        let old_key = normalize_path_key(old_path);
        let new_key = normalize_path_key(new_path);
        if old_key == new_key {
            return;
        }

        // 1. Update exact metadata key AND any descendant keys under old_path/
        let old_prefix = format!("{old_key}/");
        let keys_to_move: Vec<String> = self
            .project_meta
            .keys()
            .filter(|k| *k == &old_key || k.starts_with(&old_prefix))
            .cloned()
            .collect();
        for k in keys_to_move {
            if let Some(meta) = self.project_meta.remove(&k) {
                let updated = if k == old_key {
                    new_key.clone()
                } else {
                    format!("{new_key}/{}", &k[old_prefix.len()..])
                };
                self.project_meta.insert(updated, meta);
            }
        }

        // 2. Update any tab root_folders that equal or live inside old_path
        for tab in &mut self.tabs {
            for root in &mut tab.root_folders {
                let rk = normalize_path_key(root);
                if rk == old_key {
                    *root = new_path.to_path_buf();
                } else if let Ok(rel) = root.strip_prefix(old_path) {
                    *root = new_path.join(rel);
                }
            }
        }
    }
}
