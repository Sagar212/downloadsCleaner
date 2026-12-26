#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod glass;
mod sorter;

use app::GlassCleanApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GlassClean v1.0.0")
            .with_inner_size([680.0, 560.0])
            .with_min_inner_size([540.0, 440.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "GlassClean",
        options,
        Box::new(|cc| Ok(Box::new(GlassCleanApp::new(cc)))),
    )
}
