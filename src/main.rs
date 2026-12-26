#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod glass;
mod scanner;
mod sorter;
mod theme;

use app::BeeCleanerApp;
use eframe::egui;
use std::sync::Arc;

const ICON_RGBA_64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_64.rgba"));

fn main() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: ICON_RGBA_64.to_vec(),
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("BeeCleaner")
            .with_icon(Arc::new(icon))
            .with_inner_size([760.0, 620.0])
            .with_min_inner_size([600.0, 480.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "BeeCleaner",
        options,
        Box::new(|cc| Ok(Box::new(BeeCleanerApp::new(cc)))),
    )
}
