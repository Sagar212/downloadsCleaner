use crate::config::{AppConfig, GlassTheme};
use crate::scanner::{
    analyze_deep_clean, calculate_sorted_folder_sizes, list_available_drives, reveal_in_explorer,
    scan_drives_for_videos, DeepCleanReport, DiskVideoReport, DriveInfo, FolderSizeReport,
    LiveScanProgress,
};
use crate::sorter::{
    execute_plan, format_bytes, scan_directory, undo_moves, ExecutedMove, ScanReport,
};
use crate::theme::{
    apply_egui_visuals, glass_button, glass_card, glass_toggle_switch, install_windows_fonts,
    mono_font, paint_bee_logo, paint_minimal_glass_backdrop, primary_glass_cta, regular_font,
    semibold_font, sun_moon_icon_toggle, GlassPalette,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Sort,
    Sizes,
    Clean,
    Videos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CleanSubView {
    Duplicates,
    Junk,
    EmptyDirs,
    LargeFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoSubView {
    Hotspots,
    Files,
}

#[derive(Clone)]
struct LogEntry {
    tag: &'static str,
    source: String,
    target: String,
    is_error: bool,
}

pub struct BeeCleanerApp {
    config: AppConfig,
    tab: ActiveTab,
    target_dir: PathBuf,
    using_default_folder: bool,

    // Tab 1: Sort
    scan: ScanReport,
    last_moves: Vec<ExecutedMove>,
    status: String,
    status_is_error: bool,
    log: Vec<LogEntry>,

    // Tab 2: Sorted Folder Sizes (on-demand + post-sort)
    sizes_report: Option<FolderSizeReport>,
    sizes_rx: Option<mpsc::Receiver<FolderSizeReport>>,

    // Tab 3: Deep Clean (Czkawka-inspired Duplicates / Temp / Empty / Big Files)
    clean_view: CleanSubView,
    deep_report: Option<DeepCleanReport>,
    deep_cancel: Option<Arc<AtomicBool>>,
    deep_rx: Option<mpsc::Receiver<DeepCleanReport>>,

    // Tab 4: Disk-Wide Video Finder (On-demand multi-drive parallel scan)
    drives: Vec<DriveInfo>,
    video_view: VideoSubView,
    video_filter: String,
    video_report: Option<DiskVideoReport>,
    video_progress: Option<Arc<LiveScanProgress>>,
    video_rx: Option<mpsc::Receiver<DiskVideoReport>>,

    applied_dwm_theme: Option<GlassTheme>,
}

impl BeeCleanerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_windows_fonts(&cc.egui_ctx);

        let config = AppConfig::load();
        apply_egui_visuals(&cc.egui_ctx, config.theme);
        let (target_dir, using_default_folder) = config.resolve_target_dir();

        let mut app = Self {
            config,
            tab: ActiveTab::Sort,
            target_dir,
            using_default_folder,
            scan: ScanReport::default(),
            last_moves: Vec::new(),
            status: "Ready".to_string(),
            status_is_error: false,
            log: Vec::new(),
            sizes_report: None,
            sizes_rx: None,
            clean_view: CleanSubView::Duplicates,
            deep_report: None,
            deep_cancel: None,
            deep_rx: None,
            drives: list_available_drives(),
            video_view: VideoSubView::Hotspots,
            video_filter: String::new(),
            video_report: None,
            video_progress: None,
            video_rx: None,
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
                    "Clean — 0 unsorted items".to_string()
                } else {
                    format!(
                        "{} files ({}) • {} folders",
                        report.file_count,
                        format_bytes(report.total_file_bytes),
                        report.folder_count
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

    fn trigger_size_calculation(&mut self) {
        if self.sizes_rx.is_some() {
            return;
        }
        let dir = self.target_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.sizes_rx = Some(rx);
        thread::spawn(move || {
            let report = calculate_sorted_folder_sizes(&dir);
            let _ = tx.send(report);
        });
    }

    fn trigger_deep_clean_scan(&mut self) {
        if self.deep_rx.is_some() {
            return;
        }
        let dir = self.target_dir.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        self.deep_cancel = Some(cancel);
        self.deep_rx = Some(rx);

        thread::spawn(move || {
            let report = analyze_deep_clean(&dir, &cancel_worker);
            let _ = tx.send(report);
        });
    }

    fn trigger_video_scan(&mut self, roots: Vec<PathBuf>) {
        if self.video_rx.is_some() || roots.is_empty() {
            return;
        }
        let progress = Arc::new(LiveScanProgress::default());
        let prog_worker = Arc::clone(&progress);
        let (tx, rx) = mpsc::channel();
        self.video_progress = Some(progress);
        self.video_rx = Some(rx);

        thread::spawn(move || {
            let report = scan_drives_for_videos(roots, prog_worker);
            let _ = tx.send(report);
        });
    }

    fn poll_background_jobs(&mut self, ctx: &egui::Context) {
        let mut active = false;

        if let Some(ref rx) = self.sizes_rx {
            if let Ok(rep) = rx.try_recv() {
                self.sizes_report = Some(rep);
                self.sizes_rx = None;
            } else {
                active = true;
            }
        }

        if let Some(ref rx) = self.deep_rx {
            if let Ok(rep) = rx.try_recv() {
                self.deep_report = Some(rep);
                self.deep_rx = None;
                self.deep_cancel = None;
            } else {
                active = true;
            }
        }

        if let Some(ref rx) = self.video_rx {
            if let Ok(rep) = rx.try_recv() {
                self.video_report = Some(rep);
                self.video_rx = None;
                self.video_progress = None;
            } else {
                active = true;
            }
        }

        if active {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    fn run_sort(&mut self) {
        if self.scan.moves.is_empty() {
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
                tag: "DONE",
                source: src,
                target: rel_dst,
                is_error: false,
            });
        }
        for e in &result.errors {
            self.log.push(LogEntry {
                tag: "ERR",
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
            format!("Sorted {moved_count} items")
        } else {
            format!("Sorted {moved_count} items ({err_count} errors)")
        };
        self.refresh_scan_keep_status();
        self.trigger_size_calculation();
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
            source: format!("Restored {restored} items"),
            target: String::new(),
            is_error: false,
        });
        for e in &errors {
            self.log.push(LogEntry {
                tag: "ERR",
                source: e.clone(),
                target: String::new(),
                is_error: true,
            });
        }
        self.status_is_error = !errors.is_empty();
        self.status = format!("Restored {restored} items");
        self.refresh_scan_keep_status();
        self.trigger_size_calculation();
    }
}

impl eframe::App for BeeCleanerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_dwm_theme != Some(self.config.theme) {
            self.applied_dwm_theme = Some(self.config.theme);
            apply_egui_visuals(ctx, self.config.theme);
            crate::glass::apply_windows_glass(self.config.theme);
        }

        self.poll_background_jobs(ctx);
        let p = GlassPalette::for_theme(self.config.theme);

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(18, 16)),
            )
            .show(ctx, |ui| {
                paint_minimal_glass_backdrop(ui, ctx.screen_rect(), &p);

                // ── MINIMAL HEADER: Brand + Pill Nav + Icon-Only Sun/Moon Symbol ──
                ui.horizontal(|ui| {
                    paint_bee_logo(ui, 34.0, &p);
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("BeeCleaner")
                            .font(semibold_font(19.0))
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .font(mono_font(11.0))
                            .color(p.text_muted),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Pure Sun / Night symbol toggle — ZERO labels!
                        let mut theme_choice = self.config.theme;
                        if sun_moon_icon_toggle(ui, &p, &mut theme_choice) {
                            self.config.theme = theme_choice;
                            let _ = self.config.save();
                            self.applied_dwm_theme = None;
                        }

                        ui.add_space(8.0);
                        self.render_nav_pills(ui, &p);
                    });
                });

                ui.add_space(12.0);

                // Shared minimal Target Folder bar on Sort / Sizes / Clean tabs
                if self.tab != ActiveTab::Videos {
                    self.render_target_bar(ui, &p);
                    ui.add_space(10.0);
                }

                match self.tab {
                    ActiveTab::Sort => self.render_sort_tab(ui, &p),
                    ActiveTab::Sizes => self.render_sizes_tab(ui, &p),
                    ActiveTab::Clean => self.render_clean_tab(ui, &p),
                    ActiveTab::Videos => self.render_videos_tab(ui, &p),
                }
            });
    }
}

impl BeeCleanerApp {
    fn render_nav_pills(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        Frame::new()
            .fill(p.well_fill)
            .stroke(Stroke::new(1.0_f32, p.well_border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                for (tab, title) in [
                    (ActiveTab::Videos, "Videos"),
                    (ActiveTab::Clean, "Clean"),
                    (ActiveTab::Sizes, "Sizes"),
                    (ActiveTab::Sort, "Sort"),
                ] {
                    let selected = self.tab == tab;
                    let font = semibold_font(12.0);
                    let galley =
                        ui.painter()
                            .layout_no_wrap(title.to_owned(), font.clone(), p.text_primary);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(galley.size().x + 20.0, 26.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() && !selected {
                        self.tab = tab;
                        if tab == ActiveTab::Sizes && self.sizes_report.is_none() {
                            self.trigger_size_calculation();
                        }
                    }

                    if selected {
                        ui.painter().rect(
                            rect,
                            CornerRadius::same(7),
                            p.accent_soft_fill,
                            Stroke::new(1.0_f32, p.accent_border),
                            egui::StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(7), p.btn_hover_fill);
                    }

                    let col = if selected { p.accent } else { p.text_muted };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        title,
                        font,
                        col,
                    );
                }
            });
    }

    fn render_target_bar(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        glass_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let badge = if self.using_default_folder {
                    "Default"
                } else {
                    "Auto"
                };
                Frame::new()
                    .fill(p.accent_soft_fill)
                    .stroke(Stroke::new(1.0_f32, p.accent_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(badge)
                                .font(semibold_font(11.0))
                                .color(p.accent),
                        );
                    });

                Frame::new()
                    .fill(p.well_fill)
                    .stroke(Stroke::new(1.0_f32, p.well_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        let w = (ui.available_width() - 250.0).max(140.0);
                        ui.set_width(w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(self.target_dir.display().to_string())
                                    .font(mono_font(12.0))
                                    .color(p.text_primary),
                            )
                            .truncate(),
                        );
                    });

                if glass_button(ui, p, "Browse", Vec2::new(72.0, 31.0), true).clicked() {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_directory(&self.target_dir)
                        .pick_folder()
                    {
                        self.target_dir = folder;
                        self.using_default_folder = false;
                        self.sizes_report = None;
                        self.deep_report = None;
                        self.refresh_scan();
                        if self.tab == ActiveTab::Sizes {
                            self.trigger_size_calculation();
                        }
                    }
                }

                if glass_button(ui, p, "Pin", Vec2::new(50.0, 31.0), true)
                    .on_hover_text("Save as default folder")
                    .clicked()
                {
                    self.config.default_folder = Some(self.target_dir.clone());
                    self.using_default_folder = true;
                    let _ = self.config.save();
                    self.status = "Pinned default folder".to_string();
                }

                if glass_button(ui, p, "Auto", Vec2::new(54.0, 31.0), true)
                    .on_hover_text("Reset to folder where BeeCleaner.exe is kept")
                    .clicked()
                {
                    self.config.default_folder = None;
                    let _ = self.config.save();
                    let (dir, is_def) = self.config.resolve_target_dir();
                    self.target_dir = dir;
                    self.using_default_folder = is_def;
                    self.sizes_report = None;
                    self.deep_report = None;
                    self.refresh_scan();
                }
            });
        });
    }

    fn render_sort_tab(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        glass_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let mut changed = false;
                if glass_toggle_switch(
                    ui,
                    p,
                    &mut self.config.group_by_extension_subfolder,
                    "Category\\ext\\",
                ) {
                    changed = true;
                }
                ui.add_space(10.0);
                if glass_toggle_switch(ui, p, &mut self.config.organize_subfolders, "Subfolders") {
                    changed = true;
                }
                if changed {
                    let _ = self.config.save();
                    self.refresh_scan();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let col = if self.status_is_error {
                        p.danger_text
                    } else if self.scan.moves.is_empty() {
                        p.success_text
                    } else {
                        p.text_secondary
                    };
                    ui.label(
                        RichText::new(&self.status)
                            .font(semibold_font(12.0))
                            .color(col),
                    );
                });
            });

            if !self.scan.category_counts.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (cat, count) in &self.scan.category_counts {
                        let bytes = self.scan.category_bytes.get(cat).copied().unwrap_or(0);
                        let label = if bytes > 0 {
                            format!("{cat} {count} ({})", format_bytes(bytes))
                        } else {
                            format!("{cat} {count}")
                        };
                        Frame::new()
                            .fill(p.well_fill)
                            .stroke(Stroke::new(1.0_f32, p.card_border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(9, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(label)
                                        .font(semibold_font(11.5))
                                        .color(p.text_primary),
                                );
                            });
                    }
                });
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let can_sort = !self.scan.moves.is_empty();
                if primary_glass_cta(ui, p, "Clean & Sort", Vec2::new(142.0, 35.0), can_sort)
                    .clicked()
                {
                    self.run_sort();
                }

                if glass_button(
                    ui,
                    p,
                    "Undo",
                    Vec2::new(78.0, 35.0),
                    !self.last_moves.is_empty(),
                )
                .clicked()
                {
                    self.run_undo();
                }

                if glass_button(ui, p, "Refresh", Vec2::new(82.0, 35.0), true).clicked() {
                    self.refresh_scan();
                }

                if !self.log.is_empty()
                    && glass_button(ui, p, "Preview", Vec2::new(82.0, 35.0), true).clicked()
                {
                    self.log.clear();
                }
            });
        });

        ui.add_space(10.0);

        let rem = ui.available_height().max(110.0);
        glass_card(ui, p, |ui| {
            ui.set_min_height((rem - 28.0).max(75.0));
            Frame::new()
                .fill(p.well_fill)
                .stroke(Stroke::new(1.0_f32, p.well_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let h = ui.available_height().max(60.0);
                    egui::ScrollArea::vertical()
                        .max_height(h)
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            if !self.log.is_empty() {
                                for (i, entry) in self.log.iter().enumerate() {
                                    let bg = if i % 2 == 1 {
                                        p.row_alt_fill
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let col = if entry.is_error {
                                        p.danger_text
                                    } else {
                                        p.success_text
                                    };
                                    render_row(
                                        ui,
                                        p,
                                        bg,
                                        entry.tag,
                                        col,
                                        &entry.source,
                                        &entry.target,
                                    );
                                }
                            } else if self.scan.moves.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("Everything sorted")
                                            .font(semibold_font(13.0))
                                            .color(p.text_secondary),
                                    );
                                });
                            } else {
                                for (i, item) in self.scan.moves.iter().enumerate() {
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
                                    let tag = if item.is_dir {
                                        "DIR".to_string()
                                    } else {
                                        format_bytes(item.size_bytes)
                                    };
                                    let bg = if i % 2 == 1 {
                                        p.row_alt_fill
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    render_row(ui, p, bg, &tag, p.accent, name, &rel);
                                }
                            }
                        });
                });
        });
    }

    // ── TAB 2: SORTED CATEGORY FOLDER SIZES ────────────────────────────────────
    fn render_sizes_tab(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        let rem = ui.available_height().max(160.0);
        glass_card(ui, p, |ui| {
            ui.set_min_height((rem - 28.0).max(120.0));
            let busy = self.sizes_rx.is_some();

            ui.horizontal(|ui| {
                if primary_glass_cta(
                    ui,
                    p,
                    if busy { "Calculating..." } else { "Calculate Sizes" },
                    Vec2::new(146.0, 34.0),
                    !busy,
                )
                .clicked()
                {
                    self.trigger_size_calculation();
                }

                if let Some(ref rep) = self.sizes_report {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Total: {}  •  {} files  ({} ms)",
                            format_bytes(rep.total_sorted_bytes),
                            rep.total_sorted_files,
                            rep.elapsed_ms
                        ))
                        .font(semibold_font(12.5))
                        .color(p.text_primary),
                    );
                }
            });

            ui.add_space(10.0);

            if let Some(ref rep) = self.sizes_report {
                if rep.categories.is_empty() {
                    ui.label(
                        RichText::new("No sorted category folders found in this directory yet.")
                            .font(regular_font(12.5))
                            .color(p.text_muted),
                    );
                } else {
                    let max_bytes = rep
                        .categories
                        .first()
                        .map(|c| c.bytes.max(1))
                        .unwrap_or(1);

                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for stat in &rep.categories {
                                Frame::new()
                                    .fill(p.well_fill)
                                    .stroke(Stroke::new(1.0_f32, p.well_border))
                                    .corner_radius(CornerRadius::same(9))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&stat.category)
                                                    .font(semibold_font(13.0))
                                                    .color(p.text_primary),
                                            );
                                            ui.label(
                                                RichText::new(format!("{} files", stat.files))
                                                    .font(regular_font(11.5))
                                                    .color(p.text_muted),
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if glass_button(
                                                        ui,
                                                        p,
                                                        "Open",
                                                        Vec2::new(56.0, 26.0),
                                                        true,
                                                    )
                                                    .clicked()
                                                    {
                                                        reveal_in_explorer(&stat.path);
                                                    }
                                                    ui.add_space(6.0);
                                                    ui.label(
                                                        RichText::new(format_bytes(stat.bytes))
                                                            .font(mono_font(12.5))
                                                            .color(p.accent),
                                                    );
                                                },
                                            );
                                        });

                                        // Minimal proportional size bar
                                        let frac =
                                            (stat.bytes as f32 / max_bytes as f32).clamp(0.015, 1.0);
                                        let (bar_bg, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), 5.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            bar_bg,
                                            CornerRadius::same(3),
                                            p.card_border,
                                        );
                                        let mut fill_rect = bar_bg;
                                        fill_rect.set_width(bar_bg.width() * frac);
                                        ui.painter().rect_filled(
                                            fill_rect,
                                            CornerRadius::same(3),
                                            p.cta_fill,
                                        );
                                    });
                            }
                        });
                }
            } else if !busy {
                ui.label(
                    RichText::new("Click Calculate Sizes to measure sorted category folders.")
                        .font(regular_font(12.5))
                        .color(p.text_muted),
                );
            }
        });
    }

    // ── TAB 3: DEEP FOLDER CLEANER (Duplicates, Temp/Junk, Empty, Largest) ─────
    fn render_clean_tab(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        let rem = ui.available_height().max(160.0);
        glass_card(ui, p, |ui| {
            ui.set_min_height((rem - 28.0).max(120.0));
            let busy = self.deep_rx.is_some();

            ui.horizontal(|ui| {
                if primary_glass_cta(
                    ui,
                    p,
                    if busy { "Scanning..." } else { "Scan Folder" },
                    Vec2::new(130.0, 34.0),
                    !busy,
                )
                .clicked()
                {
                    self.trigger_deep_clean_scan();
                }

                if busy {
                    if let Some(ref cancel) = self.deep_cancel {
                        if glass_button(ui, p, "Stop", Vec2::new(68.0, 34.0), true).clicked() {
                            cancel.store(true, Ordering::Relaxed);
                        }
                    }
                }

                if let Some(ref rep) = self.deep_report {
                    ui.add_space(6.0);
                    for (sub, title) in [
                        (
                            CleanSubView::Duplicates,
                            format!(
                                "Duplicates ({})",
                                format_bytes(rep.duplicate_wasted_bytes)
                            ),
                        ),
                        (
                            CleanSubView::Junk,
                            format!("Temp/Junk ({})", rep.junk_files.len()),
                        ),
                        (
                            CleanSubView::EmptyDirs,
                            format!("Empty ({})", rep.empty_dirs.len()),
                        ),
                        (CleanSubView::LargeFiles, "Largest".to_string()),
                    ] {
                        let active = self.clean_view == sub;
                        if active {
                            let _ = primary_glass_cta(ui, p, &title, Vec2::new(92.0, 31.0), true);
                        } else if glass_button(ui, p, &title, Vec2::new(92.0, 31.0), true).clicked()
                        {
                            self.clean_view = sub;
                        }
                    }
                }
            });

            ui.add_space(10.0);

            let mut trigger_rescan = false;
            if let Some(ref rep) = self.deep_report {
                ui.label(
                    RichText::new(format!(
                        "Scanned {} files in {} ms",
                        rep.scanned_files, rep.elapsed_ms
                    ))
                    .font(mono_font(11.0))
                    .color(p.text_muted),
                );
                ui.add_space(4.0);
                match self.clean_view {
                    CleanSubView::Duplicates => {
                        if !rep.duplicate_groups.is_empty()
                            && glass_button(
                                ui,
                                p,
                                &format!(
                                    "Delete Extra Copies ({})",
                                    format_bytes(rep.duplicate_wasted_bytes)
                                ),
                                Vec2::new(200.0, 31.0),
                                true,
                            )
                            .clicked()
                        {
                            for g in &rep.duplicate_groups {
                                for dup in &g.duplicates {
                                    let _ = fs::remove_file(dup);
                                }
                            }
                            trigger_rescan = true;
                        }
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                if rep.duplicate_groups.is_empty() {
                                    ui.label(
                                        RichText::new("No duplicate files detected.")
                                            .color(p.text_muted),
                                    );
                                }
                                for g in &rep.duplicate_groups {
                                    Frame::new()
                                        .fill(p.well_fill)
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Keep: {}  ({})",
                                                    g.original.display(),
                                                    format_bytes(g.size_bytes)
                                                ))
                                                .font(mono_font(11.5))
                                                .color(p.success_text),
                                            );
                                            for d in &g.duplicates {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Copy: {}",
                                                        d.display()
                                                    ))
                                                    .font(mono_font(11.5))
                                                    .color(p.text_secondary),
                                                );
                                            }
                                        });
                                }
                            });
                    }
                    CleanSubView::Junk => {
                        if !rep.junk_files.is_empty()
                            && glass_button(
                                ui,
                                p,
                                &format!(
                                    "Clean All Temp/Junk ({})",
                                    format_bytes(rep.junk_bytes)
                                ),
                                Vec2::new(190.0, 31.0),
                                true,
                            )
                            .clicked()
                        {
                            for j in &rep.junk_files {
                                let _ = fs::remove_file(&j.path);
                            }
                            trigger_rescan = true;
                        }
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                if rep.junk_files.is_empty() {
                                    ui.label(
                                        RichText::new("No temporary or broken 0-byte files.")
                                            .color(p.text_muted),
                                    );
                                }
                                for (i, j) in rep.junk_files.iter().enumerate() {
                                    let bg = if i % 2 == 1 {
                                        p.row_alt_fill
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    render_row(
                                        ui,
                                        p,
                                        bg,
                                        &format_bytes(j.size_bytes),
                                        p.accent,
                                        &j.path.display().to_string(),
                                        "",
                                    );
                                }
                            });
                    }
                    CleanSubView::EmptyDirs => {
                        if !rep.empty_dirs.is_empty()
                            && glass_button(
                                ui,
                                p,
                                &format!("Remove {} Empty Folders", rep.empty_dirs.len()),
                                Vec2::new(190.0, 31.0),
                                true,
                            )
                            .clicked()
                        {
                            for d in &rep.empty_dirs {
                                let _ = fs::remove_dir_all(d);
                            }
                            trigger_rescan = true;
                        }
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                if rep.empty_dirs.is_empty() {
                                    ui.label(
                                        RichText::new("No empty folders found.")
                                            .color(p.text_muted),
                                    );
                                }
                                for (i, d) in rep.empty_dirs.iter().enumerate() {
                                    let bg = if i % 2 == 1 {
                                        p.row_alt_fill
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    render_row(
                                        ui,
                                        p,
                                        bg,
                                        "EMPTY",
                                        p.text_muted,
                                        &d.display().to_string(),
                                        "",
                                    );
                                }
                            });
                    }
                    CleanSubView::LargeFiles => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                for f in &rep.largest_files {
                                    ui.horizontal(|ui| {
                                        if glass_button(ui, p, "Show", Vec2::new(52.0, 25.0), true)
                                            .clicked()
                                        {
                                            reveal_in_explorer(&f.path);
                                        }
                                        ui.label(
                                            RichText::new(format_bytes(f.size_bytes))
                                                .font(mono_font(12.0))
                                                .color(p.accent),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(f.path.display().to_string())
                                                    .font(mono_font(11.5))
                                                    .color(p.text_primary),
                                            )
                                            .truncate(),
                                        );
                                    });
                                }
                            });
                    }
                }
            } else if !busy {
                ui.label(
                    RichText::new(
                        "Scan for exact duplicate files (3-stage hash), leftover .tmp/.crdownload junk, empty folders, and largest space hogs.",
                    )
                    .font(regular_font(12.5))
                    .color(p.text_muted),
                );
            }

            if trigger_rescan {
                self.trigger_deep_clean_scan();
            }
        });
    }

    // ── TAB 4: DISK-WIDE VIDEO LOCATOR (On-Demand Parallel Multi-Drive Scan) ───
    fn render_videos_tab(&mut self, ui: &mut egui::Ui, p: &GlassPalette) {
        let busy = self.video_rx.is_some();

        glass_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                let all_roots: Vec<PathBuf> = self.drives.iter().map(|d| d.root.clone()).collect();
                if primary_glass_cta(
                    ui,
                    p,
                    if busy { "Scanning..." } else { "Scan All Drives" },
                    Vec2::new(140.0, 34.0),
                    !busy,
                )
                .clicked()
                {
                    self.trigger_video_scan(all_roots);
                }

                for d in self.drives.clone() {
                    let lbl = format!(
                        "{} ({} free)",
                        d.label,
                        format_bytes(d.free_bytes)
                    );
                    if glass_button(ui, p, &lbl, Vec2::new(108.0, 34.0), !busy)
                        .on_hover_text(format!(
                            "Scan {} for videos (Capacity: {})",
                            d.label,
                            format_bytes(d.total_bytes)
                        ))
                        .clicked()
                    {
                        self.trigger_video_scan(vec![d.root]);
                    }
                }

                if busy {
                    if let Some(ref prog) = self.video_progress {
                        if glass_button(ui, p, "Stop", Vec2::new(66.0, 34.0), true).clicked() {
                            prog.cancel.store(true, Ordering::Relaxed);
                        }
                        let scanned = prog.scanned_files.load(Ordering::Relaxed);
                        let vids = prog.found_videos.load(Ordering::Relaxed);
                        let vbytes = prog.found_video_bytes.load(Ordering::Relaxed);
                        ui.label(
                            RichText::new(format!(
                                "{scanned} files  •  {vids} videos ({})",
                                format_bytes(vbytes)
                            ))
                            .font(mono_font(11.5))
                            .color(p.accent),
                        );
                    }
                }
            });

            if let Some(ref rep) = self.video_report {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Total: {} ({} videos • {} files scanned in {:.2}s)",
                            format_bytes(rep.total_video_bytes),
                            rep.total_videos,
                            rep.scanned_files,
                            rep.elapsed_ms as f64 / 1000.0
                        ))
                        .font(semibold_font(12.0))
                        .color(p.text_primary),
                    );

                    for ds in &rep.per_drive {
                        Frame::new()
                            .fill(p.accent_soft_fill)
                            .stroke(Stroke::new(1.0_f32, p.accent_border))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} {} ({})",
                                        ds.drive,
                                        format_bytes(ds.total_bytes),
                                        ds.video_count
                                    ))
                                    .font(semibold_font(11.5))
                                    .color(p.accent),
                                );
                            });
                    }
                });
            }
        });

        ui.add_space(10.0);

        let rem = ui.available_height().max(130.0);
        glass_card(ui, p, |ui| {
            ui.set_min_height((rem - 28.0).max(90.0));

            if let Some(ref rep) = self.video_report {
                ui.horizontal(|ui| {
                    for (sub, lbl) in [
                        (
                            VideoSubView::Hotspots,
                            format!("Storage Folders ({})", rep.hotspots.len()),
                        ),
                        (
                            VideoSubView::Files,
                            format!("Largest Videos ({})", rep.videos.len()),
                        ),
                    ] {
                        if self.video_view == sub {
                            let _ = primary_glass_cta(ui, p, &lbl, Vec2::new(146.0, 30.0), true);
                        } else if glass_button(ui, p, &lbl, Vec2::new(146.0, 30.0), true).clicked()
                        {
                            self.video_view = sub;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.video_filter)
                                .hint_text("Filter path...")
                                .desired_width(180.0),
                        );
                    });
                });

                ui.add_space(8.0);
                let needle = self.video_filter.trim().to_ascii_lowercase();

                Frame::new()
                    .fill(p.well_fill)
                    .stroke(Stroke::new(1.0_f32, p.well_border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let h = ui.available_height().max(60.0);
                        egui::ScrollArea::vertical()
                            .max_height(h)
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                match self.video_view {
                                    VideoSubView::Hotspots => {
                                        for spot in &rep.hotspots {
                                            let path_str = spot.folder.display().to_string();
                                            if !needle.is_empty()
                                                && !path_str.to_ascii_lowercase().contains(&needle)
                                            {
                                                continue;
                                            }
                                            ui.horizontal(|ui| {
                                                if glass_button(
                                                    ui,
                                                    p,
                                                    "Open",
                                                    Vec2::new(54.0, 26.0),
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    reveal_in_explorer(&spot.folder);
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:>9}",
                                                        format_bytes(spot.total_bytes)
                                                    ))
                                                    .font(mono_font(12.0))
                                                    .color(p.accent),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "[{}] ({} videos)",
                                                        spot.drive, spot.video_count
                                                    ))
                                                    .font(regular_font(11.5))
                                                    .color(p.text_muted),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(path_str)
                                                            .font(mono_font(11.5))
                                                            .color(p.text_primary),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                        }
                                    }
                                    VideoSubView::Files => {
                                        for v in &rep.videos {
                                            let path_str = v.path.display().to_string();
                                            if !needle.is_empty()
                                                && !path_str.to_ascii_lowercase().contains(&needle)
                                            {
                                                continue;
                                            }
                                            ui.horizontal(|ui| {
                                                if glass_button(
                                                    ui,
                                                    p,
                                                    "Show",
                                                    Vec2::new(54.0, 26.0),
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    reveal_in_explorer(&v.path);
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:>9}",
                                                        format_bytes(v.size_bytes)
                                                    ))
                                                    .font(mono_font(12.0))
                                                    .color(p.accent),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(path_str)
                                                            .font(mono_font(11.5))
                                                            .color(p.text_primary),
                                                    )
                                                    .truncate(),
                                                );
                                            });
                                        }
                                    }
                                }
                            });
                    });
            } else if !busy {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("On-Demand Disk Video Locator")
                            .font(semibold_font(13.5))
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new(
                            "Click a drive above or Scan All Drives to calculate where video files are stored and their exact sizes.",
                        )
                        .font(regular_font(12.0))
                        .color(p.text_muted),
                    );
                });
            }
        });
    }
}

fn render_row(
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
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{tag:>8}"))
                        .font(mono_font(11.0))
                        .color(tag_color),
                );
                ui.label(
                    RichText::new(source)
                        .font(mono_font(12.0))
                        .color(p.text_primary),
                );
                if !target.is_empty() {
                    ui.label(
                        RichText::new("→")
                            .font(regular_font(12.0))
                            .color(p.text_muted),
                    );
                    ui.label(
                        RichText::new(target)
                            .font(mono_font(12.0))
                            .color(p.text_secondary),
                    );
                }
            });
        });
}
