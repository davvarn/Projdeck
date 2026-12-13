# Contributing to ProjDeck

Thank you for your interest in contributing! ProjDeck is open source under the MIT License and welcomes bug reports, feature ideas, UI/UX improvements, and pull requests.

## Getting Started

1. **Fork** the repository on GitHub and **clone** your fork:
   ```bash
   git clone https://github.com/<your-username>/projdeck.git
   cd projdeck
   ```
2. **Create a feature branch**:
   ```bash
   git checkout -b feat/your-feature-name
   ```
3. **Run tests & launch locally**:
   ```bash
   cargo test
   cargo run
   ```

## Project Structure

- `src/main.rs` — Window setup and application entry point
- `src/config.rs` — Persistent JSON configuration, tab definitions, metadata, path migration
- `src/scanner.rs` — Directory scanning, project type detection, recursive file indexing
- `src/renamer.rs` — Renaming rules, case conversion, regex, prefix presets, collision checks, safe two-step rename & undo
- `src/platform.rs` — Cross-platform OS helpers (Explorer/Finder, Terminal, VS Code, default app, move/duplicate/delete)
- `src/theme.rs` — Dark/Light color palette and reusable UI components
- `src/app.rs` — Main `eframe`/`egui` UI, modals, inspector, context menus, and keyboard shortcuts

## Guidelines

- Keep `cargo test` passing and avoid compiler warnings.
- Add unit tests in `src/renamer.rs` (or the relevant module) for new renaming or filesystem logic.
- Keep pull requests focused and include a short description (and a screenshot if changing the UI).
