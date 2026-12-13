use crate::config::{AccentColor, TabConfig};
use chrono::{DateTime, Local};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct IndexedEntry {
    pub rel_path: String,
    pub rel_path_lower: String,
    pub full_path: PathBuf,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct ProjectEntry {
    pub name: String,
    pub path: PathBuf,
    pub parent_label: String,
    pub tab_id: String,
    pub tab_name: String,
    pub tab_accent: AccentColor,
    pub modified: Option<SystemTime>,
    pub file_count: usize,
    pub subfolder_count: usize,
    pub detected_kinds: Vec<String>,
    pub has_git: bool,
    pub indexed_entries: Vec<IndexedEntry>,
}

#[derive(Debug, Clone)]
pub struct DirItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Scans all root folders configured for a single tab.
pub fn scan_tab_projects(tab: &TabConfig, ignored_folders: &[String]) -> Vec<ProjectEntry> {
    let ignored: HashSet<String> = ignored_folders
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    let mut results = Vec::new();
    let mut seen_paths = HashSet::new();

    for root in &tab.root_folders {
        if !root.exists() || !root.is_dir() {
            continue;
        }
        collect_projects_at_depth(
            root,
            root,
            tab,
            tab.scan_depth.max(1),
            1,
            &ignored,
            &mut seen_paths,
            &mut results,
        );
    }

    results
}

#[allow(clippy::too_many_arguments)]
fn collect_projects_at_depth(
    root: &Path,
    current: &Path,
    tab: &TabConfig,
    target_depth: u8,
    current_depth: u8,
    ignored: &HashSet<String>,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<ProjectEntry>,
) {
    let Ok(read_dir) = fs::read_dir(current) else {
        return;
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || ignored.contains(&name.to_lowercase()) {
            continue;
        }

        if current_depth < target_depth {
            // If this folder itself looks like a concrete project (e.g. has Cargo.toml, package.json, .git, etc.),
            // list it directly instead of descending into its internals.
            if looks_like_leaf_project(&path) {
                push_project_entry(root, &path, tab, ignored, seen, out);
            } else {
                // Check if it contains any non-ignored subdirectories; if not, treat it as a project itself.
                let has_sub_dirs = has_visible_subdirectories(&path, ignored);
                if has_sub_dirs {
                    collect_projects_at_depth(
                        root,
                        &path,
                        tab,
                        target_depth,
                        current_depth + 1,
                        ignored,
                        seen,
                        out,
                    );
                } else {
                    push_project_entry(root, &path, tab, ignored, seen, out);
                }
            }
        } else {
            push_project_entry(root, &path, tab, ignored, seen, out);
        }
    }
}

fn has_visible_subdirectories(dir: &Path, ignored: &HashSet<String>) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for e in entries.flatten() {
        if e.path().is_dir() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') && !ignored.contains(&name.to_lowercase()) {
                return true;
            }
        }
    }
    false
}

fn looks_like_leaf_project(dir: &Path) -> bool {
    const MARKERS: &[&str] = &[
        ".git",
        "Cargo.toml",
        "package.json",
        "pubspec.yaml",
        "pyproject.toml",
        "go.mod",
        "CMakeLists.txt",
        "index.html",
    ];
    MARKERS.iter().any(|m| dir.join(m).exists())
}

fn push_project_entry(
    root: &Path,
    path: &Path,
    tab: &TabConfig,
    ignored: &HashSet<String>,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<ProjectEntry>,
) {
    if !seen.insert(path.to_path_buf()) {
        return;
    }

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());

    let parent_label = path
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .map(|rel| {
            let s = rel.to_string_lossy().replace('\\', "/");
            if s.is_empty() {
                root.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| root.to_string_lossy().to_string())
            } else {
                s
            }
        })
        .unwrap_or_else(|| {
            root.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| root.to_string_lossy().to_string())
        });

    let (file_count, subfolder_count, detected_kinds, has_git, latest_mod) =
        inspect_project_folder(path);

    let mut indexed_entries = Vec::new();
    index_project_contents(path, path, ignored, 0, 4, 600, &mut indexed_entries);

    let modified = latest_mod.or_else(|| fs::metadata(path).and_then(|m| m.modified()).ok());

    out.push(ProjectEntry {
        name,
        path: path.to_path_buf(),
        parent_label,
        tab_id: tab.id.clone(),
        tab_name: tab.name.clone(),
        tab_accent: tab.accent,
        modified,
        file_count,
        subfolder_count,
        detected_kinds,
        has_git,
        indexed_entries,
    });
}

fn index_project_contents(
    project_root: &Path,
    current_dir: &Path,
    ignored: &HashSet<String>,
    depth: u8,
    max_depth: u8,
    max_entries: usize,
    out: &mut Vec<IndexedEntry>,
) {
    if depth >= max_depth || out.len() >= max_entries {
        return;
    }
    let Ok(read_dir) = fs::read_dir(current_dir) else {
        return;
    };

    for entry in read_dir.flatten() {
        if out.len() >= max_entries {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let is_dir = entry
            .file_type()
            .map(|ft| ft.is_dir())
            .unwrap_or_else(|_| path.is_dir());

        if is_dir && (name.starts_with('.') || ignored.contains(&lower)) {
            continue;
        }
        if !is_dir && lower == ".ds_store" {
            continue;
        }

        let rel_path = path
            .strip_prefix(project_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| name.clone());
        let rel_path_lower = rel_path.to_lowercase();

        out.push(IndexedEntry {
            rel_path,
            rel_path_lower,
            full_path: path.clone(),
            is_dir,
        });

        if is_dir {
            index_project_contents(
                project_root,
                &path,
                ignored,
                depth + 1,
                max_depth,
                max_entries,
                out,
            );
        }
    }
}

fn inspect_project_folder(dir: &Path) -> (usize, usize, Vec<String>, bool, Option<SystemTime>) {
    let mut file_count = 0usize;
    let mut subfolder_count = 0usize;
    let mut kinds: Vec<String> = Vec::new();
    let mut has_git = false;
    let mut latest_mod = fs::metadata(dir).and_then(|m| m.modified()).ok();

    let mut add_kind = |label: &str| {
        if !kinds.iter().any(|k| k == label) {
            kinds.push(label.to_string());
        }
    };

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().to_string();
            let lower = fname.to_lowercase();

            if lower == ".git" {
                has_git = true;
                continue;
            }

            if let Ok(meta) = entry.metadata() {
                if let Ok(m) = meta.modified() {
                    latest_mod = Some(match latest_mod {
                        Some(prev) if prev > m => prev,
                        _ => m,
                    });
                }
                if meta.is_dir() {
                    if !fname.starts_with('.') {
                        subfolder_count += 1;
                    }
                    continue;
                }
            }

            file_count += 1;

            match lower.as_str() {
                "cargo.toml" => add_kind("Rust"),
                "package.json" => add_kind("Node / JS"),
                "tsconfig.json" => add_kind("TypeScript"),
                "pubspec.yaml" => add_kind("Flutter"),
                "pyproject.toml" | "requirements.txt" => add_kind("Python"),
                "go.mod" => add_kind("Go"),
                "index.html" => add_kind("Web"),
                "astro.config.mjs" | "astro.config.ts" => add_kind("Astro"),
                "next.config.js" | "next.config.mjs" | "next.config.ts" => add_kind("Next.js"),
                "vite.config.ts" | "vite.config.js" => add_kind("Vite"),
                "dockerfile" | "docker-compose.yml" => add_kind("Docker"),
                _ => {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        match ext.to_lowercase().as_str() {
                            "stl" | "3mf" | "obj" => add_kind("3D Mesh"),
                            "step" | "stp" | "iges" | "f3d" => add_kind("CAD"),
                            "scad" => add_kind("OpenSCAD"),
                            "sc" | "solidcraft" => add_kind("SolidCraft"),
                            "blend" => add_kind("Blender"),
                            "fig" | "psd" | "ai" | "svg" => add_kind("Design"),
                            "rs" => add_kind("Rust"),
                            "py" => add_kind("Python"),
                            "cs" | "sln" => add_kind("C#"),
                            "html" | "css" => add_kind("Web"),
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    kinds.truncate(3);
    (file_count, subfolder_count, kinds, has_git, latest_mod)
}

/// Lists direct files and subfolders inside a directory (for the project inspector & batch renamer).
pub fn list_directory_items(dir: &Path) -> Result<Vec<DirItem>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Cannot read folder: {e}"))?;
    let mut items = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" {
            continue;
        }
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(path.is_dir());
        let size_bytes = if is_dir {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };

        items.push(DirItem {
            name,
            path,
            is_dir,
            size_bytes,
        });
    }

    // Folders first, then files, alphabetically.
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(items)
}

/// Recursively collects files and subfolders inside `dir` (up to `max_depth`),
/// skipping ignored system/build directories. Used by the Recursive Batch Renamer.
pub fn list_directory_recursive(
    dir: &Path,
    ignored_folders: &[String],
    max_depth: u8,
) -> Vec<(PathBuf, bool)> {
    let ignored: HashSet<String> = ignored_folders.iter().map(|s| s.to_lowercase()).collect();
    let mut out = Vec::new();
    collect_recursive_items(dir, &ignored, 0, max_depth, 800, &mut out);
    out
}

fn collect_recursive_items(
    current: &Path,
    ignored: &HashSet<String>,
    depth: u8,
    max_depth: u8,
    max_items: usize,
    out: &mut Vec<(PathBuf, bool)>,
) {
    if depth >= max_depth || out.len() >= max_items {
        return;
    }
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    let mut level_items: Vec<(PathBuf, bool, String)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let is_dir = entry
            .file_type()
            .map(|ft| ft.is_dir())
            .unwrap_or_else(|_| path.is_dir());
        if is_dir && (name.starts_with('.') || ignored.contains(&lower)) {
            continue;
        }
        level_items.push((path, is_dir, lower));
    }
    level_items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

    for (path, is_dir, _) in level_items {
        if out.len() >= max_items {
            break;
        }
        out.push((path.clone(), is_dir));
        if is_dir {
            collect_recursive_items(&path, ignored, depth + 1, max_depth, max_items, out);
        }
    }
}

pub fn format_relative_time(time: Option<SystemTime>) -> String {
    let Some(t) = time else {
        return "Unknown".to_string();
    };
    let dt: DateTime<Local> = t.into();
    let now = Local::now();
    let diff = now.signed_duration_since(dt);

    if diff.num_minutes() < 1 {
        "Just now".to_string()
    } else if diff.num_hours() < 1 {
        format!("{}m ago", diff.num_minutes())
    } else if diff.num_hours() < 24 {
        format!("{}h ago", diff.num_hours())
    } else if diff.num_days() < 7 {
        format!("{}d ago", diff.num_days())
    } else {
        dt.format("%Y-%m-%d").to_string()
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
