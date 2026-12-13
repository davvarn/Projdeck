use crate::config::{AccentColor, AppConfig, CaseStyle, SortBy, TabConfig, ThemeMode, ViewMode};
use crate::platform::{
    delete_path, duplicate_file, move_to_directory, open_in_file_manager, open_in_terminal,
    open_in_vscode, open_url, open_with_default_app,
};

const KOFI_URL: &str = "https://ko-fi.com/davvarn";
use crate::renamer::{
    PREFIX_PRESETS, PreviewStatus, RenamePreviewItem, RenameRules, RenameScope, RenameTarget,
    UndoBatch, apply_preview_batch, build_preview, execute_undo, rename_single, validate_name,
};
use crate::scanner::{
    DirItem, IndexedEntry, ProjectEntry, format_bytes, format_relative_time, list_directory_items,
    list_directory_recursive, scan_tab_projects,
};
use crate::theme::{
    Palette, apply_theme, card_action_button, pill_badge, primary_button, subtle_chip,
    tinted_button,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveTab {
    All,
    Tab(String),
}

#[derive(Debug, Clone)]
struct Toast {
    message: String,
    is_error: bool,
    created: Instant,
}

#[derive(Debug, Clone)]
struct TabEditorModal {
    editing_index: Option<usize>,
    draft: TabConfig,
    manual_folder_input: String,
}

#[derive(Debug, Clone)]
struct QuickRenameModal {
    target_path: PathBuf,
    new_name: String,
}

#[derive(Debug, Clone)]
struct NewFolderModal {
    parent_dir: PathBuf,
    folder_name: String,
    title: String,
}

#[derive(Debug, Clone)]
struct ConfirmDeleteModal {
    target_path: PathBuf,
    is_dir: bool,
}

#[derive(Debug, Clone)]
enum ProjectAction {
    ToggleFavorite(PathBuf),
    ToggleMultiSelect(PathBuf),
    Inspect(PathBuf),
    OpenExplorer(PathBuf),
    OpenTerminal(PathBuf),
    OpenVsCode(PathBuf),
    QuickRename(PathBuf),
    QuickAddDevPrefix(PathBuf),
    BatchRenameInside(PathBuf, String),
    CopyPath(PathBuf),
    MoveToFolder(PathBuf),
    ConfirmDelete(PathBuf, bool),
}

#[derive(Debug, Clone)]
enum InspectorAction {
    DrillInto(PathBuf),
    OpenDefault(PathBuf),
    RevealExplorer(PathBuf),
    OpenTerminal(PathBuf),
    OpenVsCode(PathBuf),
    QuickRename(PathBuf),
    QuickAddDevPrefix(PathBuf),
    BatchRenameInside(PathBuf, String),
    DuplicateFile(PathBuf),
    MoveToFolder(PathBuf),
    CopyPath(PathBuf),
    ConfirmDelete(PathBuf, bool),
}

#[derive(Debug, Clone)]
struct BatchRenameModal {
    title: String,
    /// When renaming inside a specific directory, stores that directory so we can toggle recursive mode.
    base_dir: Option<PathBuf>,
    recursive: bool,
    is_project_roots: bool,
    targets: Vec<RenameTarget>,
    rules: RenameRules,
}

pub struct ProjectOrganizerApp {
    config: AppConfig,
    active_tab: ActiveTab,
    projects: Vec<ProjectEntry>,
    search_query: String,
    focus_search_next_frame: bool,
    favorites_only: bool,
    selected_tag_filter: Option<String>,

    // Multi-select projects for quick batch actions
    multi_selected: HashSet<PathBuf>,

    // Right-side hierarchy & project inspector (can inspect any folder, including parent/root folders!)
    selected_project_path: Option<PathBuf>,
    selected_project_items: Vec<DirItem>,
    inspector_search: String,
    new_tag_input: String,

    // Modals
    tab_editor: Option<TabEditorModal>,
    quick_rename: Option<QuickRenameModal>,
    new_folder: Option<NewFolderModal>,
    confirm_delete: Option<ConfirmDeleteModal>,
    batch_rename: Option<BatchRenameModal>,

    // Multi-step undo stack & toast feedback
    undo_stack: Vec<UndoBatch>,
    toast: Option<Toast>,
}

impl ProjectOrganizerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        apply_theme(&cc.egui_ctx, config.theme);

        let initial_tab = config
            .tabs
            .first()
            .map(|t| ActiveTab::Tab(t.id.clone()))
            .unwrap_or(ActiveTab::All);

        let mut app = Self {
            config,
            active_tab: initial_tab,
            projects: Vec::new(),
            search_query: String::new(),
            focus_search_next_frame: false,
            favorites_only: false,
            selected_tag_filter: None,
            multi_selected: HashSet::new(),
            selected_project_path: None,
            selected_project_items: Vec::new(),
            inspector_search: String::new(),
            new_tag_input: String::new(),
            tab_editor: None,
            quick_rename: None,
            new_folder: None,
            confirm_delete: None,
            batch_rename: None,
            undo_stack: Vec::new(),
            toast: None,
        };
        app.rescan_projects();
        app
    }

    fn notify_ok(&mut self, msg: impl Into<String>) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error: false,
            created: Instant::now(),
        });
    }

    fn notify_err(&mut self, msg: impl Into<String>) {
        self.toast = Some(Toast {
            message: msg.into(),
            is_error: true,
            created: Instant::now(),
        });
    }

    fn push_undo(&mut self, batch: UndoBatch) {
        self.undo_stack.push(batch);
        if self.undo_stack.len() > 12 {
            self.undo_stack.remove(0);
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.notify_err(e);
        }
    }

    fn rescan_projects(&mut self) {
        let mut all = Vec::new();
        for tab in &self.config.tabs {
            let mut found = scan_tab_projects(tab, &self.config.ignored_folders);
            all.append(&mut found);
        }
        self.projects = all;
        self.multi_selected.retain(|p| p.exists());
        self.refresh_selected_project_items();
    }

    fn inspect_folder(&mut self, path: PathBuf) {
        self.selected_project_path = Some(path);
        self.inspector_search.clear();
        self.new_tag_input.clear();
        self.refresh_selected_project_items();
    }

    fn refresh_selected_project_items(&mut self) {
        if let Some(ref p) = self.selected_project_path {
            if p.exists() && p.is_dir() {
                self.selected_project_items = list_directory_items(p).unwrap_or_default();
            } else {
                self.selected_project_path = None;
                self.selected_project_items.clear();
            }
        }
    }

    fn active_tab_config(&self) -> Option<&TabConfig> {
        match &self.active_tab {
            ActiveTab::All => None,
            ActiveTab::Tab(id) => self.config.tabs.iter().find(|t| &t.id == id),
        }
    }

    fn active_accent(&self, palette: &Palette) -> Color32 {
        self.active_tab_config()
            .map(|t| t.accent.to_color32())
            .unwrap_or(palette.accent_default)
    }

    fn total_indexed_files(&self) -> usize {
        self.projects.iter().map(|p| p.indexed_entries.len()).sum()
    }

    fn filtered_projects(&self) -> Vec<&ProjectEntry> {
        let q = self.search_query.trim().to_lowercase();
        let mut list: Vec<&ProjectEntry> = self
            .projects
            .iter()
            .filter(|proj| match &self.active_tab {
                ActiveTab::All => true,
                ActiveTab::Tab(id) => &proj.tab_id == id,
            })
            .filter(|proj| {
                let meta = self.config.meta_for(&proj.path);
                if self.favorites_only && !meta.favorite {
                    return false;
                }
                if let Some(ref tag_filter) = self.selected_tag_filter {
                    if !meta.tags.iter().any(|t| t.eq_ignore_ascii_case(tag_filter)) {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                proj.name.to_lowercase().contains(&q)
                    || proj.path.to_string_lossy().to_lowercase().contains(&q)
                    || proj.parent_label.to_lowercase().contains(&q)
                    || proj.tab_name.to_lowercase().contains(&q)
                    || proj
                        .detected_kinds
                        .iter()
                        .any(|k| k.to_lowercase().contains(&q))
                    || proj
                        .indexed_entries
                        .iter()
                        .any(|e| e.rel_path_lower.contains(&q))
                    || meta.tags.iter().any(|t| t.to_lowercase().contains(&q))
                    || meta.note.to_lowercase().contains(&q)
            })
            .collect();

        list.sort_by(|a, b| {
            let fa = self.config.meta_for(&a.path).favorite;
            let fb = self.config.meta_for(&b.path).favorite;
            fb.cmp(&fa).then_with(|| match self.config.sort_by {
                SortBy::NameAsc => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortBy::NameDesc => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
                SortBy::ModifiedDesc => b.modified.cmp(&a.modified),
                SortBy::ModifiedAsc => a.modified.cmp(&b.modified),
            })
        });

        list
    }

    fn collect_visible_tags(&self) -> Vec<String> {
        let mut tags = BTreeSet::new();
        for proj in &self.projects {
            let matches_tab = match &self.active_tab {
                ActiveTab::All => true,
                ActiveTab::Tab(id) => &proj.tab_id == id,
            };
            if matches_tab {
                let meta = self.config.meta_for(&proj.path);
                for t in meta.tags {
                    tags.insert(t);
                }
            }
        }
        tags.into_iter().collect()
    }

    fn open_batch_rename_for_paths(
        &mut self,
        paths: Vec<PathBuf>,
        title: String,
        initial_prefix: String,
        default_case: CaseStyle,
    ) {
        if paths.is_empty() {
            self.notify_err("No items to rename.");
            return;
        }
        let targets: Vec<RenameTarget> = paths
            .into_iter()
            .map(|p| {
                let is_dir = p.is_dir();
                RenameTarget {
                    path: p,
                    is_dir,
                    selected: true,
                }
            })
            .collect();

        self.batch_rename = Some(BatchRenameModal {
            title,
            base_dir: None,
            recursive: false,
            is_project_roots: true,
            targets,
            rules: RenameRules {
                case_style: if initial_prefix.is_empty() {
                    default_case
                } else {
                    CaseStyle::Keep
                },
                prefix: initial_prefix,
                scope: RenameScope::FoldersOnly,
                ..Default::default()
            },
        });
    }

    fn open_batch_rename_for_current_tab(&mut self, initial_prefix: String) {
        let default_case = self
            .active_tab_config()
            .map(|t| t.default_case)
            .unwrap_or(CaseStyle::Keep);
        let tab_label = self
            .active_tab_config()
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "All Projects".into());

        let paths: Vec<PathBuf> = self
            .filtered_projects()
            .into_iter()
            .map(|p| p.path.clone())
            .collect();

        self.open_batch_rename_for_paths(
            paths,
            format!("Batch Rename Projects — {tab_label}"),
            initial_prefix,
            default_case,
        );
    }

    fn open_batch_rename_for_dir(&mut self, dir: &Path, recursive: bool, initial_prefix: String) {
        let targets: Vec<RenameTarget> = if recursive {
            list_directory_recursive(dir, &self.config.ignored_folders, 5)
                .into_iter()
                .map(|(path, is_dir)| RenameTarget {
                    path,
                    is_dir,
                    selected: true,
                })
                .collect()
        } else {
            match list_directory_items(dir) {
                Ok(items) => items
                    .into_iter()
                    .map(|it| RenameTarget {
                        path: it.path,
                        is_dir: it.is_dir,
                        selected: true,
                    })
                    .collect(),
                Err(e) => {
                    self.notify_err(e);
                    return;
                }
            }
        };

        if targets.is_empty() {
            self.notify_err("This folder is empty.");
            return;
        }

        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| dir.display().to_string());

        self.batch_rename = Some(BatchRenameModal {
            title: format!("Batch Rename Inside '{name}'"),
            base_dir: Some(dir.to_path_buf()),
            recursive,
            is_project_roots: false,
            targets,
            rules: RenameRules {
                case_style: CaseStyle::Keep,
                prefix: initial_prefix,
                scope: RenameScope::Both,
                ..Default::default()
            },
        });
    }

    fn add_folder_to_active_tab(&mut self) {
        let ActiveTab::Tab(ref tab_id) = self.active_tab else {
            self.notify_err("Select a specific tab (or create one) to attach a folder.");
            return;
        };
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Select a Project Root Folder")
            .pick_folder()
        {
            if let Some(tab) = self.config.tabs.iter_mut().find(|t| &t.id == tab_id) {
                if !tab.root_folders.contains(&folder) {
                    tab.root_folders.push(folder.clone());
                    self.save_config();
                    self.rescan_projects();
                    self.notify_ok(format!("Added folder: {}", folder.display()));
                } else {
                    self.notify_ok("That folder is already attached to this tab.");
                }
            }
        }
    }

    fn quick_add_dev_prefix(&mut self, path: &Path) {
        let Some(orig_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            return;
        };
        if orig_name.to_lowercase().starts_with("(dev) ") {
            self.notify_ok(format!("'{orig_name}' already has the (DEV) prefix."));
            return;
        }
        let new_name = format!("(DEV) {orig_name}");
        match rename_single(path, &new_name) {
            Ok(new_path) => {
                self.config.migrate_meta_path(path, &new_path);
                if self.selected_project_path.as_deref() == Some(path) {
                    self.selected_project_path = Some(new_path.clone());
                }
                self.push_undo(UndoBatch {
                    description: format!("add (DEV) prefix to '{orig_name}'"),
                    reverse_ops: vec![crate::renamer::RenameOp {
                        from: new_path,
                        to: path.to_path_buf(),
                    }],
                });
                self.save_config();
                self.rescan_projects();
                self.notify_ok(format!("Renamed to '{new_name}'"));
            }
            Err(e) => self.notify_err(e),
        }
    }

    fn move_item_via_picker(&mut self, src: &Path) {
        if let Some(dest_dir) = rfd::FileDialog::new()
            .set_title("Choose Destination Folder")
            .pick_folder()
        {
            match move_to_directory(src, &dest_dir) {
                Ok(new_path) => {
                    self.config.migrate_meta_path(src, &new_path);
                    if self.selected_project_path.as_deref() == Some(src) {
                        self.selected_project_path = Some(new_path.clone());
                    }
                    self.push_undo(UndoBatch {
                        description: format!(
                            "move '{}'",
                            src.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        ),
                        reverse_ops: vec![crate::renamer::RenameOp {
                            from: new_path.clone(),
                            to: src.to_path_buf(),
                        }],
                    });
                    self.save_config();
                    self.rescan_projects();
                    self.notify_ok(format!("Moved to {}", new_path.display()));
                }
                Err(e) => self.notify_err(e),
            }
        }
    }

    fn execute_project_action(&mut self, action: ProjectAction, ctx: &egui::Context) {
        match action {
            ProjectAction::ToggleFavorite(path) => {
                let meta = self.config.meta_for_mut(&path);
                meta.favorite = !meta.favorite;
                self.save_config();
            }
            ProjectAction::ToggleMultiSelect(path) => {
                if !self.multi_selected.remove(&path) {
                    self.multi_selected.insert(path);
                }
            }
            ProjectAction::Inspect(path) => {
                if self.selected_project_path.as_deref() == Some(path.as_path()) {
                    self.selected_project_path = None;
                    self.selected_project_items.clear();
                } else {
                    self.inspect_folder(path);
                }
            }
            ProjectAction::OpenExplorer(path) => {
                if let Err(e) = open_in_file_manager(&path) {
                    self.notify_err(e);
                }
            }
            ProjectAction::OpenTerminal(path) => {
                if let Err(e) = open_in_terminal(&path) {
                    self.notify_err(e);
                }
            }
            ProjectAction::OpenVsCode(path) => {
                if let Err(e) = open_in_vscode(&path) {
                    self.notify_err(e);
                }
            }
            ProjectAction::QuickRename(path) => {
                let current_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.quick_rename = Some(QuickRenameModal {
                    target_path: path,
                    new_name: current_name,
                });
            }
            ProjectAction::QuickAddDevPrefix(path) => {
                self.quick_add_dev_prefix(&path);
            }
            ProjectAction::BatchRenameInside(path, prefix) => {
                self.open_batch_rename_for_dir(&path, false, prefix);
            }
            ProjectAction::CopyPath(path) => {
                ctx.copy_text(path.display().to_string());
                self.notify_ok("Copied path to clipboard.");
            }
            ProjectAction::MoveToFolder(path) => {
                self.move_item_via_picker(&path);
            }
            ProjectAction::ConfirmDelete(path, is_dir) => {
                self.confirm_delete = Some(ConfirmDeleteModal {
                    target_path: path,
                    is_dir,
                });
            }
        }
    }

    fn execute_inspector_action(&mut self, action: InspectorAction, ctx: &egui::Context) {
        match action {
            InspectorAction::DrillInto(path) => {
                self.inspect_folder(path);
            }
            InspectorAction::OpenDefault(path) => {
                if let Err(e) = open_with_default_app(&path) {
                    self.notify_err(e);
                }
            }
            InspectorAction::RevealExplorer(path) => {
                if let Err(e) = open_in_file_manager(&path) {
                    self.notify_err(e);
                }
            }
            InspectorAction::OpenTerminal(path) => {
                if let Err(e) = open_in_terminal(&path) {
                    self.notify_err(e);
                }
            }
            InspectorAction::OpenVsCode(path) => {
                if let Err(e) = open_in_vscode(&path) {
                    self.notify_err(e);
                }
            }
            InspectorAction::QuickRename(path) => {
                let current_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.quick_rename = Some(QuickRenameModal {
                    target_path: path,
                    new_name: current_name,
                });
            }
            InspectorAction::QuickAddDevPrefix(path) => {
                self.quick_add_dev_prefix(&path);
            }
            InspectorAction::BatchRenameInside(path, prefix) => {
                self.open_batch_rename_for_dir(&path, false, prefix);
            }
            InspectorAction::DuplicateFile(path) => match duplicate_file(&path) {
                Ok(dest) => {
                    self.rescan_projects();
                    self.notify_ok(format!(
                        "Duplicated as '{}'",
                        dest.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                }
                Err(e) => self.notify_err(e),
            },
            InspectorAction::MoveToFolder(path) => {
                self.move_item_via_picker(&path);
            }
            InspectorAction::CopyPath(path) => {
                ctx.copy_text(path.display().to_string());
                self.notify_ok("Copied path to clipboard.");
            }
            InspectorAction::ConfirmDelete(path, is_dir) => {
                self.confirm_delete = Some(ConfirmDeleteModal {
                    target_path: path,
                    is_dir,
                });
            }
        }
    }

    fn perform_undo(&mut self) {
        let Some(undo) = self.undo_stack.pop() else {
            return;
        };
        match execute_undo(&undo) {
            Ok(ops) => {
                for op in &ops {
                    self.config.migrate_meta_path(&op.from, &op.to);
                    if self.selected_project_path.as_deref() == Some(op.from.as_path()) {
                        self.selected_project_path = Some(op.to.clone());
                    }
                }
                self.save_config();
                self.rescan_projects();
                self.notify_ok(format!("Undid {} ({} item(s))", undo.description, ops.len()));
            }
            Err(e) => {
                self.notify_err(e);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        ctx.input(|i| {
            if i.modifiers.ctrl && (i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::K)) {
                self.focus_search_next_frame = true;
            }
            if i.key_pressed(egui::Key::F5) {
                self.rescan_projects();
                self.notify_ok("Rescanned all folders.");
            }
            if !typing && i.modifiers.ctrl && i.key_pressed(egui::Key::Z) && !self.undo_stack.is_empty() {
                self.perform_undo();
            }
            if i.key_pressed(egui::Key::Escape) {
                if self.batch_rename.is_some() {
                    self.batch_rename = None;
                } else if self.quick_rename.is_some() {
                    self.quick_rename = None;
                } else if self.new_folder.is_some() {
                    self.new_folder = None;
                } else if self.confirm_delete.is_some() {
                    self.confirm_delete = None;
                } else if self.tab_editor.is_some() {
                    self.tab_editor = None;
                } else if !self.multi_selected.is_empty() {
                    self.multi_selected.clear();
                }
            }
        });
    }
}

impl eframe::App for ProjectOrganizerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        if let Some(ref t) = self.toast {
            if t.created.elapsed() > Duration::from_secs(5) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        let palette = Palette::for_mode(self.config.theme);
        let accent = self.active_accent(&palette);

        // 1. TOP HEADER BAR
        egui::Panel::top("top_header")
            .frame(
                egui::Frame::new()
                    .fill(palette.bg_surface)
                    .inner_margin(Margin::symmetric(18, 12))
                    .stroke(Stroke::new(1.0, palette.border)),
            )
            .show(ui, |ui| {
                self.render_header(ui, &palette, accent, &ctx);
                ui.add_space(10.0);
                self.render_tab_bar(ui, &palette);
            });

        // 2. BOTTOM STATUS / TOAST BAR
        if let Some(toast) = self.toast.clone() {
            egui::Panel::bottom("toast_bar")
                .frame(
                    egui::Frame::new()
                        .fill(if toast.is_error {
                            palette.danger.gamma_multiply(0.18)
                        } else {
                            palette.success.gamma_multiply(0.18)
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if toast.is_error {
                                palette.danger
                            } else {
                                palette.success
                            },
                        ))
                        .inner_margin(Margin::symmetric(18, 8)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let color = if toast.is_error {
                            palette.danger
                        } else {
                            palette.success
                        };
                        ui.label(RichText::new(&toast.message).strong().color(color));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                self.toast = None;
                            }
                        });
                    });
                });
        }

        // 3. RIGHT HIERARCHY & PROJECT INSPECTOR SIDEBAR
        if self.selected_project_path.is_some() {
            egui::Panel::right("project_inspector")
                .resizable(true)
                .default_size(380.0)
                .min_size(310.0)
                .max_size(560.0)
                .frame(
                    egui::Frame::new()
                        .fill(palette.bg_surface)
                        .inner_margin(Margin::same(16))
                        .stroke(Stroke::new(1.0, palette.border)),
                )
                .show(ui, |ui| {
                    self.render_inspector(ui, &palette, accent, &ctx);
                });
        }

        // 4. MAIN WORKSPACE AREA
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.bg_canvas)
                    .inner_margin(Margin::same(18)),
            )
            .show(ui, |ui| {
                self.render_workspace(ui, &palette, accent, &ctx);
            });

        // 5. MODALS
        self.render_tab_editor_modal(&ctx, &palette);
        self.render_quick_rename_modal(&ctx, &palette, accent);
        self.render_new_folder_modal(&ctx, &palette, accent);
        self.render_confirm_delete_modal(&ctx, &palette);
        self.render_batch_rename_modal(&ctx, &palette, accent);
    }
}

impl ProjectOrganizerApp {
    fn render_header(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        accent: Color32,
        ctx: &egui::Context,
    ) {
        ui.horizontal(|ui| {
            // Brand badge
            egui::Frame::new()
                .fill(accent)
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(9, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new("PD").strong().size(13.5).color(Color32::WHITE));
                });

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new("ProjDeck")
                        .size(16.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new(format!(
                        "{} projects • {} files indexed",
                        self.projects.len(),
                        self.total_indexed_files()
                    ))
                    .size(11.0)
                    .color(p.text_muted),
                );
            });

            ui.add_space(16.0);

            // Global deep search bar (Ctrl+F / Ctrl+K)
            let search_width = (ui.available_width() - 500.0).clamp(200.0, 520.0);
            egui::Frame::new()
                .fill(p.bg_input)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Search").size(11.5).strong().color(accent));
                        let edit = egui::TextEdit::singleline(&mut self.search_query)
                            .frame(egui::Frame::NONE)
                            .desired_width(search_width)
                            .hint_text("Projects, nested files, folders, tags, notes... (Ctrl+K)");
                        let resp = ui.add(edit);
                        if self.focus_search_next_frame {
                            resp.request_focus();
                            self.focus_search_next_frame = false;
                        }
                        if !self.search_query.is_empty() && ui.small_button("×").clicked() {
                            self.search_query.clear();
                        }
                    });
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Tasteful Ko-fi support pill
                let kofi_color = Color32::from_rgb(255, 94, 91);
                if tinted_button(ui, "♥ Ko-fi", kofi_color)
                    .on_hover_text("Support ProjDeck development on Ko-fi (ko-fi.com/davvarn)")
                    .clicked()
                {
                    if let Err(e) = open_url(KOFI_URL) {
                        self.notify_err(e);
                    }
                }

                let theme_label = match self.config.theme {
                    ThemeMode::Dark => "Light",
                    ThemeMode::Light => "Dark",
                };
                if ui
                    .button(RichText::new(theme_label).size(12.0))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Toggle Dark / Light theme")
                    .clicked()
                {
                    self.config.theme = match self.config.theme {
                        ThemeMode::Dark => ThemeMode::Light,
                        ThemeMode::Light => ThemeMode::Dark,
                    };
                    apply_theme(ctx, self.config.theme);
                    self.save_config();
                }

                if tinted_button(ui, "Refresh", accent)
                    .on_hover_text("Rescan all folders & files (F5)")
                    .clicked()
                {
                    self.rescan_projects();
                    self.notify_ok("Rescanned all folders & files.");
                }

                if !self.undo_stack.is_empty() {
                    let count = self.undo_stack.len();
                    let label = if count == 1 {
                        "Undo".to_string()
                    } else {
                        format!("Undo ({count})")
                    };
                    if tinted_button(ui, &label, p.warning)
                        .on_hover_text("Revert last rename batch (Ctrl+Z)")
                        .clicked()
                    {
                        self.perform_undo();
                    }
                }

                if primary_button(ui, "Batch Rename", accent)
                    .on_hover_text("Batch rename folders & add prefixes like (DEV)")
                    .clicked()
                {
                    self.open_batch_rename_for_current_tab(String::new());
                }
            });
        });
    }

    fn render_tab_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);

            let is_all = self.active_tab == ActiveTab::All;
            let all_btn = egui::Button::new(
                RichText::new(format!("All ({})", self.projects.len()))
                    .size(12.5)
                    .strong()
                    .color(if is_all {
                        Color32::WHITE
                    } else {
                        p.text_secondary
                    }),
            )
            .fill(if is_all { p.accent_default } else { p.bg_card })
            .stroke(Stroke::new(
                1.0,
                if is_all { p.accent_default } else { p.border },
            ))
            .corner_radius(CornerRadius::same(8));

            if ui
                .add(all_btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.active_tab = ActiveTab::All;
                self.selected_tag_filter = None;
                self.multi_selected.clear();
            }

            let tabs_snapshot = self.config.tabs.clone();
            for (idx, tab) in tabs_snapshot.iter().enumerate() {
                let is_active = self.active_tab == ActiveTab::Tab(tab.id.clone());
                let tab_accent = tab.accent.to_color32();
                let count = self
                    .projects
                    .iter()
                    .filter(|pr| pr.tab_id == tab.id)
                    .count();

                let label = if tab.badge.trim().is_empty() {
                    format!("{} ({})", tab.name, count)
                } else {
                    format!("[{}] {} ({})", tab.badge.trim(), tab.name, count)
                };

                let fill = if is_active {
                    tab_accent.gamma_multiply(0.22)
                } else {
                    p.bg_card
                };
                let stroke = Stroke::new(
                    if is_active { 1.5 } else { 1.0 },
                    if is_active { tab_accent } else { p.border },
                );
                let text_color = if is_active {
                    p.text_primary
                } else {
                    p.text_secondary
                };

                let resp = ui
                    .add(
                        egui::Button::new(
                            RichText::new(label).size(12.5).strong().color(text_color),
                        )
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);

                if resp.clicked() {
                    self.active_tab = ActiveTab::Tab(tab.id.clone());
                    self.selected_tag_filter = None;
                    self.multi_selected.clear();
                }
                if resp.double_clicked() {
                    self.tab_editor = Some(TabEditorModal {
                        editing_index: Some(idx),
                        draft: tab.clone(),
                        manual_folder_input: String::new(),
                    });
                }
                resp.on_hover_text(format!("{}\n(Double-click to customize)", tab.description));
            }

            let add_btn = egui::Button::new(
                RichText::new("+ New Tab")
                    .size(12.0)
                    .strong()
                    .color(p.text_secondary),
            )
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, p.border_strong))
            .corner_radius(CornerRadius::same(8));
            if ui
                .add(add_btn)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                let next_idx = self.config.tabs.len();
                let (_, preset_color) =
                    AccentColor::PRESETS[next_idx % AccentColor::PRESETS.len()];
                self.tab_editor = Some(TabEditorModal {
                    editing_index: None,
                    draft: TabConfig {
                        id: format!("tab-{}", next_idx + 1),
                        name: "New Workspace".into(),
                        badge: "NEW".into(),
                        description: "Custom category for your projects".into(),
                        accent: preset_color,
                        root_folders: Vec::new(),
                        scan_depth: 1,
                        default_case: CaseStyle::KebabCase,
                    },
                    manual_folder_input: String::new(),
                });
            }
        });
    }

    fn render_workspace(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        accent: Color32,
        ctx: &egui::Context,
    ) {
        let active_tab_info = self.active_tab_config().cloned();
        let active_tab_index = match &self.active_tab {
            ActiveTab::All => None,
            ActiveTab::Tab(id) => self.config.tabs.iter().position(|t| &t.id == id),
        };

        // Context bar: active tab title, root folders (with Browse/Rename Hierarchy!), New Project, Customize
        egui::Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref tab) = active_tab_info {
                        if !tab.badge.trim().is_empty() {
                            pill_badge(ui, tab.badge.trim(), accent);
                        }
                        ui.label(
                            RichText::new(&tab.name)
                                .size(15.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new(&tab.description)
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new("All Projects")
                                .size(15.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new("Unified search across every workspace tab")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let (Some(idx), Some(tab)) = (active_tab_index, active_tab_info.clone()) {
                            if ui.button("Customize Tab").clicked() {
                                self.tab_editor = Some(TabEditorModal {
                                    editing_index: Some(idx),
                                    draft: tab.clone(),
                                    manual_folder_input: String::new(),
                                });
                            }
                            if let Some(first_root) = tab.root_folders.first().cloned() {
                                if tinted_button(ui, "+ New Project", accent)
                                    .on_hover_text("Create a new project folder inside this tab")
                                    .clicked()
                                {
                                    self.new_folder = Some(NewFolderModal {
                                        parent_dir: first_root,
                                        folder_name: String::new(),
                                        title: format!("New Project in '{}'", tab.name),
                                    });
                                }
                            }
                            if primary_button(ui, "+ Add Folder", accent).clicked() {
                                self.add_folder_to_active_tab();
                            }
                        }
                    });
                });

                // Attached root folders row with Hierarchy Inspector + Batch Rename Root buttons!
                if let (Some(idx), Some(ref tab)) = (active_tab_index, active_tab_info) {
                    if !tab.root_folders.is_empty() {
                        ui.add_space(8.0);
                        let mut folder_to_remove: Option<usize> = None;
                        let mut folder_to_inspect: Option<PathBuf> = None;
                        let mut folder_to_batch_rename: Option<PathBuf> = None;

                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Roots:")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text_muted),
                            );
                            for (f_idx, folder) in tab.root_folders.iter().enumerate() {
                                egui::Frame::new()
                                    .fill(p.bg_input)
                                    .stroke(Stroke::new(1.0, p.border))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::symmetric(8, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let exists = folder.exists();
                                            let label = folder.display().to_string();
                                            let txt = RichText::new(label).size(11.5).color(
                                                if exists {
                                                    p.text_primary
                                                } else {
                                                    p.danger
                                                },
                                            );
                                            if ui
                                                .add(
                                                    egui::Label::new(txt)
                                                        .sense(egui::Sense::click()),
                                                )
                                                .on_hover_text(
                                                    "Click to inspect & rename top-level/parent folders in this root",
                                                )
                                                .clicked()
                                                && exists
                                            {
                                                folder_to_inspect = Some(folder.clone());
                                            }
                                            if exists {
                                                if ui
                                                    .small_button("Browse")
                                                    .on_hover_text(
                                                        "Inspect hierarchy & rename higher-level folders",
                                                    )
                                                    .clicked()
                                                {
                                                    folder_to_inspect = Some(folder.clone());
                                                }
                                                if ui
                                                    .small_button("Batch")
                                                    .on_hover_text(
                                                        "Batch rename folders/files directly inside this root",
                                                    )
                                                    .clicked()
                                                {
                                                    folder_to_batch_rename = Some(folder.clone());
                                                }
                                            }
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Remove folder from tab")
                                                .clicked()
                                            {
                                                folder_to_remove = Some(f_idx);
                                            }
                                        });
                                    });
                            }
                            subtle_chip(ui, &format!("Depth: {}", tab.scan_depth), p);
                            subtle_chip(ui, &format!("Default: {}", tab.default_case.label()), p);
                        });

                        if let Some(insp) = folder_to_inspect {
                            self.inspect_folder(insp);
                        }
                        if let Some(br) = folder_to_batch_rename {
                            self.open_batch_rename_for_dir(&br, false, String::new());
                        }
                        if let Some(rm) = folder_to_remove {
                            self.config.tabs[idx].root_folders.remove(rm);
                            self.save_config();
                            self.rescan_projects();
                        }
                    }
                }
            });

        ui.add_space(10.0);

        // Multi-Select Action Bar (appears when 1+ projects are checked!)
        let filtered: Vec<ProjectEntry> = self.filtered_projects().into_iter().cloned().collect();
        if !self.multi_selected.is_empty() {
            let sel_count = self.multi_selected.len();
            egui::Frame::new()
                .fill(accent.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, accent.gamma_multiply(0.55)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{sel_count} selected"))
                                .size(13.0)
                                .strong()
                                .color(accent),
                        );
                        ui.separator();

                        if primary_button(ui, "Batch Rename Selected", accent).clicked() {
                            let paths: Vec<PathBuf> =
                                self.multi_selected.iter().cloned().collect();
                            let default_case = self
                                .active_tab_config()
                                .map(|t| t.default_case)
                                .unwrap_or(CaseStyle::Keep);
                            self.open_batch_rename_for_paths(
                                paths,
                                format!("Batch Rename {sel_count} Selected Projects"),
                                String::new(),
                                default_case,
                            );
                        }
                        if tinted_button(ui, "+ Add (DEV) Prefix", accent)
                            .on_hover_text("Open Batch Renamer pre-filled with '(DEV) ' prefix")
                            .clicked()
                        {
                            let paths: Vec<PathBuf> =
                                self.multi_selected.iter().cloned().collect();
                            self.open_batch_rename_for_paths(
                                paths,
                                format!("Add (DEV) Prefix to {sel_count} Projects"),
                                "(DEV) ".into(),
                                CaseStyle::Keep,
                            );
                        }
                        if ui.button("Select All Visible").clicked() {
                            for pr in &filtered {
                                self.multi_selected.insert(pr.path.clone());
                            }
                        }
                        if ui.button("Clear Selection").clicked() {
                            self.multi_selected.clear();
                        }
                    });
                });
            ui.add_space(8.0);
        }

        // Filter & Sort Toolbar
        let visible_tags = self.collect_visible_tags();
        ui.horizontal_wrapped(|ui| {
            let fav_btn = egui::Button::new(
                RichText::new(if self.favorites_only {
                    "★ Favorites Only"
                } else {
                    "☆ Favorites"
                })
                .size(12.0)
                .color(if self.favorites_only {
                    p.warning
                } else {
                    p.text_secondary
                }),
            )
            .fill(if self.favorites_only {
                p.warning.gamma_multiply(0.16)
            } else {
                p.bg_card
            })
            .stroke(Stroke::new(
                1.0,
                if self.favorites_only {
                    p.warning
                } else {
                    p.border
                },
            ))
            .corner_radius(CornerRadius::same(7));
            if ui.add(fav_btn).clicked() {
                self.favorites_only = !self.favorites_only;
            }

            if !filtered.is_empty() {
                let all_sel = filtered
                    .iter()
                    .all(|pr| self.multi_selected.contains(&pr.path));
                if ui
                    .button(RichText::new(if all_sel { "Deselect All" } else { "Select All" }).size(12.0))
                    .on_hover_text("Select projects for bulk rename or prefixing")
                    .clicked()
                {
                    if all_sel {
                        self.multi_selected.clear();
                    } else {
                        for pr in &filtered {
                            self.multi_selected.insert(pr.path.clone());
                        }
                    }
                }
            }

            if !visible_tags.is_empty() {
                ui.separator();
                for tag in &visible_tags {
                    let active = self.selected_tag_filter.as_deref() == Some(tag.as_str());
                    let btn = egui::Button::new(
                        RichText::new(format!("#{tag}"))
                            .size(11.5)
                            .color(if active { accent } else { p.text_secondary }),
                    )
                    .fill(if active {
                        accent.gamma_multiply(0.18)
                    } else {
                        p.bg_card
                    })
                    .stroke(Stroke::new(1.0, if active { accent } else { p.border }))
                    .corner_radius(CornerRadius::same(7));
                    if ui.add(btn).clicked() {
                        if active {
                            self.selected_tag_filter = None;
                        } else {
                            self.selected_tag_filter = Some(tag.clone());
                        }
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let list_active = self.config.view_mode == ViewMode::List;
                if ui
                    .selectable_label(list_active, "List")
                    .on_hover_text("Compact list view")
                    .clicked()
                {
                    self.config.view_mode = ViewMode::List;
                    self.save_config();
                }
                let grid_active = self.config.view_mode == ViewMode::Grid;
                if ui
                    .selectable_label(grid_active, "Grid")
                    .on_hover_text("Card grid view")
                    .clicked()
                {
                    self.config.view_mode = ViewMode::Grid;
                    self.save_config();
                }

                ui.separator();

                let prev_sort = self.config.sort_by;
                egui::ComboBox::from_id_salt("sort_combo")
                    .selected_text(match self.config.sort_by {
                        SortBy::ModifiedDesc => "Sort: Recently Modified",
                        SortBy::ModifiedAsc => "Sort: Oldest Modified",
                        SortBy::NameAsc => "Sort: Name (A–Z)",
                        SortBy::NameDesc => "Sort: Name (Z–A)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.config.sort_by,
                            SortBy::ModifiedDesc,
                            "Recently Modified",
                        );
                        ui.selectable_value(
                            &mut self.config.sort_by,
                            SortBy::ModifiedAsc,
                            "Oldest Modified",
                        );
                        ui.selectable_value(&mut self.config.sort_by, SortBy::NameAsc, "Name (A–Z)");
                        ui.selectable_value(
                            &mut self.config.sort_by,
                            SortBy::NameDesc,
                            "Name (Z–A)",
                        );
                    });
                if self.config.sort_by != prev_sort {
                    self.save_config();
                }
            });
        });

        ui.add_space(10.0);

        if filtered.is_empty() {
            self.render_empty_state(ui, p, accent);
            return;
        }

        // Deferred UI action
        let mut pending_action: Option<ProjectAction> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match self.config.view_mode {
                ViewMode::Grid => {
                    let avail = ui.available_width();
                    let card_min_w = 310.0;
                    let cols = ((avail / (card_min_w + 14.0)).floor() as usize).max(1);
                    let card_w =
                        ((avail - (cols.saturating_sub(1) as f32 * 14.0)) / cols as f32).max(260.0);

                    for chunk in filtered.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            for proj in chunk {
                                let meta = self.config.meta_for(&proj.path);
                                let is_selected = self.selected_project_path.as_deref()
                                    == Some(proj.path.as_path());
                                let is_checked = self.multi_selected.contains(&proj.path);
                                self.render_project_card(
                                    ui,
                                    proj,
                                    &meta,
                                    is_selected,
                                    is_checked,
                                    card_w,
                                    p,
                                    &mut pending_action,
                                );
                            }
                        });
                        ui.add_space(12.0);
                    }
                }
                ViewMode::List => {
                    for proj in &filtered {
                        let meta = self.config.meta_for(&proj.path);
                        let is_selected =
                            self.selected_project_path.as_deref() == Some(proj.path.as_path());
                        let is_checked = self.multi_selected.contains(&proj.path);
                        self.render_project_row(
                            ui,
                            proj,
                            &meta,
                            is_selected,
                            is_checked,
                            p,
                            &mut pending_action,
                        );
                        ui.add_space(6.0);
                    }
                }
            });

        if let Some(action) = pending_action {
            self.execute_project_action(action, ctx);
        }
    }

    fn show_project_context_menu(
        ui: &mut egui::Ui,
        proj: &ProjectEntry,
        is_fav: bool,
        pending_action: &mut Option<ProjectAction>,
    ) {
        if ui.button("Inspect / Browse Contents").clicked() {
            *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
            ui.close();
        }
        if ui.button("Open in File Explorer").clicked() {
            *pending_action = Some(ProjectAction::OpenExplorer(proj.path.clone()));
            ui.close();
        }
        if ui.button("Open in Terminal").clicked() {
            *pending_action = Some(ProjectAction::OpenTerminal(proj.path.clone()));
            ui.close();
        }
        if ui.button("Open in VS Code").clicked() {
            *pending_action = Some(ProjectAction::OpenVsCode(proj.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Rename Project...").clicked() {
            *pending_action = Some(ProjectAction::QuickRename(proj.path.clone()));
            ui.close();
        }
        if ui.button("Add (DEV) Prefix to Project").clicked() {
            *pending_action = Some(ProjectAction::QuickAddDevPrefix(proj.path.clone()));
            ui.close();
        }
        if ui.button("Batch Rename Files Inside...").clicked() {
            *pending_action = Some(ProjectAction::BatchRenameInside(
                proj.path.clone(),
                String::new(),
            ));
            ui.close();
        }
        if ui.button("Add (DEV) Prefix to Files Inside...").clicked() {
            *pending_action = Some(ProjectAction::BatchRenameInside(
                proj.path.clone(),
                "(DEV) ".into(),
            ));
            ui.close();
        }
        ui.separator();
        if ui
            .button(if is_fav {
                "☆ Remove from Favorites"
            } else {
                "★ Pin to Favorites"
            })
            .clicked()
        {
            *pending_action = Some(ProjectAction::ToggleFavorite(proj.path.clone()));
            ui.close();
        }
        if ui.button("Copy Full Path").clicked() {
            *pending_action = Some(ProjectAction::CopyPath(proj.path.clone()));
            ui.close();
        }
        if ui.button("Move Project to Folder...").clicked() {
            *pending_action = Some(ProjectAction::MoveToFolder(proj.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui
            .button(RichText::new("Delete Project...").color(Color32::from_rgb(244, 63, 94)))
            .clicked()
        {
            *pending_action = Some(ProjectAction::ConfirmDelete(proj.path.clone(), true));
            ui.close();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_project_card(
        &self,
        ui: &mut egui::Ui,
        proj: &ProjectEntry,
        meta: &crate::config::ProjectMeta,
        is_selected: bool,
        is_checked: bool,
        width: f32,
        p: &Palette,
        pending_action: &mut Option<ProjectAction>,
    ) {
        let card_accent = proj.tab_accent.to_color32();
        let q = self.search_query.trim().to_lowercase();
        let inner_matches: Vec<&IndexedEntry> = if q.is_empty() {
            Vec::new()
        } else {
            proj.indexed_entries
                .iter()
                .filter(|e| e.rel_path_lower.contains(&q))
                .collect()
        };
        let card_h = if inner_matches.is_empty() {
            158.0
        } else {
            218.0
        };

        let inner_w = (width - 28.0).max(200.0);
        let card_id = ui.make_persistent_id(("proj_card", &proj.path));
        let prev_hovered = ui.ctx().data(|d| d.get_temp::<bool>(card_id).unwrap_or(false));

        let border = if is_selected || is_checked {
            Stroke::new(1.75, card_accent)
        } else if prev_hovered {
            Stroke::new(1.4, card_accent.gamma_multiply(0.75))
        } else {
            Stroke::new(1.0, p.border)
        };
        let bg = if is_checked {
            card_accent.gamma_multiply(0.10)
        } else if prev_hovered {
            p.bg_card_hover
        } else {
            p.bg_card
        };

        let frame_resp = egui::Frame::new()
            .fill(bg)
            .stroke(border)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(inner_w, card_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(inner_w);
                        ui.set_min_height(card_h);

                        // Top row: select checkbox + colored dot + title + favorite star
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut checked = is_checked;
                            if ui
                                .checkbox(&mut checked, "")
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .changed()
                            {
                                *pending_action = Some(ProjectAction::ToggleMultiSelect(
                                    proj.path.clone(),
                                ));
                            }

                            let (dot_rect, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 4.0, card_accent);

                            let title_resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(&proj.name)
                                            .size(14.5)
                                            .strong()
                                            .color(p.text_primary),
                                    )
                                    .truncate()
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if title_resp.clicked() {
                                *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
                            }
                            if title_resp.double_clicked() {
                                *pending_action =
                                    Some(ProjectAction::OpenExplorer(proj.path.clone()));
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let star_text = if meta.favorite { "★" } else { "☆" };
                                    let star_color = if meta.favorite {
                                        p.warning
                                    } else {
                                        p.text_muted
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(star_text)
                                                    .size(15.0)
                                                    .color(star_color),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text("Pin / Favorite project")
                                        .clicked()
                                    {
                                        *pending_action = Some(ProjectAction::ToggleFavorite(
                                            proj.path.clone(),
                                        ));
                                    }
                                },
                            );
                        });

                        // Sub-header: location + modified time
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new(&proj.parent_label)
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            ui.label(RichText::new("•").size(11.0).color(p.text_muted));
                            ui.label(
                                RichText::new(format_relative_time(proj.modified))
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            if self.active_tab == ActiveTab::All {
                                ui.label(RichText::new("•").size(11.0).color(p.text_muted));
                                ui.label(
                                    RichText::new(&proj.tab_name)
                                        .size(11.0)
                                        .strong()
                                        .color(card_accent),
                                );
                            }
                        });

                        ui.add_space(8.0);

                        // Badges row
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                            for kind in &proj.detected_kinds {
                                pill_badge(ui, kind, card_accent);
                            }
                            if proj.has_git {
                                subtle_chip(ui, "Git", p);
                            }
                            subtle_chip(
                                ui,
                                &format!("{} files • {} dirs", proj.file_count, proj.subfolder_count),
                                p,
                            );
                            for tag in meta.tags.iter().take(3) {
                                subtle_chip(ui, &format!("#{tag}"), p);
                            }
                        });

                        if !meta.note.trim().is_empty() {
                            ui.add_space(5.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(meta.note.trim())
                                        .size(11.5)
                                        .italics()
                                        .color(p.text_secondary),
                                )
                                .truncate(),
                            );
                        }

                        if !inner_matches.is_empty() {
                            ui.add_space(6.0);
                            egui::Frame::new()
                                .fill(p.bg_input)
                                .stroke(Stroke::new(1.0, card_accent.gamma_multiply(0.35)))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w - 18.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Matched inside ({}):",
                                                inner_matches.len()
                                            ))
                                            .size(10.5)
                                            .strong()
                                            .color(card_accent),
                                        );
                                        if inner_matches.len() > 2 {
                                            ui.label(
                                                RichText::new(format!(
                                                    "+{} more",
                                                    inner_matches.len() - 2
                                                ))
                                                .size(10.5)
                                                .color(p.text_muted),
                                            );
                                        }
                                    });
                                    for m in inner_matches.iter().take(2) {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            ui.label(
                                                RichText::new(if m.is_dir { "DIR" } else { "FILE" })
                                                    .size(9.5)
                                                    .strong()
                                                    .color(if m.is_dir {
                                                        card_accent
                                                    } else {
                                                        p.text_muted
                                                    }),
                                            );
                                            if ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(&m.rel_path)
                                                            .size(11.0)
                                                            .color(p.text_primary),
                                                    )
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                                )
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .on_hover_text("Click to reveal in File Explorer")
                                                .clicked()
                                            {
                                                *pending_action = Some(
                                                    ProjectAction::OpenExplorer(
                                                        m.full_path.clone(),
                                                    ),
                                                );
                                            }
                                        });
                                    }
                                });
                        }

                        // Bottom action bar
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if card_action_button(ui, "Open", p)
                                    .on_hover_text("Open in File Explorer")
                                    .clicked()
                                {
                                    *pending_action =
                                        Some(ProjectAction::OpenExplorer(proj.path.clone()));
                                }
                                if card_action_button(ui, "Terminal", p)
                                    .on_hover_text("Open Terminal in this folder")
                                    .clicked()
                                {
                                    *pending_action =
                                        Some(ProjectAction::OpenTerminal(proj.path.clone()));
                                }
                                if card_action_button(ui, "Rename", p)
                                    .on_hover_text("Rename this project folder")
                                    .clicked()
                                {
                                    *pending_action =
                                        Some(ProjectAction::QuickRename(proj.path.clone()));
                                }
                                if card_action_button(ui, "Files", p)
                                    .on_hover_text("Batch rename files & subfolders inside")
                                    .clicked()
                                {
                                    *pending_action = Some(ProjectAction::BatchRenameInside(
                                        proj.path.clone(),
                                        String::new(),
                                    ));
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let details_label =
                                            if is_selected { "Hide" } else { "Details" };
                                        if card_action_button(ui, details_label, p).clicked() {
                                            *pending_action =
                                                Some(ProjectAction::Inspect(proj.path.clone()));
                                        }
                                    },
                                );
                            });
                            ui.add_space(3.0);
                            ui.separator();
                        });
                    },
                );
            });

        // Whole-card hover, pointer cursor, click/double-click, and right-click context menu!
        let rect = frame_resp.response.rect;
        let is_hovered = ui.rect_contains_pointer(rect);
        ui.ctx().data_mut(|d| d.insert_temp(card_id, is_hovered));

        let bg_interact = ui.interact(rect, card_id, egui::Sense::click());
        if is_hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if bg_interact.clicked() && pending_action.is_none() {
            *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
        }
        if bg_interact.double_clicked() {
            *pending_action = Some(ProjectAction::OpenExplorer(proj.path.clone()));
        }
        bg_interact.context_menu(|ui| {
            Self::show_project_context_menu(ui, proj, meta.favorite, pending_action);
        });

        // Top accent stripe (widens smoothly on hover!)
        let bar_w = if is_hovered || is_selected { 112.0 } else { 54.0 };
        let bar_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 14.0, rect.top()),
            egui::pos2(rect.left() + 14.0 + bar_w, rect.top() + 3.0),
        );
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), card_accent);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_project_row(
        &self,
        ui: &mut egui::Ui,
        proj: &ProjectEntry,
        meta: &crate::config::ProjectMeta,
        is_selected: bool,
        is_checked: bool,
        p: &Palette,
        pending_action: &mut Option<ProjectAction>,
    ) {
        let card_accent = proj.tab_accent.to_color32();
        let row_id = ui.make_persistent_id(("proj_row", &proj.path));
        let prev_hovered = ui.ctx().data(|d| d.get_temp::<bool>(row_id).unwrap_or(false));

        let border = if is_selected || is_checked {
            Stroke::new(1.5, card_accent)
        } else if prev_hovered {
            Stroke::new(1.2, card_accent.gamma_multiply(0.7))
        } else {
            Stroke::new(1.0, p.border)
        };
        let bg = if prev_hovered {
            p.bg_card_hover
        } else {
            p.bg_card
        };

        let frame_resp = egui::Frame::new()
            .fill(bg)
            .stroke(border)
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut checked = is_checked;
                    if ui
                        .checkbox(&mut checked, "")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .changed()
                    {
                        *pending_action =
                            Some(ProjectAction::ToggleMultiSelect(proj.path.clone()));
                    }

                    let star_text = if meta.favorite { "★" } else { "☆" };
                    let star_color = if meta.favorite {
                        p.warning
                    } else {
                        p.text_muted
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(star_text).size(14.0).color(star_color))
                                .frame(false),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *pending_action = Some(ProjectAction::ToggleFavorite(proj.path.clone()));
                    }

                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 4.0, card_accent);

                    let name_resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(&proj.name)
                                    .size(13.5)
                                    .strong()
                                    .color(p.text_primary),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if name_resp.clicked() {
                        *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
                    }
                    if name_resp.double_clicked() {
                        *pending_action = Some(ProjectAction::OpenExplorer(proj.path.clone()));
                    }

                    ui.label(
                        RichText::new(&proj.parent_label)
                            .size(11.5)
                            .color(p.text_muted),
                    );

                    for kind in proj.detected_kinds.iter().take(2) {
                        pill_badge(ui, kind, card_accent);
                    }
                    for tag in meta.tags.iter().take(2) {
                        subtle_chip(ui, &format!("#{tag}"), p);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if card_action_button(
                            ui,
                            if is_selected { "Hide" } else { "Details" },
                            p,
                        )
                        .clicked()
                        {
                            *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
                        }
                        if card_action_button(ui, "Files", p).clicked() {
                            *pending_action = Some(ProjectAction::BatchRenameInside(
                                proj.path.clone(),
                                String::new(),
                            ));
                        }
                        if card_action_button(ui, "Rename", p).clicked() {
                            *pending_action = Some(ProjectAction::QuickRename(proj.path.clone()));
                        }
                        if card_action_button(ui, "Terminal", p).clicked() {
                            *pending_action = Some(ProjectAction::OpenTerminal(proj.path.clone()));
                        }
                        if card_action_button(ui, "Open", p).clicked() {
                            *pending_action = Some(ProjectAction::OpenExplorer(proj.path.clone()));
                        }
                        ui.label(
                            RichText::new(format_relative_time(proj.modified))
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });
            });

        let rect = frame_resp.response.rect;
        let is_hovered = ui.rect_contains_pointer(rect);
        ui.ctx().data_mut(|d| d.insert_temp(row_id, is_hovered));
        let bg_interact = ui.interact(rect, row_id, egui::Sense::click());
        if is_hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if bg_interact.clicked() && pending_action.is_none() {
            *pending_action = Some(ProjectAction::Inspect(proj.path.clone()));
        }
        if bg_interact.double_clicked() {
            *pending_action = Some(ProjectAction::OpenExplorer(proj.path.clone()));
        }
        bg_interact.context_menu(|ui| {
            Self::show_project_context_menu(ui, proj, meta.favorite, pending_action);
        });
    }

    fn render_empty_state(&mut self, ui: &mut egui::Ui, p: &Palette, accent: Color32) {
        let has_roots = match &self.active_tab {
            ActiveTab::All => self.config.tabs.iter().any(|t| !t.root_folders.is_empty()),
            ActiveTab::Tab(id) => self
                .config
                .tabs
                .iter()
                .find(|t| &t.id == id)
                .is_some_and(|t| !t.root_folders.is_empty()),
        };

        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            egui::Frame::new()
                .fill(p.bg_surface)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::same(28))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.vertical_centered(|ui| {
                        if !has_roots {
                            ui.label(
                                RichText::new("Connect Your First Project Folder")
                                    .size(18.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(
                                    "Attach one or more folders on your PC to this tab. ProjDeck will index your projects so you can find, tag, open, and cleanly rename them in seconds.",
                                )
                                .size(13.0)
                                .color(p.text_secondary),
                            );
                            ui.add_space(16.0);
                            if matches!(self.active_tab, ActiveTab::Tab(_)) {
                                if primary_button(ui, "+ Add Project Folder", accent).clicked() {
                                    self.add_folder_to_active_tab();
                                }
                            } else {
                                ui.label(
                                    RichText::new(
                                        "Pick a purpose tab above (like 3D / CAD, App Development, or Website Development) to attach folders.",
                                    )
                                    .size(12.5)
                                    .color(p.text_muted),
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new("No Matching Projects")
                                    .size(17.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Try clearing your search query or filters, or adjust the tab's scan depth.",
                                )
                                .size(13.0)
                                .color(p.text_secondary),
                            );
                            ui.add_space(12.0);
                            if ui.button("Clear Filters").clicked() {
                                self.search_query.clear();
                                self.favorites_only = false;
                                self.selected_tag_filter = None;
                            }
                        }
                    });
                });
        });
    }

    fn render_inspector(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        accent: Color32,
        ctx: &egui::Context,
    ) {
        let Some(selected_path) = self.selected_project_path.clone() else {
            return;
        };

        let proj_name = selected_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| selected_path.display().to_string());

        // Header + Up + Close
        ui.horizontal(|ui| {
            if let Some(parent) = selected_path.parent() {
                if parent.exists()
                    && ui
                        .small_button("↑ Up")
                        .on_hover_text(format!("Go up to {}", parent.display()))
                        .clicked()
                {
                    self.inspect_folder(parent.to_path_buf());
                    return;
                }
            }
            ui.add(
                egui::Label::new(
                    RichText::new(&proj_name)
                        .size(15.5)
                        .strong()
                        .color(p.text_primary),
                )
                .truncate(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Close ×").clicked() {
                    self.selected_project_path = None;
                    self.selected_project_items.clear();
                }
            });
        });

        // Interactive Hierarchy Breadcrumbs (click any ancestor to jump UP & rename parent folders!)
        let mut ancestors: Vec<PathBuf> = Vec::new();
        let mut cur: Option<&Path> = Some(&selected_path);
        while let Some(path) = cur {
            ancestors.push(path.to_path_buf());
            cur = path.parent();
        }
        ancestors.reverse();
        // Keep last 4 breadcrumb levels for cleanliness
        let start_idx = ancestors.len().saturating_sub(4);
        let mut jump_to: Option<PathBuf> = None;

        ui.add_space(4.0);
        egui::Frame::new()
            .fill(p.bg_input)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                    for (i, anc) in ancestors[start_idx..].iter().enumerate() {
                        if i > 0 {
                            ui.label(RichText::new("›").size(11.0).color(p.text_muted));
                        }
                        let seg_name = anc
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| anc.display().to_string());
                        let is_current = anc == &selected_path;
                        let lbl = RichText::new(seg_name).size(11.0).color(if is_current {
                            accent
                        } else {
                            p.text_secondary
                        });
                        if ui
                            .add(egui::Label::new(lbl).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "Click to inspect & rename inside {}",
                                anc.display()
                            ))
                            .clicked()
                            && !is_current
                        {
                            jump_to = Some(anc.clone());
                        }
                    }
                });
            });
        if let Some(target) = jump_to {
            self.inspect_folder(target);
            return;
        }

        ui.add_space(8.0);
        // Primary & Secondary Folder Actions (including Rename This Folder at ANY level!)
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if primary_button(ui, "Open", accent).clicked() {
                if let Err(e) = open_in_file_manager(&selected_path) {
                    self.notify_err(e);
                }
            }
            if ui.button("Terminal").clicked() {
                if let Err(e) = open_in_terminal(&selected_path) {
                    self.notify_err(e);
                }
            }
            if ui
                .button("VS Code")
                .on_hover_text("Open folder in VS Code")
                .clicked()
            {
                if let Err(e) = open_in_vscode(&selected_path) {
                    self.notify_err(e);
                }
            }
            if selected_path.parent().is_some()
                && tinted_button(ui, "Rename Folder", accent)
                    .on_hover_text("Rename this folder (works at any hierarchy level!)")
                    .clicked()
            {
                self.quick_rename = Some(QuickRenameModal {
                    target_path: selected_path.clone(),
                    new_name: proj_name.clone(),
                });
            }
            if ui
                .button("Copy Path")
                .on_hover_text("Copy full folder path to clipboard")
                .clicked()
            {
                ctx.copy_text(selected_path.display().to_string());
                self.notify_ok("Copied folder path to clipboard.");
            }
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Tags & Notes collapsible section so Contents gets plenty of room
        egui::CollapsingHeader::new(
            RichText::new("Tags & Notes")
                .size(12.5)
                .strong()
                .color(p.text_primary),
        )
        .default_open(true)
        .show(ui, |ui| {
            let mut meta = self.config.meta_for(&selected_path);
            let mut meta_changed = false;

            let mut tag_to_remove: Option<usize> = None;
            if !meta.tags.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (idx, tag) in meta.tags.iter().enumerate() {
                        egui::Frame::new()
                            .fill(accent.gamma_multiply(0.16))
                            .stroke(Stroke::new(1.0, accent.gamma_multiply(0.45)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new(format!("#{tag}")).size(11.5).color(accent),
                                    );
                                    if ui.small_button("×").clicked() {
                                        tag_to_remove = Some(idx);
                                    }
                                });
                            });
                    }
                });
            }
            if let Some(rm) = tag_to_remove {
                meta.tags.remove(rm);
                meta_changed = true;
            }

            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.new_tag_input)
                        .desired_width(ui.available_width() - 56.0)
                        .hint_text("Add tag (e.g. active, dev, print)..."),
                );
                let submitted =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Add").clicked() || submitted)
                    && !self.new_tag_input.trim().is_empty()
                {
                    let clean = self.new_tag_input.trim().trim_start_matches('#').to_string();
                    if !clean.is_empty()
                        && !meta.tags.iter().any(|t| t.eq_ignore_ascii_case(&clean))
                    {
                        meta.tags.push(clean);
                        meta_changed = true;
                    }
                    self.new_tag_input.clear();
                }
            });

            ui.add_space(4.0);
            let note_resp = ui.add(
                egui::TextEdit::multiline(&mut meta.note)
                    .desired_rows(2)
                    .desired_width(ui.available_width())
                    .hint_text("Quick notes, printer settings, build steps..."),
            );
            if note_resp.changed() {
                meta_changed = true;
            }

            if meta_changed {
                *self.config.meta_for_mut(&selected_path) = meta;
                self.save_config();
            }
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Contents header + Batch Rename Inside + + (DEV) + New Folder
        let project_indexed: Vec<IndexedEntry> = self
            .projects
            .iter()
            .find(|pr| pr.path == selected_path)
            .map(|pr| pr.indexed_entries.clone())
            .unwrap_or_default();

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
            ui.label(
                RichText::new(format!("Contents ({})", self.selected_project_items.len()))
                    .size(12.5)
                    .strong()
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Refresh")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Reload files & folders in this directory")
                    .clicked()
                {
                    self.rescan_projects();
                    self.notify_ok("Refreshed folder contents.");
                }
                if ui
                    .small_button("+ Folder")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Create a new subfolder here")
                    .clicked()
                {
                    self.new_folder = Some(NewFolderModal {
                        parent_dir: selected_path.clone(),
                        folder_name: String::new(),
                        title: format!("New Subfolder in '{proj_name}'"),
                    });
                }
                if ui
                    .small_button("+(DEV)")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Quickly add '(DEV) ' prefix to files/folders inside")
                    .clicked()
                {
                    self.open_batch_rename_for_dir(&selected_path, false, "(DEV) ".into());
                }
                if tinted_button(ui, "Batch Rename", accent)
                    .on_hover_text("Batch rename & add prefixes to files/folders here")
                    .clicked()
                {
                    self.open_batch_rename_for_dir(&selected_path, false, String::new());
                }
            });
        });

        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.bg_input)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.inspector_search)
                            .frame(egui::Frame::NONE)
                            .desired_width((ui.available_width() - 24.0).max(80.0))
                            .hint_text("Search files & subfolders inside..."),
                    );
                    if !self.inspector_search.is_empty()
                        && ui
                            .small_button("×")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    {
                        self.inspector_search.clear();
                    }
                });
            });

        ui.add_space(6.0);
        let active_filter = if !self.inspector_search.trim().is_empty() {
            self.inspector_search.trim().to_lowercase()
        } else {
            self.search_query.trim().to_lowercase()
        };

        let mut pending_inspector_action: Option<InspectorAction> = None;

        if !active_filter.is_empty() && !project_indexed.is_empty() {
            let matches: Vec<&IndexedEntry> = project_indexed
                .iter()
                .filter(|e| e.rel_path_lower.contains(&active_filter))
                .collect();

            ui.label(
                RichText::new(format!("{} match(es) for '{}'", matches.len(), active_filter))
                    .size(11.0)
                    .color(accent),
            );
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("inspector_search_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for entry in matches.iter().take(150) {
                        Self::render_inspector_item_row(
                            ui,
                            &entry.full_path,
                            &entry.rel_path,
                            entry.is_dir,
                            None,
                            p,
                            accent,
                            &mut pending_inspector_action,
                        );
                        ui.add_space(4.0);
                    }
                });
        } else {
            let items_snapshot: Vec<DirItem> = self
                .selected_project_items
                .iter()
                .filter(|it| {
                    active_filter.is_empty()
                        || it.name.to_lowercase().contains(&active_filter)
                })
                .cloned()
                .collect();

            egui::ScrollArea::vertical()
                .id_salt("inspector_files_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for item in &items_snapshot {
                        let size_str = if item.is_dir {
                            None
                        } else {
                            Some(format_bytes(item.size_bytes))
                        };
                        Self::render_inspector_item_row(
                            ui,
                            &item.path,
                            &item.name,
                            item.is_dir,
                            size_str.as_deref(),
                            p,
                            accent,
                            &mut pending_inspector_action,
                        );
                        ui.add_space(4.0);
                    }
                });
        }

        if let Some(action) = pending_inspector_action {
            self.execute_inspector_action(action, ctx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_inspector_item_row(
        ui: &mut egui::Ui,
        path: &Path,
        display_name: &str,
        is_dir: bool,
        size_label: Option<&str>,
        p: &Palette,
        accent: Color32,
        pending: &mut Option<InspectorAction>,
    ) {
        let row_id = ui.make_persistent_id(("insp_row", path));
        let prev_hovered = ui.ctx().data(|d| d.get_temp::<bool>(row_id).unwrap_or(false));

        let fill = if prev_hovered {
            p.bg_card_hover
        } else {
            p.bg_card
        };
        let stroke = if prev_hovered {
            Stroke::new(1.1, accent.gamma_multiply(0.65))
        } else {
            Stroke::new(1.0, p.border)
        };

        let frame_resp = egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                let total_w = ui.available_width();
                let badge_w = 32.0;
                let size_w = if size_label.is_some() { 58.0 } else { 0.0 };
                let btn_w = 56.0;
                let spacing_total = if size_label.is_some() { 20.0 } else { 14.0 };
                let name_w = (total_w - badge_w - size_w - btn_w - spacing_total).max(60.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // 1. Fixed-width DIR / FILE badge
                    ui.allocate_ui_with_layout(
                        egui::vec2(badge_w, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let kind_lbl = if is_dir { "DIR" } else { "FILE" };
                            let kind_col = if is_dir { accent } else { p.text_muted };
                            ui.label(RichText::new(kind_lbl).size(10.0).strong().color(kind_col));
                        },
                    );

                    // 2. Strictly width-constrained filename (truncates cleanly, NEVER overlaps size or button!)
                    ui.allocate_ui_with_layout(
                        egui::vec2(name_w, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let lbl_resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(display_name)
                                            .size(12.0)
                                            .color(p.text_primary),
                                    )
                                    .truncate()
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(format!(
                                    "{}\n(Click to {}, right-click for options)",
                                    display_name,
                                    if is_dir {
                                        "open folder"
                                    } else {
                                        "reveal in Explorer"
                                    }
                                ));
                            if lbl_resp.clicked() {
                                if is_dir {
                                    *pending = Some(InspectorAction::DrillInto(path.to_path_buf()));
                                } else {
                                    *pending =
                                        Some(InspectorAction::RevealExplorer(path.to_path_buf()));
                                }
                            }
                            if lbl_resp.double_clicked() && !is_dir {
                                *pending = Some(InspectorAction::OpenDefault(path.to_path_buf()));
                            }
                        },
                    );

                    // 3. Optional right-aligned file size
                    if let Some(sz) = size_label {
                        ui.allocate_ui_with_layout(
                            egui::vec2(size_w, 18.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(sz).size(10.5).color(p.text_muted),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            },
                        );
                    }

                    // 4. Crisp Rename button
                    ui.allocate_ui_with_layout(
                        egui::vec2(btn_w, 20.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if card_action_button(ui, "Rename", p)
                                .on_hover_text("Rename item")
                                .clicked()
                            {
                                *pending = Some(InspectorAction::QuickRename(path.to_path_buf()));
                            }
                        },
                    );
                });
            });

        let rect = frame_resp.response.rect;
        let is_hovered = ui.rect_contains_pointer(rect);
        ui.ctx().data_mut(|d| d.insert_temp(row_id, is_hovered));
        let row_interact = ui.interact(rect, row_id, egui::Sense::click());
        if is_hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if row_interact.clicked() && pending.is_none() {
            if is_dir {
                *pending = Some(InspectorAction::DrillInto(path.to_path_buf()));
            } else {
                *pending = Some(InspectorAction::RevealExplorer(path.to_path_buf()));
            }
        }
        if row_interact.double_clicked() && !is_dir {
            *pending = Some(InspectorAction::OpenDefault(path.to_path_buf()));
        }

        // Full right-click context menu for every file & subfolder!
        row_interact.context_menu(|ui| {
            if is_dir {
                if ui.button("Open / Drill Into Folder").clicked() {
                    *pending = Some(InspectorAction::DrillInto(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Open in File Explorer").clicked() {
                    *pending = Some(InspectorAction::RevealExplorer(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Open in Terminal").clicked() {
                    *pending = Some(InspectorAction::OpenTerminal(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Open in VS Code").clicked() {
                    *pending = Some(InspectorAction::OpenVsCode(path.to_path_buf()));
                    ui.close();
                }
                ui.separator();
                if ui.button("Rename Folder...").clicked() {
                    *pending = Some(InspectorAction::QuickRename(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Add (DEV) Prefix").clicked() {
                    *pending = Some(InspectorAction::QuickAddDevPrefix(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Batch Rename Inside...").clicked() {
                    *pending = Some(InspectorAction::BatchRenameInside(
                        path.to_path_buf(),
                        String::new(),
                    ));
                    ui.close();
                }
                if ui.button("Add (DEV) Prefix to Contents...").clicked() {
                    *pending = Some(InspectorAction::BatchRenameInside(
                        path.to_path_buf(),
                        "(DEV) ".into(),
                    ));
                    ui.close();
                }
            } else {
                if ui.button("Open with Default App").clicked() {
                    *pending = Some(InspectorAction::OpenDefault(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Reveal in File Explorer").clicked() {
                    *pending = Some(InspectorAction::RevealExplorer(path.to_path_buf()));
                    ui.close();
                }
                ui.separator();
                if ui.button("Rename File...").clicked() {
                    *pending = Some(InspectorAction::QuickRename(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Add (DEV) Prefix").clicked() {
                    *pending = Some(InspectorAction::QuickAddDevPrefix(path.to_path_buf()));
                    ui.close();
                }
                if ui.button("Duplicate File").clicked() {
                    *pending = Some(InspectorAction::DuplicateFile(path.to_path_buf()));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Move to Folder...").clicked() {
                *pending = Some(InspectorAction::MoveToFolder(path.to_path_buf()));
                ui.close();
            }
            if ui.button("Copy Full Path").clicked() {
                *pending = Some(InspectorAction::CopyPath(path.to_path_buf()));
                ui.close();
            }
            ui.separator();
            if ui
                .button(RichText::new("Delete...").color(Color32::from_rgb(244, 63, 94)))
                .clicked()
            {
                *pending = Some(InspectorAction::ConfirmDelete(path.to_path_buf(), is_dir));
                ui.close();
            }
        });
    }

    fn render_tab_editor_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut modal) = self.tab_editor.take() else {
            return;
        };

        let mut keep_open = true;
        let mut save_requested = false;
        let mut delete_requested = false;
        let mut move_delta: Option<isize> = None;

        let title = if modal.editing_index.is_some() {
            format!("Customize Tab — {}", modal.draft.name)
        } else {
            "Create New Workspace Tab".into()
        };

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(500.0)
            .max_width(500.0)
            .show(ctx, |ui| {
                egui::Grid::new("tab_editor_grid")
                    .num_columns(2)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Tab Name").strong());
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.draft.name)
                                .desired_width(320.0)
                                .hint_text("e.g. 3D / CAD, Game Dev, Clients"),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Short Badge").strong());
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.draft.badge)
                                .desired_width(120.0)
                                .hint_text("e.g. 3D, APP, WEB"),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Description").strong());
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.draft.description)
                                .desired_width(320.0)
                                .hint_text("Short description of this workspace"),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Scan Depth").strong());
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut modal.draft.scan_depth, 1, "1 — Direct");
                            ui.selectable_value(&mut modal.draft.scan_depth, 2, "2 — Cat / Proj");
                            ui.selectable_value(
                                &mut modal.draft.scan_depth,
                                3,
                                "3 — Cat / Sub / Proj",
                            );
                        });
                        ui.end_row();

                        ui.label(RichText::new("Default Naming").strong());
                        egui::ComboBox::from_id_salt("tab_default_case")
                            .selected_text(modal.draft.default_case.label())
                            .show_ui(ui, |ui| {
                                for style in CaseStyle::ALL {
                                    ui.selectable_value(
                                        &mut modal.draft.default_case,
                                        *style,
                                        style.label(),
                                    );
                                }
                            });
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.label(RichText::new("Accent Color").strong());
                ui.horizontal_wrapped(|ui| {
                    for (name, preset) in AccentColor::PRESETS {
                        let selected = modal.draft.accent == *preset;
                        let c = preset.to_color32();
                        let btn = egui::Button::new("")
                            .min_size(egui::vec2(26.0, 26.0))
                            .fill(c)
                            .stroke(if selected {
                                Stroke::new(2.5, Color32::WHITE)
                            } else {
                                Stroke::new(1.0, p.border)
                            })
                            .corner_radius(CornerRadius::same(13));
                        if ui.add(btn).on_hover_text(*name).clicked() {
                            modal.draft.accent = *preset;
                        }
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Root Folders").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Browse Folder...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title("Choose Root Folder")
                                .pick_folder()
                            {
                                if !modal.draft.root_folders.contains(&dir) {
                                    modal.draft.root_folders.push(dir);
                                }
                            }
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.manual_folder_input)
                            .desired_width(370.0)
                            .hint_text("Or paste a folder path (e.g. D:\\3d-dev)"),
                    );
                    if ui.button("Add Path").clicked() {
                        let trimmed = modal.manual_folder_input.trim();
                        if !trimmed.is_empty() {
                            let pb = PathBuf::from(trimmed);
                            if !modal.draft.root_folders.contains(&pb) {
                                modal.draft.root_folders.push(pb);
                            }
                            modal.manual_folder_input.clear();
                        }
                    }
                });

                let mut remove_folder_idx = None;
                for (i, folder) in modal.draft.root_folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(folder.display().to_string())
                                .size(12.0)
                                .color(if folder.exists() {
                                    p.text_secondary
                                } else {
                                    p.danger
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                remove_folder_idx = Some(i);
                            }
                        });
                    });
                }
                if let Some(rm) = remove_folder_idx {
                    modal.draft.root_folders.remove(rm);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if let Some(idx) = modal.editing_index {
                        if idx > 0 && ui.button("← Move Left").clicked() {
                            move_delta = Some(-1);
                        }
                        if idx + 1 < self.config.tabs.len() && ui.button("Move Right →").clicked() {
                            move_delta = Some(1);
                        }
                        if self.config.tabs.len() > 1 {
                            let del_btn = egui::Button::new(
                                RichText::new("Delete Tab").color(p.danger),
                            )
                            .fill(p.danger.gamma_multiply(0.12))
                            .stroke(Stroke::new(1.0, p.danger.gamma_multiply(0.45)));
                            if ui.add(del_btn).clicked() {
                                delete_requested = true;
                            }
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let accent = modal.draft.accent.to_color32();
                        if primary_button(ui, "Save Tab", accent).clicked() {
                            save_requested = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if let (Some(idx), Some(delta)) = (modal.editing_index, move_delta) {
            let new_idx = (idx as isize + delta) as usize;
            self.config.tabs.swap(idx, new_idx);
            modal.editing_index = Some(new_idx);
            self.save_config();
            self.tab_editor = Some(modal);
            return;
        }

        if delete_requested {
            if let Some(idx) = modal.editing_index {
                let removed = self.config.tabs.remove(idx);
                if self.active_tab == ActiveTab::Tab(removed.id) {
                    self.active_tab = self
                        .config
                        .tabs
                        .first()
                        .map(|t| ActiveTab::Tab(t.id.clone()))
                        .unwrap_or(ActiveTab::All);
                }
                self.save_config();
                self.rescan_projects();
                self.notify_ok(format!("Deleted tab '{}'", removed.name));
            }
            return;
        }

        if save_requested {
            if modal.draft.name.trim().is_empty() {
                self.notify_err("Tab name cannot be empty.");
                self.tab_editor = Some(modal);
                return;
            }
            if let Some(idx) = modal.editing_index {
                self.config.tabs[idx] = modal.draft.clone();
                self.active_tab = ActiveTab::Tab(modal.draft.id.clone());
            } else {
                let base_id: String = modal
                    .draft
                    .name
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '-' })
                    .collect();
                let mut unique_id = if base_id.is_empty() {
                    "tab".to_string()
                } else {
                    base_id
                };
                let mut n = 2;
                while self.config.tabs.iter().any(|t| t.id == unique_id) {
                    unique_id = format!("tab-{n}");
                    n += 1;
                }
                modal.draft.id = unique_id.clone();
                self.config.tabs.push(modal.draft);
                self.active_tab = ActiveTab::Tab(unique_id);
            }
            self.save_config();
            self.rescan_projects();
            self.notify_ok("Saved tab settings.");
            return;
        }

        if keep_open {
            self.tab_editor = Some(modal);
        }
    }

    fn render_quick_rename_modal(&mut self, ctx: &egui::Context, p: &Palette, accent: Color32) {
        let Some(mut modal) = self.quick_rename.take() else {
            return;
        };

        let mut keep_open = true;
        let mut apply_requested = false;
        let validation = validate_name(&modal.new_name);

        egui::Window::new("Rename")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(450.0)
            .max_width(450.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(modal.target_path.display().to_string())
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.add_space(6.0);

                let resp = ui.add(
                    egui::TextEdit::singleline(&mut modal.new_name)
                        .desired_width(ui.available_width()),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply_requested = true;
                }

                // Quick prefix & case buttons right in single rename!
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Prefix:").size(11.5).color(p.text_muted));
                    for (label, prefix) in &PREFIX_PRESETS[..4] {
                        if ui.small_button(*label).clicked() {
                            if !modal
                                .new_name
                                .to_lowercase()
                                .starts_with(&prefix.to_lowercase())
                            {
                                modal.new_name = format!("{prefix}{}", modal.new_name);
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Format:").size(11.5).color(p.text_muted));
                    for style in [
                        CaseStyle::KebabCase,
                        CaseStyle::SnakeCase,
                        CaseStyle::PascalCase,
                        CaseStyle::TitleCase,
                    ] {
                        if ui.small_button(style.label()).clicked() {
                            let is_dir = modal.target_path.is_dir();
                            let rules = RenameRules {
                                case_style: style,
                                preserve_extension: !is_dir,
                                ..Default::default()
                            };
                            modal.new_name = crate::renamer::compute_new_name(
                                &modal.new_name,
                                is_dir,
                                &rules,
                                0,
                                None,
                            );
                        }
                    }
                });

                if let Err(ref err) = validation {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(p.danger));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(validation.is_ok(), |ui| {
                            if primary_button(ui, "Rename", accent).clicked() {
                                apply_requested = true;
                            }
                        });
                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if apply_requested && validation.is_ok() {
            match rename_single(&modal.target_path, &modal.new_name) {
                Ok(new_path) => {
                    if new_path != modal.target_path {
                        self.config.migrate_meta_path(&modal.target_path, &new_path);
                        if self.selected_project_path.as_deref()
                            == Some(modal.target_path.as_path())
                        {
                            self.selected_project_path = Some(new_path.clone());
                        }
                        self.push_undo(UndoBatch {
                            description: format!("rename to '{}'", modal.new_name),
                            reverse_ops: vec![crate::renamer::RenameOp {
                                from: new_path.clone(),
                                to: modal.target_path.clone(),
                            }],
                        });
                        self.save_config();
                        self.rescan_projects();
                        self.notify_ok(format!("Renamed to '{}'", modal.new_name));
                    }
                    return;
                }
                Err(e) => {
                    self.notify_err(e);
                }
            }
        }

        if keep_open {
            self.quick_rename = Some(modal);
        }
    }

    fn render_new_folder_modal(&mut self, ctx: &egui::Context, p: &Palette, accent: Color32) {
        let Some(mut modal) = self.new_folder.take() else {
            return;
        };

        let mut keep_open = true;
        let mut create_requested = false;
        let validation = validate_name(&modal.folder_name);

        egui::Window::new(&modal.title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(420.0)
            .max_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Location: {}", modal.parent_dir.display()))
                        .size(11.5)
                        .color(p.text_muted),
                );
                ui.add_space(6.0);

                let resp = ui.add(
                    egui::TextEdit::singleline(&mut modal.folder_name)
                        .desired_width(ui.available_width())
                        .hint_text("Enter new folder name..."),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create_requested = true;
                }

                if !modal.folder_name.is_empty() {
                    if let Err(ref err) = validation {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).size(12.0).color(p.danger));
                    }
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(validation.is_ok(), |ui| {
                            if primary_button(ui, "Create Folder", accent).clicked() {
                                create_requested = true;
                            }
                        });
                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if create_requested && validation.is_ok() {
            let full = modal.parent_dir.join(modal.folder_name.trim());
            if full.exists() {
                self.notify_err(format!("'{}' already exists.", modal.folder_name.trim()));
                self.new_folder = Some(modal);
                return;
            }
            match fs::create_dir_all(&full) {
                Ok(()) => {
                    self.rescan_projects();
                    self.inspect_folder(full);
                    self.notify_ok(format!("Created folder '{}'", modal.folder_name.trim()));
                    return;
                }
                Err(e) => {
                    self.notify_err(format!("Failed to create folder: {e}"));
                }
            }
        }

        if keep_open {
            self.new_folder = Some(modal);
        }
    }

    fn render_confirm_delete_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(modal) = self.confirm_delete.take() else {
            return;
        };

        let mut keep_open = true;
        let mut confirm = false;
        let name = modal
            .target_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| modal.target_path.display().to_string());

        egui::Window::new("Confirm Delete")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(430.0)
            .max_width(430.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Are you sure you want to permanently delete this {}?",
                        if modal.is_dir { "folder" } else { "file" }
                    ))
                    .size(13.5)
                    .strong()
                    .color(p.text_primary),
                );
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(p.danger.gamma_multiply(0.12))
                    .stroke(Stroke::new(1.0, p.danger.gamma_multiply(0.45)))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&name).strong().color(p.danger));
                        ui.label(
                            RichText::new(modal.target_path.display().to_string())
                                .size(11.0)
                                .color(p.text_secondary),
                        );
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let del_btn = egui::Button::new(
                            RichText::new("Delete Permanently")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(p.danger)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8));
                        if ui
                            .add(del_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            confirm = true;
                        }
                        if ui
                            .button("Cancel")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            keep_open = false;
                        }
                    });
                });
            });

        if confirm {
            match delete_path(&modal.target_path) {
                Ok(()) => {
                    if self.selected_project_path.as_deref() == Some(modal.target_path.as_path()) {
                        self.selected_project_path = modal.target_path.parent().map(|p| p.to_path_buf());
                    }
                    self.rescan_projects();
                    self.notify_ok(format!("Deleted '{name}'."));
                }
                Err(e) => self.notify_err(e),
            }
            return;
        }

        if keep_open {
            self.confirm_delete = Some(modal);
        }
    }

    fn render_batch_rename_modal(&mut self, ctx: &egui::Context, p: &Palette, accent: Color32) {
        let Some(mut modal) = self.batch_rename.take() else {
            return;
        };

        let mut keep_open = true;
        let mut apply_preview: Option<Vec<RenamePreviewItem>> = None;
        let mut toggle_recursive_reload = false;

        let preview_res = build_preview(&modal.targets, &modal.rules);

        egui::Window::new(&modal.title)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_size(egui::vec2(960.0, 620.0))
            .min_size(egui::vec2(760.0, 480.0))
            .show(ctx, |ui| {
                ui.columns(2, |cols| {
                    // LEFT COLUMN: Rules + Quick Prefix Presets + Filters
                    cols[0].vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("batch_rules_scroll")
                            .max_height(500.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Quick Prefix Presets")
                                        .size(13.0)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                                    for (label, prefix) in PREFIX_PRESETS {
                                        let active = modal.rules.prefix == *prefix;
                                        let btn = egui::Button::new(
                                            RichText::new(*label)
                                                .size(11.5)
                                                .strong()
                                                .color(if active {
                                                    Color32::WHITE
                                                } else {
                                                    accent
                                                }),
                                        )
                                        .fill(if active {
                                            accent
                                        } else {
                                            accent.gamma_multiply(0.14)
                                        })
                                        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.45)))
                                        .corner_radius(CornerRadius::same(6));
                                        if ui.add(btn).clicked() {
                                            if active {
                                                modal.rules.prefix.clear();
                                            } else {
                                                modal.rules.prefix = (*prefix).to_string();
                                            }
                                        }
                                    }
                                });

                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new("Renaming Rules")
                                        .size(13.5)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.add_space(4.0);

                                egui::Grid::new("batch_rules_grid")
                                    .num_columns(2)
                                    .spacing([10.0, 7.0])
                                    .show(ui, |ui| {
                                        ui.label("Prefix");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut modal.rules.prefix)
                                                .desired_width(240.0)
                                                .hint_text("e.g. (DEV)  or {date}_"),
                                        );
                                        ui.end_row();

                                        ui.label("Suffix");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut modal.rules.suffix)
                                                .desired_width(240.0)
                                                .hint_text("e.g. _final or _{date}"),
                                        );
                                        ui.end_row();

                                        ui.label("Case Style");
                                        egui::ComboBox::from_id_salt("batch_case_style")
                                            .selected_text(modal.rules.case_style.label())
                                            .show_ui(ui, |ui| {
                                                for s in CaseStyle::ALL {
                                                    ui.selectable_value(
                                                        &mut modal.rules.case_style,
                                                        *s,
                                                        s.label(),
                                                    );
                                                }
                                            });
                                        ui.end_row();

                                        if !modal.is_project_roots {
                                            ui.label("Apply To");
                                            egui::ComboBox::from_id_salt("batch_scope")
                                                .selected_text(modal.rules.scope.label())
                                                .show_ui(ui, |ui| {
                                                    for sc in [
                                                        RenameScope::Both,
                                                        RenameScope::FoldersOnly,
                                                        RenameScope::FilesOnly,
                                                    ] {
                                                        ui.selectable_value(
                                                            &mut modal.rules.scope,
                                                            sc,
                                                            sc.label(),
                                                        );
                                                    }
                                                });
                                            ui.end_row();
                                        }

                                        ui.label("Find");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut modal.rules.find)
                                                .desired_width(240.0)
                                                .hint_text("Text or regex pattern"),
                                        );
                                        ui.end_row();

                                        ui.label("Replace With");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut modal.rules.replace)
                                                .desired_width(240.0)
                                                .hint_text("Replacement text"),
                                        );
                                        ui.end_row();

                                        ui.label("");
                                        ui.checkbox(
                                            &mut modal.rules.use_regex,
                                            "Use Regular Expressions",
                                        );
                                        ui.end_row();

                                        if !modal.is_project_roots {
                                            ui.label("Ext Filter");
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut modal.rules.extension_filter,
                                                )
                                                .desired_width(240.0)
                                                .hint_text("Optional: e.g. stl, sc, png"),
                                            );
                                            ui.end_row();
                                        }

                                        ui.label("Name Filter");
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut modal.rules.name_filter,
                                            )
                                            .desired_width(240.0)
                                            .hint_text("Only rename items containing..."),
                                        );
                                        ui.end_row();
                                    });

                                ui.add_space(8.0);
                                ui.checkbox(
                                    &mut modal.rules.skip_duplicate_prefix,
                                    "Avoid duplicate prefix/suffix (won't double-add (DEV))",
                                );
                                ui.checkbox(
                                    &mut modal.rules.strip_leading_tag,
                                    "Strip existing leading (TAG) / [TAG] / 01_ first",
                                );
                                ui.checkbox(
                                    &mut modal.rules.clean_special_chars,
                                    "Clean up special characters & extra spaces",
                                );
                                if !modal.is_project_roots {
                                    ui.checkbox(
                                        &mut modal.rules.preserve_extension,
                                        "Preserve file extensions (.stl, .sc, .rs, ...)",
                                    );
                                }
                                if modal.base_dir.is_some() {
                                    if ui
                                        .checkbox(
                                            &mut modal.recursive,
                                            "Include subfolders recursively (entire tree)",
                                        )
                                        .changed()
                                    {
                                        toggle_recursive_reload = true;
                                    }
                                }

                                ui.add_space(4.0);
                                ui.checkbox(
                                    &mut modal.rules.auto_number,
                                    "Add sequential numbering",
                                );
                                if modal.rules.auto_number {
                                    ui.horizontal(|ui| {
                                        ui.label("Start:");
                                        ui.add(
                                            egui::DragValue::new(&mut modal.rules.number_start)
                                                .range(0..=9999),
                                        );
                                        ui.label("Digits:");
                                        ui.add(
                                            egui::DragValue::new(&mut modal.rules.number_padding)
                                                .range(1..=6),
                                        );
                                        ui.label("Sep:");
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut modal.rules.number_separator,
                                            )
                                            .desired_width(36.0),
                                        );
                                    });
                                }

                                ui.add_space(8.0);
                                if ui.button("Reset Rules").clicked() {
                                    let scope = modal.rules.scope;
                                    modal.rules = RenameRules {
                                        scope,
                                        ..Default::default()
                                    };
                                }
                            });
                    });

                    // RIGHT COLUMN: Live Diff Preview
                    cols[1].vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Live Preview")
                                    .size(14.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Select None").clicked() {
                                        for t in &mut modal.targets {
                                            t.selected = false;
                                        }
                                    }
                                    if ui.small_button("Select All").clicked() {
                                        for t in &mut modal.targets {
                                            t.selected = true;
                                        }
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);

                        match &preview_res {
                            Err(regex_err) => {
                                ui.label(RichText::new(regex_err).color(p.danger));
                            }
                            Ok(preview) => {
                                let ready_count = preview
                                    .iter()
                                    .filter(|i| i.status == PreviewStatus::Ready)
                                    .count();
                                let issue_count = preview
                                    .iter()
                                    .filter(|i| {
                                        matches!(
                                            i.status,
                                            PreviewStatus::Invalid(_) | PreviewStatus::Collision(_)
                                        )
                                    })
                                    .count();

                                ui.horizontal(|ui| {
                                    pill_badge(
                                        ui,
                                        &format!("{ready_count} ready to rename"),
                                        p.success,
                                    );
                                    subtle_chip(
                                        ui,
                                        &format!("{} total items", preview.len()),
                                        p,
                                    );
                                    if issue_count > 0 {
                                        pill_badge(
                                            ui,
                                            &format!("{issue_count} issue(s)"),
                                            p.danger,
                                        );
                                    }
                                });
                                ui.add_space(6.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("batch_preview_scroll")
                                    .max_height(430.0)
                                    .show(ui, |ui| {
                                        for (idx, item) in preview.iter().enumerate() {
                                            egui::Frame::new()
                                                .fill(p.bg_card)
                                                .stroke(Stroke::new(1.0, p.border))
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        if let Some(t) = modal.targets.get_mut(idx) {
                                                            ui.checkbox(&mut t.selected, "");
                                                        }
                                                        ui.vertical(|ui| {
                                                            // If recursive, show subtle relative parent folder
                                                            if modal.recursive {
                                                                if let Some(ref base) =
                                                                    modal.base_dir
                                                                {
                                                                    if let Some(parent) =
                                                                        item.original_path.parent()
                                                                    {
                                                                        if let Ok(rel) =
                                                                            parent.strip_prefix(
                                                                                base,
                                                                            )
                                                                        {
                                                                            let rs = rel
                                                                                .to_string_lossy()
                                                                                .replace('\\', "/");
                                                                            if !rs.is_empty() {
                                                                                ui.label(
                                                                                    RichText::new(
                                                                                        format!(
                                                                                            "{rs}/"
                                                                                        ),
                                                                                    )
                                                                                    .size(10.0)
                                                                                    .color(
                                                                                        p.text_muted,
                                                                                    ),
                                                                                );
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }

                                                            ui.horizontal(|ui| {
                                                                let tag = if item.is_dir {
                                                                    "DIR"
                                                                } else {
                                                                    "FILE"
                                                                };
                                                                ui.label(
                                                                    RichText::new(tag)
                                                                        .size(10.0)
                                                                        .strong()
                                                                        .color(if item.is_dir {
                                                                            accent
                                                                        } else {
                                                                            p.text_muted
                                                                        }),
                                                                );
                                                                ui.label(
                                                                    RichText::new(
                                                                        &item.original_name,
                                                                    )
                                                                    .size(12.0)
                                                                    .color(p.text_secondary),
                                                                );
                                                                if item.new_name
                                                                    != item.original_name
                                                                {
                                                                    ui.label(
                                                                        RichText::new("→")
                                                                            .color(p.text_muted),
                                                                    );
                                                                    let new_col =
                                                                        match &item.status {
                                                                            PreviewStatus::Ready => {
                                                                                p.success
                                                                            }
                                                                            PreviewStatus::Invalid(
                                                                                _,
                                                                            )
                                                                            | PreviewStatus::Collision(
                                                                                _,
                                                                            ) => p.danger,
                                                                            PreviewStatus::Unchanged => {
                                                                                p.text_muted
                                                                            }
                                                                        };
                                                                    ui.label(
                                                                        RichText::new(
                                                                            &item.new_name,
                                                                        )
                                                                        .size(12.0)
                                                                        .strong()
                                                                        .color(new_col),
                                                                    );
                                                                }
                                                            });

                                                            match &item.status {
                                                                PreviewStatus::Invalid(msg)
                                                                | PreviewStatus::Collision(msg) => {
                                                                    ui.label(
                                                                        RichText::new(msg)
                                                                            .size(11.0)
                                                                            .color(p.danger),
                                                                    );
                                                                }
                                                                _ => {}
                                                            }
                                                        });
                                                    });
                                                });
                                            ui.add_space(4.0);
                                        }
                                    });
                            }
                        }
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "Safe two-step rename with multi-level Undo (Ctrl+Z) if you change your mind.",
                        )
                        .size(11.5)
                        .color(p.text_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ready_count = preview_res
                            .as_ref()
                            .map(|v| {
                                v.iter()
                                    .filter(|i| i.status == PreviewStatus::Ready)
                                    .count()
                            })
                            .unwrap_or(0);

                        ui.add_enabled_ui(ready_count > 0, |ui| {
                            if primary_button(
                                ui,
                                &format!("Apply Rename ({ready_count})"),
                                accent,
                            )
                            .clicked()
                            {
                                if let Ok(ref preview) = preview_res {
                                    apply_preview = Some(preview.clone());
                                }
                            }
                        });

                        if ui.button("Cancel").clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if toggle_recursive_reload {
            if let Some(ref base) = modal.base_dir {
                let targets = if modal.recursive {
                    list_directory_recursive(base, &self.config.ignored_folders, 5)
                        .into_iter()
                        .map(|(path, is_dir)| RenameTarget {
                            path,
                            is_dir,
                            selected: true,
                        })
                        .collect()
                } else {
                    list_directory_items(base)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|it| RenameTarget {
                            path: it.path,
                            is_dir: it.is_dir,
                            selected: true,
                        })
                        .collect()
                };
                modal.targets = targets;
            }
        }

        if let Some(preview) = apply_preview {
            match apply_preview_batch(&preview, modal.title.clone()) {
                Ok((applied, undo)) => {
                    for op in &applied {
                        self.config.migrate_meta_path(&op.from, &op.to);
                        if self.selected_project_path.as_deref() == Some(op.from.as_path()) {
                            self.selected_project_path = Some(op.to.clone());
                        }
                    }
                    self.push_undo(undo);
                    self.multi_selected.clear();
                    self.save_config();
                    self.rescan_projects();
                    self.notify_ok(format!(
                        "Renamed {} item(s). Press Ctrl+Z or click Undo anytime to revert.",
                        applied.len()
                    ));
                    return;
                }
                Err(e) => {
                    self.notify_err(e);
                }
            }
        }

        if keep_open {
            self.batch_rename = Some(modal);
        }
    }
}
