//! Replicant Trainer — a single-player trainer for NieR Replicant ver.1.22474487139 (Steam).
//!
//! © 2026 Oz Vessalius (@Silhatote). MIT license. Not affiliated with Square Enix or
//! Toylogic.

// No console window in the release executable.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod game;
mod lilies;
mod scene;
mod settings;
mod sprites;
mod theme;
mod trainer;
mod ui;
// Sliders and option rows are kept for modules with values.
#[allow(dead_code)]
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = ui::icon_image();
    let viewport = egui::ViewportBuilder::default()
        .with_title("Replicant Trainer")
        .with_app_id("replicant-trainer")
        .with_inner_size([1120.0, 790.0])
        .with_min_inner_size([920.0, 680.0])
        .with_decorations(false)
        .with_icon(icon);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Replicant Trainer",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(cc)))),
    )
}
