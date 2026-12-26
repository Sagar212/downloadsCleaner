use crate::config::{AppConfig, GlassTheme};
use crate::sorter::{execute_plan, scan_directory, undo_moves, ExecutedMove, ScanReport};
use crate::theme::{
    apply_egui_visuals, glass_button, glass_card, glass_toggle_switch, install_windows_fonts,
    mono_font, paint_ambient_glass_backdrop, primary_glass_cta, regular_font,
    segmented_theme_switcher, semibold_font, GlassPalette,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, RichText, Stroke, Vec2};
use std::path::PathBuf;

#[derive(Clone)]
struct LogEntry {
    tag: &'static str,
    source: String,
    target: String,
    is_error: bool,
}

pub struct GlassCleanApp {
    config: AppConfig,
    target_dir: PathBuf,
    using_default_folder: bool,
    scan: ScanReport,
    last_moves: Vec<ExecutedMove>,
    status: String,
    status_is_error: bool,
    log: Vec<LogEntry>,
    applied_dwm_theme: Option<GlassTheme>,
}

impl GlassCleanApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_windows_fonts(&cc.egui_ctx);

        let config = AppConfig::load();
        apply_egui_visuals(&cc.egui_ctx, config.theme);
        let (target_dir, using_default_folder) = config.resolve_target_dir();

        let mut app = Self {
            config,
            target_dir,
            using_default_folder,
            scan: ScanReport::default(),
            last_moves: Vec::new(),
            status: "Ready".to_string(),
            status_is_error: false,
            log: Vec::new(),
            applied_dwm_theme: None,
        };
        app.refresh_scan();
        app
    }

    fn refresh_scan(&mut self) {
        self.log.clear();
        match scan_directory(
            &self.target_dir,
            self.config.group_by_extension_subfolder,
            self.config.organize_subfolders,
        ) {
            Ok(report) => {
                let total = report.file_count + report.folder_count;
                self.status_is_error = false;
                self.status = if total == 0 {
                    "Sparkling clean — no unsorted items.".to_string()
                } else {
                    format!(
                        "{} file(s) & {} folder(s) ready to sort",
                        report.file_count, report.folder_count
                    )
                };
                self.scan = report;
            }
            Err(err) => {
                self.status_is_error = true;
                self.status = err;
                self.scan = ScanReport::default();
            }
        }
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
                .unwrap_or("item")
                .to_string();
            let rel_dst = m
                .to
                .strip_prefix(&self.target_dir)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| m.to.display().to_string());
            self.log.push(LogEntry {
                tag: "MOVED",
                source: src,
                target: rel_dst,
                is_error: false,
            });
        }
        for e in &result.errors {
            self.log.push(LogEntry {
                tag: "ERROR",
                source: e.clone(),
                target: String::new(),
                is_error: true,
            });
        }

        if !result.moved.is_empty() {
            self.last_moves = result.moved;
        }
        self.status_is_error = err_count > 0;
        self.status = if err_count == 0 {
            format!("Sorted {moved_count} item(s) cleanly")
        } else {
            format!("Sorted {moved_count} item(s) with {err_count} error(s)")
        };
        self.refresh_scan_keep_status();
    }

    fn run_undo(&mut self) {
        if self.last_moves.is_empty() {
            return;
        }
        let (restored, errors) = undo_moves(&self.last_moves);
        self.last_moves.clear();
        self.log.clear();
        self.log.push(LogEntry {
            tag: "UNDO",
            source: format!("Restored {restored} item(s) to original location"),
            target: String::new(),
            is_error: false,
        });
        for e in &errors {
            self.log.push(LogEntry {
                tag: "ERROR",
                source: e.clone(),
                target: String::new(),
                is_error: true,
            });
        }
        self.status_is_error = !errors.is_empty();
        self.status = format!("Restored {restored} item(s)");
        self.refresh_scan_keep_status();
    }
}

impl eframe::App for GlassCleanApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent framebuffer so Windows 11 DWM Acrylic composites behind our glass tint
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_dwm_theme != Some(self.config.theme) {
            self.applied_dwm_theme = Some(self.config.theme);
            apply_egui_visuals(ctx, self.config.theme);
            crate::glass::apply_windows_glass(self.config.theme);
        }

        let p = GlassPalette::for_theme(self.config.theme);

        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::same(20)))
            .show(ctx, |ui| {
                // Paint frosted White Glass or Black Glass backdrop + subtle ambient refraction orbs
                let full_rect = ctx.screen_rect();
                paint_ambient_glass_backdrop(ui, full_rect, &p);

                // ── 1. HEADER BAR ──────────────────────────────────────────────────
                ui.horizontal(|ui| {
                    // Custom glass prism emblem
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::new(40.0, 40.0), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect(
                        icon_rect,
                        CornerRadius::same(12),
                        p.cta_fill,
                        Stroke::new(1.0_f32, p.cta_border),
                        egui::StrokeKind::Inside,
                    );
                    // Inner diamond/glass facet
                    let c = icon_rect.center();
                    let pts = vec![
                        Pos2::new(c.x, c.y - 10.0),
                        Pos2::new(c.x + 10.0, c.y),
                        Pos2::new(c.x, c.y + 10.0),
                        Pos2::new(c.x - 10.0, c.y),
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        pts,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 225),
                        Stroke::NONE,
                    ));

                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("GlassClean")
                                .font(semibold_font(22.0))
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new("Smart Folder & Extension Sorter  •  v1.0.0")
                                .font(regular_font(12.0))
                                .color(p.text_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut theme_choice = self.config.theme;
                        if segmented_theme_switcher(ui, &p, &mut theme_choice) {
                            self.config.theme = theme_choice;
                            let _ = self.config.save();
                            self.applied_dwm_theme = None;
                        }
                    });
                });

                ui.add_space(14.0);

                // ── 2. TARGET DIRECTORY GLASS CARD ─────────────────────────────────
                glass_card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("TARGET DIRECTORY")
                                .font(semibold_font(11.0))
                                .color(p.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mode_label = if self.using_default_folder {
                                "Default Folder"
                            } else {
                                "Auto-Picked (App Folder)"
                            };
                            Frame::new()
                                .fill(p.badge_fill)
                                .stroke(Stroke::new(1.0_f32, p.badge_border))
                                .corner_radius(CornerRadius::same(20))
                                .inner_margin(Margin::symmetric(11, 4))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(mode_label)
                                            .font(semibold_font(11.5))
                                            .color(p.badge_text),
                                    );
                                });
                        });
                    });

                    ui.add_space(8.0);

                    // Recessed frosted path bar
                    Frame::new()
                        .fill(p.well_fill)
                        .stroke(Stroke::new(1.0_f32, p.well_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(self.target_dir.display().to_string())
                                    .font(mono_font(12.5))
                                    .color(p.text_primary),
                            );
                        });

                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        if glass_button(ui, &p, "Browse Folder...", Vec2::new(124.0, 34.0), true)
                            .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_directory(&self.target_dir)
                                .pick_folder()
                            {
                                self.target_dir = folder;
                                self.using_default_folder = false;
                                self.refresh_scan();
                            }
                        }

                        if glass_button(ui, &p, "Save as Default", Vec2::new(120.0, 34.0), true)
                            .clicked()
                        {
                            self.config.default_folder = Some(self.target_dir.clone());
                            self.using_default_folder = true;
                            match self.config.save() {
                                Ok(()) => {
                                    self.status_is_error = false;
                                    self.status = "Saved as default folder".to_string();
                                }
                                Err(e) => {
                                    self.status_is_error = true;
                                    self.status = e;
                                }
                            }
                        }

                        if glass_button(ui, &p, "Use App Location", Vec2::new(124.0, 34.0), true)
                            .clicked()
                        {
                            self.config.default_folder = None;
                            let _ = self.config.save();
                            let (dir, is_def) = self.config.resolve_target_dir();
                            self.target_dir = dir;
                            self.using_default_folder = is_def;
                            self.refresh_scan();
                        }

                        if glass_button(ui, &p, "Rescan", Vec2::new(82.0, 34.0), true).clicked() {
                            self.refresh_scan();
                        }
                    });

                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        let mut changed = false;
                        if glass_toggle_switch(
                            ui,
                            &p,
                            &mut self.config.group_by_extension_subfolder,
                            "Group into Category\\ext\\",
                        ) {
                            changed = true;
                        }
                        if glass_toggle_switch(
                            ui,
                            &p,
                            &mut self.config.organize_subfolders,
                            "Organize existing subfolders",
                        ) {
                            changed = true;
                        }
                        if changed {
                            let _ = self.config.save();
                            self.refresh_scan();
                        }
                    });
                });

                ui.add_space(12.0);

                // ── 3. PREVIEW & ACTIONS GLASS CARD ────────────────────────────────
                glass_card(ui, &p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ORGANIZATION SUMMARY")
                                .font(semibold_font(11.0))
                                .color(p.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let status_col = if self.status_is_error {
                                p.danger_text
                            } else if self.scan.moves.is_empty() {
                                p.success_text
                            } else {
                                p.text_accent
                            };
                            ui.label(
                                RichText::new(&self.status)
                                    .font(semibold_font(12.5))
                                    .color(status_col),
                            );
                        });
                    });

                    ui.add_space(8.0);

                    if self.scan.category_counts.is_empty() {
                        ui.label(
                            RichText::new("All files and folders in this directory are organized.")
                                .font(regular_font(13.0))
                                .color(p.text_secondary),
                        );
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (cat, count) in &self.scan.category_counts {
                                let (txt_col, fill_col, border_col) = p.category_style(cat);
                                Frame::new()
                                    .fill(fill_col)
                                    .stroke(Stroke::new(1.0_f32, border_col))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(11, 5))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{cat}  •  {count}"))
                                                .font(semibold_font(12.0))
                                                .color(txt_col),
                                        );
                                    });
                            }
                        });
                    }

                    ui.add_space(12.0);

                    ui.horizontal(|ui| {
                        let can_sort = !self.scan.moves.is_empty();
                        if primary_glass_cta(
                            ui,
                            &p,
                            "Clean & Sort Now",
                            Vec2::new(172.0, 38.0),
                            can_sort,
                        )
                        .clicked()
                        {
                            self.run_sort();
                        }

                        let can_undo = !self.last_moves.is_empty();
                        if glass_button(
                            ui,
                            &p,
                            "Undo Last Sort",
                            Vec2::new(134.0, 38.0),
                            can_undo,
                        )
                        .clicked()
                        {
                            self.run_undo();
                        }

                        if !self.log.is_empty()
                            && glass_button(ui, &p, "Back to Preview", Vec2::new(126.0, 38.0), true)
                                .clicked()
                        {
                            self.log.clear();
                        }
                    });
                });

                ui.add_space(12.0);

                // ── 4. PLANNED MOVES / ACTIVITY FEED GLASS CARD ────────────────────
                let remaining_h = ui.available_height().max(120.0);
                glass_card(ui, &p, |ui| {
                    ui.set_min_height((remaining_h - 34.0).max(80.0));

                    let showing_log = !self.log.is_empty();
                    ui.horizontal(|ui| {
                        let heading = if showing_log {
                            "RECENT ACTIVITY"
                        } else {
                            "PLANNED MOVES"
                        };
                        ui.label(
                            RichText::new(heading)
                                .font(semibold_font(11.0))
                                .color(p.text_muted),
                        );

                        let count = if showing_log {
                            self.log.len()
                        } else {
                            self.scan.moves.len()
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{count} item(s)"))
                                    .font(regular_font(11.5))
                                    .color(p.text_muted),
                            );
                        });
                    });

                    ui.add_space(8.0);

                    Frame::new()
                        .fill(p.well_fill)
                        .stroke(Stroke::new(1.0_f32, p.well_border))
                        .corner_radius(CornerRadius::same(11))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let scroll_h = ui.available_height().max(65.0);

                            egui::ScrollArea::vertical()
                                .max_height(scroll_h)
                                .auto_shrink([false; 2])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 4.0;

                                    if showing_log {
                                        for (idx, entry) in self.log.iter().enumerate() {
                                            let row_fill = if idx % 2 == 1 {
                                                p.row_alt_fill
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let tag_col = if entry.is_error {
                                                p.danger_text
                                            } else {
                                                p.success_text
                                            };
                                            render_move_row(
                                                ui,
                                                &p,
                                                row_fill,
                                                entry.tag,
                                                tag_col,
                                                &entry.source,
                                                &entry.target,
                                            );
                                        }
                                    } else if self.scan.moves.is_empty() {
                                        ui.add_space(18.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("Everything is neatly sorted")
                                                    .font(semibold_font(13.5))
                                                    .color(p.text_primary),
                                            );
                                            ui.label(
                                                RichText::new(
                                                    "Drop new files here or browse another folder to preview moves.",
                                                )
                                                .font(regular_font(12.0))
                                                .color(p.text_muted),
                                            );
                                        });
                                        ui.add_space(18.0);
                                    } else {
                                        for (idx, item) in self.scan.moves.iter().enumerate() {
                                            let name = item
                                                .from
                                                .file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("item");
                                            let rel = item
                                                .to
                                                .strip_prefix(&self.target_dir)
                                                .map(|path| path.display().to_string())
                                                .unwrap_or_else(|_| item.to.display().to_string());
                                            let (tag, tag_col) = if item.is_dir {
                                                ("DIR", p.category_style("Folders").0)
                                            } else {
                                                ("FILE", p.text_accent)
                                            };
                                            let row_fill = if idx % 2 == 1 {
                                                p.row_alt_fill
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            render_move_row(
                                                ui, &p, row_fill, tag, tag_col, name, &rel,
                                            );
                                        }
                                    }
                                });
                        });
                });
            });
    }
}

fn render_move_row(
    ui: &mut egui::Ui,
    p: &GlassPalette,
    row_fill: Color32,
    tag: &str,
    tag_color: Color32,
    source: &str,
    target: &str,
) {
    Frame::new()
        .fill(row_fill)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let [r, g, b, _] = tag_color.to_srgba_unmultiplied();
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(r, g, b, 26))
                    .stroke(Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(r, g, b, 90),
                    ))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(tag)
                                .font(semibold_font(10.0))
                                .color(tag_color),
                        );
                    });

                ui.label(
                    RichText::new(source)
                        .font(mono_font(12.0))
                        .color(p.text_primary),
                );

                if !target.is_empty() {
                    ui.label(
                        RichText::new("→")
                            .font(semibold_font(12.5))
                            .color(p.text_muted),
                    );
                    ui.label(
                        RichText::new(target)
                            .font(mono_font(12.0))
                            .color(p.text_accent),
                    );
                }
            });
        });
}
