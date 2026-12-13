<div align="center">

# ProjDeck

**A fast, customizable, 100% local desktop workspace & batch renamer written in Rust.**

Organize your **3D / CAD**, **App Development**, **Website Development**, **Tools**, and **Design** projects in one clean, open-source hub — find any project or nested file in milliseconds and batch-rename folders & files safely with live previews and multi-level Undo.

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange?logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/davvarn/Projdeck/actions/workflows/ci.yml/badge.svg)](https://github.com/davvarn/Projdeck/actions/workflows/ci.yml)
[![Support on Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20ProjDeck-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/davvarn)

<br/>

<img src="docs/screenshot.png" alt="ProjDeck Screenshot" width="900" />

</div>

---

## Highlights

- **Customizable Purpose Tabs** — Ships with **3D / CAD**, **App Development**, **Website Development**, **Tools & Scripts**, **Design & Media**, and an **All** overview. Add, edit, reorder, recolor (10 accent presets), change scan depth (`1`–`3` levels), or delete any tab.
- **Deep File & Folder Search (`Ctrl+K`)** — Recursively indexes files & subfolders inside every project so you can search by project name, filename, extension (`.stl`, `.sc`, `.rs`, `.tsx`), tag, or note — and click matched files directly on cards to reveal them in Explorer.
- **Smart Single & Batch Renamer**:
  - One-click prefix presets: `(DEV) `, `[WIP] `, `[DONE] `, `[ARCHIVE] `, `FINAL_`, `{date}_`, `v1_`, `BACKUP_`.
  - Duplicate-prefix protection (never double-adds `(DEV) `) and optional leading-tag stripping.
  - Case converters: `kebab-case`, `snake_case`, `PascalCase`, `camelCase`, `Title Case`, `lowercase`, `UPPERCASE`.
  - Find & Replace (plain text or Regex), auto-numbering, extension & name filters, and **recursive subfolder batch rename**.
  - **Live Diff Preview** with collision & Windows filename validation, safe two-step case-only renames, and **multi-level Undo (`Ctrl+Z`)**.
- **Hierarchy Browser & Right-Click Menus**:
  - Interactive breadcrumb navigation & `↑ Up` button to inspect and rename folders **higher up in your folder hierarchy** (automatically migrating saved tags, favorites, notes, and tab root paths).
  - Full right-click context menus on projects, folders, and files: Open, Reveal in Explorer, Terminal, VS Code, Rename, 1-click Add `(DEV) ` Prefix, Duplicate File, Move to Folder, Copy Path, and Safe Delete.
- **Dark & Light Themes** — Native GPU-accelerated Rust UI (`eframe`/`egui`) with zero runtime dependencies.

## 100% Local & Private

- **Zero network activity & zero telemetry** — no HTTP client crates, no cloud sync, no background tracking.
- **Safe Rust** — zero `unsafe` blocks in the application codebase.
- All configuration (tabs, root folders, favorites, tags, notes, theme) is stored locally in plain JSON at `%APPDATA%\projdeck\config.json` (Windows) or `~/.config/projdeck/config.json` (Linux/macOS).

## Quick Start

### Prerequisites
- [Rust](https://rustup.rs/) 1.85+ (Edition 2024)

### Build & Run

```bash
git clone https://github.com/davvarn/Projdeck.git
cd Projdeck
cargo run --release
```

### Run Tests

```bash
cargo test
```

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` or `Ctrl+F` | Focus global deep search |
| `F5` | Refresh / rescan all folders |
| `Ctrl+Z` | Undo last rename batch |
| `Esc` | Close active modal or clear selection |

## Contributing

Contributions, bug reports, and feature ideas are very welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## Support

If **ProjDeck** saves you time and helps keep your PC organized, consider supporting development on Ko-fi:

[![ko-fi](https://img.shields.io/badge/Buy%20me%20a%20coffee-ko--fi.com%2Fdavvarn-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/davvarn)

## License

Licensed under the [MIT License](LICENSE).
