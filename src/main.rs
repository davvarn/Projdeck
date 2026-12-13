#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod platform;
mod renamer;
mod scanner;
mod theme;

use app::ProjectOrganizerApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ProjDeck")
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([860.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ProjDeck",
        options,
        Box::new(|cc| Ok(Box::new(ProjectOrganizerApp::new(cc)))),
    )
}
