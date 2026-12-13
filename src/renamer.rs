use crate::config::CaseStyle;
use chrono::Local;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenameScope {
    #[default]
    Both,
    FoldersOnly,
    FilesOnly,
}

impl RenameScope {
    pub fn label(self) -> &'static str {
        match self {
            RenameScope::Both => "Files & Folders",
            RenameScope::FoldersOnly => "Folders only",
            RenameScope::FilesOnly => "Files only",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenameRules {
    pub case_style: CaseStyle,
    pub find: String,
    pub replace: String,
    pub use_regex: bool,
    pub prefix: String,
    pub suffix: String,
    pub skip_duplicate_prefix: bool,
    pub strip_leading_tag: bool,
    pub auto_number: bool,
    pub number_start: usize,
    pub number_padding: usize,
    pub number_separator: String,
    pub clean_special_chars: bool,
    pub preserve_extension: bool,
    pub scope: RenameScope,
    pub extension_filter: String,
    pub name_filter: String,
}

impl Default for RenameRules {
    fn default() -> Self {
        Self {
            case_style: CaseStyle::Keep,
            find: String::new(),
            replace: String::new(),
            use_regex: false,
            prefix: String::new(),
            suffix: String::new(),
            skip_duplicate_prefix: true,
            strip_leading_tag: false,
            auto_number: false,
            number_start: 1,
            number_padding: 2,
            number_separator: "_".to_string(),
            clean_special_chars: false,
            preserve_extension: true,
            scope: RenameScope::Both,
            extension_filter: String::new(),
            name_filter: String::new(),
        }
    }
}

/// Quick one-click prefix presets for fast organization.
pub const PREFIX_PRESETS: &[(&str, &str)] = &[
    ("(DEV) ", "(DEV) "),
    ("[WIP] ", "[WIP] "),
    ("[DONE] ", "[DONE] "),
    ("[ARCHIVE] ", "[ARCHIVE] "),
    ("FINAL_", "FINAL_"),
    ("{date}_", "{date}_"),
    ("v1_", "v1_"),
    ("BACKUP_", "BACKUP_"),
];

#[derive(Debug, Clone)]
pub struct RenameTarget {
    pub path: PathBuf,
    pub is_dir: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewStatus {
    Unchanged,
    Ready,
    Invalid(String),
    Collision(String),
}

#[derive(Debug, Clone)]
pub struct RenamePreviewItem {
    pub original_path: PathBuf,
    pub is_dir: bool,
    pub original_name: String,
    pub new_name: String,
    pub new_path: PathBuf,
    pub selected: bool,
    pub status: PreviewStatus,
}

#[derive(Debug, Clone)]
pub struct RenameOp {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone)]
pub struct UndoBatch {
    pub description: String,
    /// Operations to execute in order to revert the previous batch.
    pub reverse_ops: Vec<RenameOp>,
}

/// Validates a single filename or folder name across OS rules (especially strict Windows rules).
pub fn validate_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".into());
    }
    if name == "." || name == ".." {
        return Err("Reserved path name".into());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Cannot end with a dot or space".into());
    }
    const INVALID_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    if let Some(bad) = name.chars().find(|c| INVALID_CHARS.contains(c) || c.is_control()) {
        return Err(format!("Contains invalid character '{bad}'"));
    }

    // Windows reserved device names (CON, PRN, AUX, NUL, COM1..9, LPT1..9)
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err(format!("'{stem}' is a reserved Windows name"));
    }

    Ok(())
}

/// Splits a name into meaningful words handling spaces, hyphens, underscores, dots, and camelCase/PascalCase.
pub fn split_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = input.chars().collect();

    for i in 0..chars.len() {
        let ch = chars[i];
        if !ch.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }

        if !current.is_empty() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let boundary = (prev.is_lowercase() && ch.is_uppercase())
                || (prev.is_uppercase() && ch.is_uppercase() && next_is_lower);

            if boundary {
                words.push(std::mem::take(&mut current));
            }
        }
        current.push(ch);
    }

    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn capitalize_word(w: &str) -> String {
    let mut chars = w.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut s = first.to_uppercase().to_string();
            s.push_str(&chars.as_str().to_lowercase());
            s
        }
    }
}

pub fn apply_case(stem: &str, style: CaseStyle) -> String {
    match style {
        CaseStyle::Keep => stem.to_string(),
        CaseStyle::Lowercase => stem.to_lowercase(),
        CaseStyle::Uppercase => stem.to_uppercase(),
        CaseStyle::KebabCase => split_words(stem)
            .into_iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("-"),
        CaseStyle::SnakeCase => split_words(stem)
            .into_iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("_"),
        CaseStyle::PascalCase => split_words(stem)
            .into_iter()
            .map(|w| capitalize_word(&w))
            .collect::<String>(),
        CaseStyle::CamelCase => {
            let words = split_words(stem);
            let mut out = String::new();
            for (idx, w) in words.into_iter().enumerate() {
                if idx == 0 {
                    out.push_str(&w.to_lowercase());
                } else {
                    out.push_str(&capitalize_word(&w));
                }
            }
            out
        }
        CaseStyle::TitleCase => split_words(stem)
            .into_iter()
            .map(|w| capitalize_word(&w))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn clean_stem(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut last_was_sep = false;
    for ch in stem.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_was_sep = false;
        } else if ch == ' ' || ch == '-' || ch == '_' {
            if !last_was_sep && !out.is_empty() {
                out.push(ch);
                last_was_sep = true;
            }
        }
    }
    out.trim_matches(|c| c == ' ' || c == '-' || c == '_')
        .to_string()
}

fn strip_leading_tags(stem: &str) -> String {
    let mut s = stem.trim_start();
    loop {
        if let Some(rest) = s.strip_prefix('(') {
            if let Some(close) = rest.find(')') {
                s = rest[close + 1..].trim_start_matches([' ', '_', '-']);
                continue;
            }
        }
        if let Some(rest) = s.strip_prefix('[') {
            if let Some(close) = rest.find(']') {
                s = rest[close + 1..].trim_start_matches([' ', '_', '-']);
                continue;
            }
        }
        // Strip leading numeric index like "01_" or "02-"
        let digits: usize = s.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            let after = &s[digits..];
            if let Some(rest) = after.strip_prefix('_').or_else(|| after.strip_prefix('-')).or_else(|| after.strip_prefix(' ')) {
                if !rest.is_empty() {
                    s = rest;
                    continue;
                }
            }
        }
        break;
    }
    if s.is_empty() {
        stem.to_string()
    } else {
        s.to_string()
    }
}

fn expand_tokens(template: &str) -> String {
    if template.contains("{date}") {
        let today = Local::now().format("%Y-%m-%d").to_string();
        template.replace("{date}", &today)
    } else {
        template.to_string()
    }
}

/// Computes a new filename/folder name given the rules and optional 0-based index for numbering.
pub fn compute_new_name(
    original: &str,
    is_dir: bool,
    rules: &RenameRules,
    seq_index: usize,
    compiled_regex: Option<&Regex>,
) -> String {
    let (mut stem, ext) = if !is_dir && rules.preserve_extension {
        if let Some(dot_idx) = original.rfind('.') {
            if dot_idx > 0 {
                (
                    original[..dot_idx].to_string(),
                    Some(original[dot_idx..].to_string()),
                )
            } else {
                (original.to_string(), None)
            }
        } else {
            (original.to_string(), None)
        }
    } else {
        (original.to_string(), None)
    };

    // 0. Optional strip leading bracket/paren tag like "(DEV) ", "[WIP] ", "01_"
    if rules.strip_leading_tag {
        stem = strip_leading_tags(&stem);
    }

    // 1. Find & Replace
    if !rules.find.is_empty() {
        if rules.use_regex {
            if let Some(re) = compiled_regex {
                stem = re.replace_all(&stem, rules.replace.as_str()).to_string();
            }
        } else {
            stem = stem.replace(&rules.find, &rules.replace);
        }
    }

    // 2. Clean special chars
    if rules.clean_special_chars {
        stem = clean_stem(&stem);
    }

    // 3. Case style
    if rules.case_style != CaseStyle::Keep {
        let converted = apply_case(&stem, rules.case_style);
        if !converted.is_empty() {
            stem = converted;
        }
    }

    // 4. Prefix & Suffix (with {date} token & duplicate-prefix protection)
    let prefix = expand_tokens(&rules.prefix);
    let suffix = expand_tokens(&rules.suffix);
    if !prefix.is_empty() {
        let already_has = rules.skip_duplicate_prefix
            && stem
                .to_lowercase()
                .starts_with(&prefix.to_lowercase());
        if !already_has {
            stem = format!("{prefix}{stem}");
        }
    }
    if !suffix.is_empty() {
        let already_has = rules.skip_duplicate_prefix
            && stem.to_lowercase().ends_with(&suffix.to_lowercase());
        if !already_has {
            stem = format!("{stem}{suffix}");
        }
    }

    // 5. Auto-numbering
    if rules.auto_number {
        let num = rules.number_start + seq_index;
        let width = rules.number_padding.clamp(1, 6);
        stem = format!("{num:0width$}{}{stem}", rules.number_separator);
    }

    match ext {
        Some(e) => format!("{stem}{e}"),
        None => stem,
    }
}

/// Builds a full live preview with collision & validity checks.
pub fn build_preview(
    targets: &[RenameTarget],
    rules: &RenameRules,
) -> Result<Vec<RenamePreviewItem>, String> {
    let compiled_regex = if rules.use_regex && !rules.find.is_empty() {
        Some(Regex::new(&rules.find).map_err(|e| format!("Invalid regex: {e}"))?)
    } else {
        None
    };

    let mut items = Vec::with_capacity(targets.len());
    let mut seq = 0usize;

    // Collect all original paths (case-folded on Windows) so we know which paths are being vacated.
    let mut active_sources: HashSet<String> = HashSet::new();

    for t in targets {
        let original_name = t
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        let scope_matches = match rules.scope {
            RenameScope::Both => true,
            RenameScope::FoldersOnly => t.is_dir,
            RenameScope::FilesOnly => !t.is_dir,
        };

        let ext_matches = {
            let filter = rules.extension_filter.trim().trim_start_matches('.').to_lowercase();
            if filter.is_empty() {
                true
            } else if t.is_dir {
                false
            } else {
                t.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        filter
                            .split(|c| c == ',' || c == ' ' || c == ';')
                            .filter(|s| !s.is_empty())
                            .any(|f| f.trim_start_matches('.') == e.to_lowercase())
                    })
            }
        };

        let name_matches = {
            let nf = rules.name_filter.trim().to_lowercase();
            nf.is_empty() || original_name.to_lowercase().contains(&nf)
        };

        let active = t.selected && scope_matches && ext_matches && name_matches;

        let new_name = if active {
            let n = compute_new_name(
                &original_name,
                t.is_dir,
                rules,
                seq,
                compiled_regex.as_ref(),
            );
            seq += 1;
            n
        } else {
            original_name.clone()
        };

        let new_path = t
            .path
            .parent()
            .map(|p| p.join(&new_name))
            .unwrap_or_else(|| PathBuf::from(&new_name));

        if active && new_name != original_name {
            active_sources.insert(path_cmp_key(&t.path));
        }

        items.push(RenamePreviewItem {
            original_path: t.path.clone(),
            is_dir: t.is_dir,
            original_name,
            new_name,
            new_path,
            selected: active,
            status: PreviewStatus::Unchanged,
        });
    }

    // Count target paths to detect internal batch collisions.
    let mut target_counts: HashMap<String, usize> = HashMap::new();
    for item in &items {
        if item.selected && item.new_name != item.original_name {
            *target_counts.entry(path_cmp_key(&item.new_path)).or_insert(0) += 1;
        }
    }

    for item in &mut items {
        if !item.selected || item.new_name == item.original_name {
            item.status = PreviewStatus::Unchanged;
            continue;
        }

        if let Err(msg) = validate_name(&item.new_name) {
            item.status = PreviewStatus::Invalid(msg);
            continue;
        }

        let target_key = path_cmp_key(&item.new_path);
        let orig_key = path_cmp_key(&item.original_path);

        if target_counts.get(&target_key).copied().unwrap_or(0) > 1 {
            item.status = PreviewStatus::Collision("Duplicate target name in batch".into());
            continue;
        }

        // Case-only rename on the same item is allowed (orig_key == target_key).
        // Otherwise, if target already exists on disk and isn't being vacated by another item in this batch, flag collision.
        if orig_key != target_key
            && item.new_path.exists()
            && !active_sources.contains(&target_key)
        {
            item.status = PreviewStatus::Collision("Already exists on disk".into());
            continue;
        }

        item.status = PreviewStatus::Ready;
    }

    Ok(items)
}

fn path_cmp_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Safely renames a single file or folder, including case-only renames on Windows NTFS.
pub fn rename_single(from: &Path, new_name: &str) -> Result<PathBuf, String> {
    validate_name(new_name)?;
    let parent = from
        .parent()
        .ok_or_else(|| "Cannot determine parent directory".to_string())?;
    let to = parent.join(new_name);

    if from == to {
        return Ok(to);
    }

    let same_ci = path_cmp_key(from) == path_cmp_key(&to);
    if !same_ci && to.exists() {
        return Err(format!("'{}' already exists", new_name));
    }

    if same_ci {
        // Two-step rename through a unique temp name so case-only renames work cleanly on Windows.
        let tmp = unique_temp_path(parent, new_name);
        fs::rename(from, &tmp).map_err(|e| format!("Rename failed: {e}"))?;
        if let Err(e) = fs::rename(&tmp, &to) {
            let _ = fs::rename(&tmp, from);
            return Err(format!("Rename failed: {e}"));
        }
    } else {
        fs::rename(from, &to).map_err(|e| format!("Rename failed: {e}"))?;
    }

    Ok(to)
}

fn unique_temp_path(parent: &Path, hint: &str) -> PathBuf {
    let mut counter = 0u32;
    loop {
        let candidate = parent.join(format!(".__projorg_tmp_{counter}_{hint}"));
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Executes all `Ready` items in a preview safely using a two-phase temp rename to avoid cycles/collisions,
/// returning `(applied_ops, undo_batch)`.
pub fn apply_preview_batch(
    preview: &[RenamePreviewItem],
    description: String,
) -> Result<(Vec<RenameOp>, UndoBatch), String> {
    let mut ready: Vec<&RenamePreviewItem> = preview
        .iter()
        .filter(|i| i.status == PreviewStatus::Ready)
        .collect();

    if ready.is_empty() {
        return Err("No valid items to rename".into());
    }

    // Sort deepest paths first so renaming a child and its parent folder in one recursive batch never breaks child paths.
    ready.sort_by(|a, b| {
        b.original_path
            .components()
            .count()
            .cmp(&a.original_path.components().count())
    });

    // Phase 1: Move all sources to temporary paths in their respective parent directories.
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(ready.len());
    for item in &ready {
        let parent = item
            .original_path
            .parent()
            .ok_or_else(|| format!("Missing parent for {}", item.original_name))?;
        let tmp = unique_temp_path(parent, &item.new_name);
        if let Err(e) = fs::rename(&item.original_path, &tmp) {
            // Rollback anything already staged.
            for (orig, staged_tmp, _) in staged.into_iter().rev() {
                let _ = fs::rename(&staged_tmp, &orig);
            }
            return Err(format!("Failed to rename '{}': {e}", item.original_name));
        }
        staged.push((item.original_path.clone(), tmp, item.new_path.clone()));
    }

    // Phase 2: Move all temporary paths to their final destinations.
    let mut completed: Vec<RenameOp> = Vec::with_capacity(staged.len());
    for idx in 0..staged.len() {
        let (ref orig, ref tmp, ref dest) = staged[idx];
        if let Err(e) = fs::rename(tmp, dest) {
            // Rollback completed + remaining staged items.
            for op in completed.iter().rev() {
                let _ = fs::rename(&op.to, &op.from);
            }
            for (o, t, _) in staged.iter().skip(idx) {
                let _ = fs::rename(t, o);
            }
            return Err(format!(
                "Failed to finalize rename to '{}': {e}",
                dest.display()
            ));
        }
        completed.push(RenameOp {
            from: orig.clone(),
            to: dest.clone(),
        });
    }

    let reverse_ops: Vec<RenameOp> = completed
        .iter()
        .rev()
        .map(|op| RenameOp {
            from: op.to.clone(),
            to: op.from.clone(),
        })
        .collect();

    let undo = UndoBatch {
        description,
        reverse_ops,
    };

    Ok((completed, undo))
}

/// Reverts a previously executed batch safely using the same two-phase strategy.
pub fn execute_undo(undo: &UndoBatch) -> Result<Vec<RenameOp>, String> {
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(undo.reverse_ops.len());
    for op in &undo.reverse_ops {
        let parent = op
            .from
            .parent()
            .ok_or_else(|| "Missing parent during undo".to_string())?;
        let hint = op
            .to
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "undo".into());
        let tmp = unique_temp_path(parent, &hint);
        fs::rename(&op.from, &tmp).map_err(|e| format!("Undo failed at '{}': {e}", op.from.display()))?;
        staged.push((op.from.clone(), tmp, op.to.clone()));
    }

    let mut applied = Vec::with_capacity(staged.len());
    for (from, tmp, to) in staged {
        fs::rename(&tmp, &to).map_err(|e| format!("Undo finalize failed: {e}"))?;
        applied.push(RenameOp { from, to });
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_case_conversions() {
        assert_eq!(apply_case("My Cool Project 2026", CaseStyle::KebabCase), "my-cool-project-2026");
        assert_eq!(apply_case("myCoolApp", CaseStyle::SnakeCase), "my_cool_app");
        assert_eq!(apply_case("my_cad_part-v2", CaseStyle::PascalCase), "MyCadPartV2");
        assert_eq!(apply_case("Website Redesign", CaseStyle::CamelCase), "websiteRedesign");
        assert_eq!(apply_case("stl_holder_v1", CaseStyle::TitleCase), "Stl Holder V1");
    }

    #[test]
    fn test_validate_name_windows_rules() {
        assert!(validate_name("valid-project_01").is_ok());
        assert!(validate_name("").is_err());
        assert!(validate_name("bad:name").is_err());
        assert!(validate_name("trailing.").is_err());
        assert!(validate_name("CON").is_err());
        assert!(validate_name("nul.txt").is_err());
    }

    #[test]
    fn test_preserve_extension_and_numbering() {
        let rules = RenameRules {
            case_style: CaseStyle::SnakeCase,
            auto_number: true,
            number_start: 1,
            number_padding: 2,
            number_separator: "_".into(),
            preserve_extension: true,
            ..Default::default()
        };
        assert_eq!(
            compute_new_name("Bracket Mount.STL", false, &rules, 0, None),
            "01_bracket_mount.STL"
        );
        assert_eq!(
            compute_new_name("My Folder.v2", true, &rules, 1, None),
            "02_my_folder_v2"
        );
    }

    #[test]
    fn test_batch_rename_and_undo_on_disk() {
        let dir = tempdir().unwrap();
        let p1 = dir.path().join("My Project One");
        let p2 = dir.path().join("Another Project");
        fs::create_dir(&p1).unwrap();
        fs::create_dir(&p2).unwrap();

        let targets = vec![
            RenameTarget {
                path: p1.clone(),
                is_dir: true,
                selected: true,
            },
            RenameTarget {
                path: p2.clone(),
                is_dir: true,
                selected: true,
            },
        ];
        let rules = RenameRules {
            case_style: CaseStyle::KebabCase,
            ..Default::default()
        };

        let preview = build_preview(&targets, &rules).unwrap();
        assert_eq!(preview.len(), 2);
        assert_eq!(preview[0].status, PreviewStatus::Ready);
        assert_eq!(preview[0].new_name, "my-project-one");
        assert_eq!(preview[1].new_name, "another-project");

        let (applied, undo) = apply_preview_batch(&preview, "Test batch".into()).unwrap();
        assert_eq!(applied.len(), 2);
        assert!(dir.path().join("my-project-one").exists());
        assert!(dir.path().join("another-project").exists());
        assert!(!p1.exists());

        execute_undo(&undo).unwrap();
        assert!(p1.exists());
        assert!(p2.exists());
    }

    #[test]
    fn test_case_only_rename_single() {
        let dir = tempdir().unwrap();
        let orig = dir.path().join("MyFolder");
        fs::create_dir(&orig).unwrap();

        let renamed = rename_single(&orig, "myfolder").unwrap();
        assert!(renamed.exists());
        assert_eq!(
            renamed.file_name().unwrap().to_string_lossy(),
            "myfolder"
        );
    }

    #[test]
    fn test_dev_prefix_and_duplicate_skip_and_strip() {
        let rules = RenameRules {
            prefix: "(DEV) ".into(),
            skip_duplicate_prefix: true,
            ..Default::default()
        };
        assert_eq!(
            compute_new_name("Bracket.sc", false, &rules, 0, None),
            "(DEV) Bracket.sc"
        );
        // Should not double-prefix!
        assert_eq!(
            compute_new_name("(DEV) Bracket.sc", false, &rules, 0, None),
            "(DEV) Bracket.sc"
        );

        let strip_rules = RenameRules {
            strip_leading_tag: true,
            prefix: "[DONE] ".into(),
            ..Default::default()
        };
        assert_eq!(
            compute_new_name("(DEV) 01_Bracket.sc", false, &strip_rules, 0, None),
            "[DONE] Bracket.sc"
        );
    }
}
