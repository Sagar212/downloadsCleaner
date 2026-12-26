#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod glass;
mod sorter;
mod theme;

use app::GlassCleanApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GlassClean")
            .with_inner_size([760.0, 640.0])
            .with_min_inner_size([600.0, 500.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "GlassClean",
        options,
        Box::new(|cc| Ok(Box::new(GlassCleanApp::new(cc)))),
    )
}
