use crate::config::AppConfig;
use crate::sorter::{execute_plan, scan_directory, undo_moves, ExecutedMove, ScanReport};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use std::path::PathBuf;

pub struct GlassCleanApp {
    config: AppConfig,
    target_dir: PathBuf,
    using_default_folder: bool,
    scan: ScanReport,
    last_moves: Vec<ExecutedMove>,
    status: String,
    log: Vec<String>,
    glass_applied: bool,
}

impl GlassCleanApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_glass_style(&cc.egui_ctx);

        let config = AppConfig::load();
        let (target_dir, using_default_folder) = config.resolve_target_dir();

        let mut app = Self {
            config,
            target_dir,
            using_default_folder,
            scan: ScanReport::default(),
            last_moves: Vec::new(),
            status: "Ready".to_string(),
            log: Vec::new(),
            glass_applied: false,
        };
        app.refresh_scan();
        app
    }

    fn refresh_scan(&mut self) {
        match scan_directory(
            &self.target_dir,
            self.config.group_by_extension_subfolder,
            self.config.organize_subfolders,
        ) {
            Ok(report) => {
                let total = report.file_count + report.folder_count;
                self.status = if total == 0 {
                    "Already clean — nothing to move.".to_string()
                } else {
                    format!(
                        "Found {} file(s) and {} folder(s) ready to organize.",
                        report.file_count, report.folder_count
                    )
                };
                self.scan = report;
            }
            Err(err) => {
                self.status = err;
                self.scan = ScanReport::default();
            }
        }
    }

    fn run_sort(&mut self) {
        if self.scan.moves.is_empty() {
            self.status = "Nothing to sort.".to_string();
            return;
        }
        let result = execute_plan(&self.scan.moves);
        let moved_count = result.moved.len();
        let err_count = result.errors.len();

        self.log.clear();
        for m in &result.moved {
            let src = m
                .from
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("item");
            let rel_dst = m
                .to
                .strip_prefix(&self.target_dir)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| m.to.display().to_string());
            self.log.push(format!("Moved: {src}  ->  {rel_dst}"));
        }
        for e in &result.errors {
            self.log.push(format!("Error: {e}"));
        }

        if !result.moved.is_empty() {
            self.last_moves = result.moved;
        }
        self.status = if err_count == 0 {
            format!("Sorted {moved_count} item(s) cleanly.")
        } else {
            format!("Sorted {moved_count} item(s) with {err_count} error(s).")
        };
        self.refresh_scan_keep_status();
    }

    fn refresh_scan_keep_status(&mut self) {
        if let Ok(report) = scan_directory(
            &self.target_dir,
            self.config.group_by_extension_subfolder,
            self.config.organize_subfolders,
        ) {
            self.scan = report;
        }
    }

    fn run_undo(&mut self) {
        if self.last_moves.is_empty() {
            return;
        }
        let (restored, errors) = undo_moves(&self.last_moves);
        self.last_moves.clear();
        self.log.clear();
        self.log
            .push(format!("Undo complete: restored {restored} item(s)."));
        for e in errors {
            self.log.push(format!("Undo error: {e}"));
        }
        self.status = format!("Restored {restored} item(s).");
        self.refresh_scan_keep_status();
    }
}

fn configure_glass_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgba_unmultiplied(16, 20, 30, 215);
    visuals.panel_fill = Color32::from_rgba_unmultiplied(14, 18, 28, 205);
    visuals.faint_bg_color = Color32::from_rgba_unmultiplied(255, 255, 255, 10);
    visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(10, 13, 20, 220);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    visuals.widgets.noninteractive.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 18);
    visuals.widgets.inactive.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36));
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(120, 185, 255, 42);
    visuals.widgets.hovered.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(145, 210, 255, 130));
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(80, 165, 255, 75);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(88, 172, 255, 90);
    ctx.set_visuals(visuals);
}

fn glass_card() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 38),
        ))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
}

fn category_color(cat: &str) -> Color32 {
    match cat {
        "Images" => Color32::from_rgb(125, 211, 252),
        "Videos" => Color32::from_rgb(196, 181, 253),
        "Audio" => Color32::from_rgb(249, 168, 212),
        "Documents" => Color32::from_rgb(110, 231, 183),
        "Archives" => Color32::from_rgb(253, 224, 71),
        "Programs" => Color32::from_rgb(253, 186, 116),
        "Code" => Color32::from_rgb(147, 197, 253),
        "Folders" => Color32::from_rgb(165, 180, 252),
        _ => Color32::from_rgb(203, 213, 225),
    }
}

impl eframe::App for GlassCleanApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.05, 0.07, 0.11, 0.86]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.glass_applied {
            self.glass_applied = true;
            #[cfg(windows)]
            {
                use eframe::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = _frame.window_handle() {
                    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                        crate::glass::apply_windows_glass(win32.hwnd.get());
                    }
                }
            }
        }

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(12, 16, 26, 210))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("GlassClean")
                                .size(24.0)
                                .strong()
                                .color(Color32::from_rgb(235, 245, 255)),
                        );
                        ui.label(
                            RichText::new("v1.0.0  •  Lightweight Rust Folder Sorter")
                                .size(12.0)
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode_badge = if self.using_default_folder {
                            "Default Folder"
                        } else {
                            "Auto-Picked (App Location)"
                        };
                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(56, 189, 248, 30))
                            .stroke(Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(125, 211, 252, 90),
                            ))
                            .corner_radius(CornerRadius::same(20))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(mode_badge)
                                        .size(11.5)
                                        .color(Color32::from_rgb(186, 230, 253)),
                                );
                            });
                    });
                });

                ui.add_space(12.0);

                // Target folder card
                glass_card().show(ui, |ui| {
                    ui.label(
                        RichText::new("TARGET FOLDER")
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(self.target_dir.display().to_string())
                            .monospace()
                            .size(13.0)
                            .color(Color32::from_rgb(226, 232, 240)),
                    );
                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Browse Folder...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_directory(&self.target_dir)
                                .pick_folder()
                            {
                                self.target_dir = folder;
                                self.using_default_folder = false;
                                self.refresh_scan();
                            }
                        }

                        if ui.button("Save as Default").clicked() {
                            self.config.default_folder = Some(self.target_dir.clone());
                            self.using_default_folder = true;
                            match self.config.save() {
                                Ok(()) => self.status = "Saved default folder.".to_string(),
                                Err(e) => self.status = e,
                            }
                        }

                        if ui.button("Use App Location").clicked() {
                            self.config.default_folder = None;
                            let _ = self.config.save();
                            let (dir, is_def) = self.config.resolve_target_dir();
                            self.target_dir = dir;
                            self.using_default_folder = is_def;
                            self.refresh_scan();
                        }

                        if ui.button("Rescan").clicked() {
                            self.refresh_scan();
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut changed = false;
                        if ui
                            .checkbox(
                                &mut self.config.group_by_extension_subfolder,
                                "Group by Category\\ext\\",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .checkbox(
                                &mut self.config.organize_subfolders,
                                "Organize existing folders",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if changed {
                            let _ = self.config.save();
                            self.refresh_scan();
                        }
                    });
                });

                ui.add_space(12.0);

                // Category summary pills + Actions
                glass_card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("PREVIEW")
                                .size(11.0)
                                .strong()
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(&self.status)
                                    .size(12.0)
                                    .color(Color32::from_rgb(186, 230, 253)),
                            );
                        });
                    });

                    ui.add_space(8.0);
                    if self.scan.category_counts.is_empty() {
                        ui.label(
                            RichText::new("No unsorted files or folders detected.")
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (cat, count) in &self.scan.category_counts {
                                let col = category_color(cat);
                                Frame::new()
                                    .fill(Color32::from_rgba_unmultiplied(
                                        col.r(),
                                        col.g(),
                                        col.b(),
                                        26,
                                    ))
                                    .stroke(Stroke::new(
                                        1.0,
                                        Color32::from_rgba_unmultiplied(
                                            col.r(),
                                            col.g(),
                                            col.b(),
                                            110,
                                        ),
                                    ))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{cat}: {count}"))
                                                .size(12.0)
                                                .strong()
                                                .color(col),
                                        );
                                    });
                            }
                        });
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let can_sort = !self.scan.moves.is_empty();
                        let sort_btn = egui::Button::new(
                            RichText::new("Clean & Sort Now")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(if can_sort {
                            Color32::from_rgba_unmultiplied(14, 165, 233, 210)
                        } else {
                            Color32::from_rgba_unmultiplied(100, 116, 139, 90)
                        })
                        .min_size(Vec2::new(160.0, 34.0))
                        .corner_radius(CornerRadius::same(10));

                        if ui.add_enabled(can_sort, sort_btn).clicked() {
                            self.run_sort();
                        }

                        let can_undo = !self.last_moves.is_empty();
                        let undo_btn = egui::Button::new(
                            RichText::new("Undo Last Sort").size(13.0),
                        )
                        .min_size(Vec2::new(125.0, 34.0))
                        .corner_radius(CornerRadius::same(10));

                        if ui.add_enabled(can_undo, undo_btn).clicked() {
                            self.run_undo();
                        }
                    });
                });

                ui.add_space(12.0);

                // Preview / Activity list
                glass_card().show(ui, |ui| {
                    let heading = if !self.log.is_empty() {
                        "ACTIVITY LOG"
                    } else {
                        "PLANNED MOVES"
                    };
                    ui.label(
                        RichText::new(heading)
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                    ui.add_space(6.0);

                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            if !self.log.is_empty() {
                                for line in &self.log {
                                    ui.label(
                                        RichText::new(line)
                                            .monospace()
                                            .size(11.5)
                                            .color(Color32::from_rgb(203, 213, 225)),
                                    );
                                }
                            } else {
                                for item in &self.scan.moves {
                                    let name = item
                                        .from
                                        .file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("item");
                                    let rel = item
                                        .to
                                        .strip_prefix(&self.target_dir)
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|_| item.to.display().to_string());
                                    let tag = if item.is_dir { "[DIR]" } else { "[FILE]" };
                                    ui.label(
                                        RichText::new(format!("{tag} {name}  ->  {rel}"))
                                            .monospace()
                                            .size(11.5)
                                            .color(Color32::from_rgb(203, 213, 225)),
                                    );
                                }
                            }
                        });
                });
            });
    }
}
