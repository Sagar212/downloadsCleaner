use crate::config::{AppConfig, GlassTheme};
use crate::scanner::{
    analyze_deep_clean, calculate_sorted_folder_sizes, delete_paths_batch, enumerate_system_drives,
    reveal_in_explorer, scan_drives_for_videos, CategorySizeStat, DeepCleanReport, DiskVideoReport,
    DriveInfo, FolderSizeReport, LiveScanProgress,
};
use crate::sorter::{
    execute_plan, format_bytes, scan_directory, undo_moves, ExecutedMove, RunResult, ScanReport,
};
use crate::theme::{
    acrylic_panel, apply_egui_visuals, bold_font, fluent_button, fluent_nav_item, fluent_pill_tab,
    fluent_quick_action_card, fluent_toggle_switch, frosted_card, install_windows_fonts,
    mono_font, paint_bee_logo, paint_fluent_icon, paint_fluent_meter, paint_mica_canvas,
    primary_fluent_cta, regular_font, render_live_scan_banner, semibold_font, solid_table_frame,
    sun_moon_icon_toggle, FluentIcon, FluentPalette,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Dashboard,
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
enum SizesScope {
    AllFolders,
    SortedCategories,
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

enum SortAsyncOp {
    Executed(RunResult),
    Undone(usize, Vec<String>),
}

pub struct BeeCleanerApp {
    config: AppConfig,
    view: ActiveView,
    target_dir: PathBuf,
    using_default_folder: bool,

    // Async System Drives Snapshot (for Dashboard & Videos)
    drives: Vec<DriveInfo>,
    drives_rx: Option<mpsc::Receiver<Vec<DriveInfo>>>,

    // Async Folder Sorter
    scan: ScanReport,
    sort_scan_rx: Option<mpsc::Receiver<Result<ScanReport, String>>>,
    sort_op_rx: Option<mpsc::Receiver<SortAsyncOp>>,
    last_moves: Vec<ExecutedMove>,
    status: String,
    status_is_error: bool,
    log: Vec<LogEntry>,

    // Async Folder Sizes
    sizes_scope: SizesScope,
    sizes_report: Option<FolderSizeReport>,
    sizes_rx: Option<mpsc::Receiver<FolderSizeReport>>,

    // Async Deep Clean (3-Stage Parallel BLAKE3)
    clean_view: CleanSubView,
    deep_report: Option<DeepCleanReport>,
    deep_progress: Option<Arc<LiveScanProgress>>,
    deep_rx: Option<mpsc::Receiver<DeepCleanReport>>,
    cleanup_rx: Option<mpsc::Receiver<(usize, Vec<String>)>>,
    clean_notice: Option<(String, bool)>,

    // Async Multi-Drive Video Locator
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
            view: ActiveView::Dashboard,
            target_dir,
            using_default_folder,
            drives: Vec::new(),
            drives_rx: None,
            scan: ScanReport::default(),
            sort_scan_rx: None,
            sort_op_rx: None,
            last_moves: Vec::new(),
            status: "Scanning folder...".to_string(),
            status_is_error: false,
            log: Vec::new(),
            sizes_scope: SizesScope::AllFolders,
            sizes_report: None,
            sizes_rx: None,
            clean_view: CleanSubView::Duplicates,
            deep_report: None,
            deep_progress: None,
            deep_rx: None,
            cleanup_rx: None,
            clean_notice: None,
            video_view: VideoSubView::Hotspots,
            video_filter: String::new(),
            video_report: None,
            video_progress: None,
            video_rx: None,
            applied_dwm_theme: None,
        };

        // Non-blocking startup snapshots: zero filesystem calls on UI thread
        app.trigger_drives_refresh();
        app.trigger_sort_scan(true);
        app.trigger_size_calculation();
        app
    }

    // ── ASYNC BACKGROUND DISPATCHERS (Zero UI-Thread Filesystem Operations) ────

    fn trigger_drives_refresh(&mut self) {
        if self.drives_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.drives_rx = Some(rx);
        thread::spawn(move || {
            let drives = enumerate_system_drives();
            let _ = tx.send(drives);
        });
    }

    fn trigger_sort_scan(&mut self, clear_log: bool) {
        if clear_log {
            self.log.clear();
        }
        let dir = self.target_dir.clone();
        let by_ext = self.config.group_by_extension_subfolder;
        let org_sub = self.config.organize_subfolders;
        let (tx, rx) = mpsc::channel();
        self.sort_scan_rx = Some(rx);
        thread::spawn(move || {
            let res = scan_directory(&dir, by_ext, org_sub);
            let _ = tx.send(res);
        });
    }

    fn trigger_sort_execute(&mut self) {
        if self.scan.moves.is_empty() || self.sort_op_rx.is_some() {
            return;
        }
        let moves = self.scan.moves.clone();
        let (tx, rx) = mpsc::channel();
        self.sort_op_rx = Some(rx);
        self.status = "Sorting items...".to_string();
        thread::spawn(move || {
            let res = execute_plan(&moves);
            let _ = tx.send(SortAsyncOp::Executed(res));
        });
    }

    fn trigger_sort_undo(&mut self) {
        if self.last_moves.is_empty() || self.sort_op_rx.is_some() {
            return;
        }
        let moves = std::mem::take(&mut self.last_moves);
        let (tx, rx) = mpsc::channel();
        self.sort_op_rx = Some(rx);
        self.status = "Restoring items...".to_string();
        thread::spawn(move || {
            let (restored, errors) = undo_moves(&moves);
            let _ = tx.send(SortAsyncOp::Undone(restored, errors));
        });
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
        let progress = Arc::new(LiveScanProgress::default());
        let prog_worker = Arc::clone(&progress);
        let (tx, rx) = mpsc::channel();
        self.deep_progress = Some(progress);
        self.deep_rx = Some(rx);
        self.clean_notice = None;

        thread::spawn(move || {
            let report = analyze_deep_clean(&dir, &prog_worker);
            let _ = tx.send(report);
        });
    }

    fn trigger_batch_cleanup(&mut self, files: Vec<PathBuf>, dirs: Vec<PathBuf>) {
        if self.cleanup_rx.is_some() || (files.is_empty() && dirs.is_empty()) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.cleanup_rx = Some(rx);
        thread::spawn(move || {
            let outcome = delete_paths_batch(files, dirs);
            let _ = tx.send(outcome);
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

    fn set_target_directory(&mut self, folder: PathBuf, is_default: bool) {
        self.target_dir = folder;
        self.using_default_folder = is_default;
        self.sizes_report = None;
        self.deep_report = None;
        self.clean_notice = None;
        self.trigger_sort_scan(true);
        self.trigger_size_calculation();
    }

    fn poll_background_jobs(&mut self, ctx: &egui::Context) {
        let mut active = false;

        if let Some(ref rx) = self.drives_rx {
            if let Ok(drives) = rx.try_recv() {
                self.drives = drives;
                self.drives_rx = None;
            } else {
                active = true;
            }
        }

        if let Some(ref rx) = self.sort_scan_rx {
            if let Ok(res) = rx.try_recv() {
                self.sort_scan_rx = None;
                match res {
                    Ok(report) => {
                        let total = report.file_count + report.folder_count;
                        if self.log.is_empty() {
                            self.status_is_error = false;
                            self.status = if total == 0 {
                                "Clean — 0 unsorted items".to_string()
                            } else {
                                format!(
                                    "{} files ({}) • {} folders ready",
                                    report.file_count,
                                    format_bytes(report.total_file_bytes),
                                    report.folder_count
                                )
                            };
                        }
                        self.scan = report;
                    }
                    Err(err) => {
                        self.status_is_error = true;
                        self.status = err;
                        self.scan = ScanReport::default();
                    }
                }
            } else {
                active = true;
            }
        }

        if let Some(ref rx) = self.sort_op_rx {
            if let Ok(op) = rx.try_recv() {
                self.sort_op_rx = None;
                match op {
                    SortAsyncOp::Executed(result) => {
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
                            format!("Sorted {moved_count} items")
                        } else {
                            format!("Sorted {moved_count} items ({err_count} errors)")
                        };
                        self.trigger_sort_scan(false);
                        self.trigger_size_calculation();
                    }
                    SortAsyncOp::Undone(restored, errors) => {
                        self.log.clear();
                        self.log.push(LogEntry {
                            tag: "UNDO",
                            source: format!("Restored {restored} items to root"),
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
                        self.status = format!("Restored {restored} items");
                        self.trigger_sort_scan(false);
                        self.trigger_size_calculation();
                    }
                }
            } else {
                active = true;
            }
        }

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
                self.deep_progress = None;
            } else {
                active = true;
            }
        }

        if let Some(ref rx) = self.cleanup_rx {
            if let Ok((removed, errors)) = rx.try_recv() {
                self.cleanup_rx = None;
                let msg = if errors.is_empty() {
                    format!("Cleaned {removed} items")
                } else {
                    format!("Cleaned {removed} items ({} errors)", errors.len())
                };
                self.clean_notice = Some((msg, !errors.is_empty()));
                self.trigger_deep_clean_scan();
                self.trigger_size_calculation();
                self.trigger_drives_refresh();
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
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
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
            crate::glass::apply_windows_mica(self.config.theme);
        }

        self.poll_background_jobs(ctx);
        let p = FluentPalette::for_theme(self.config.theme);

        // Layer 1: Mica Main Window Canvas
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                paint_mica_canvas(ui, ctx.screen_rect(), &p);
            });

        // Layer 2: Acrylic Left Navigation Sidebar (PowerToys / Win11 Fluent Shell)
        egui::SidePanel::left("fluent_sidebar")
            .resizable(false)
            .exact_width(204.0)
            .frame(
                Frame::new()
                    .fill(p.acrylic_fill)
                    .stroke(Stroke::new(1.0_f32, p.divider))
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui, &p);
            });

        // Main Workspace Content Area
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                if matches!(
                    self.view,
                    ActiveView::Sort | ActiveView::Sizes | ActiveView::Clean
                ) {
                    self.render_target_command_bar(ui, &p);
                    ui.add_space(12.0);
                }

                match self.view {
                    ActiveView::Dashboard => self.render_dashboard_view(ui, &p),
                    ActiveView::Sort => self.render_sort_view(ui, &p),
                    ActiveView::Sizes => self.render_sizes_view(ui, &p),
                    ActiveView::Clean => self.render_clean_view(ui, &p),
                    ActiveView::Videos => self.render_videos_view(ui, &p),
                }
            });
    }
}

impl BeeCleanerApp {
    fn render_sidebar(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        // Brand Header + Minimal Icon-Only Sun/Moon Toggle
        ui.horizontal(|ui| {
            paint_bee_logo(ui, 32.0, p);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new("BeeCleaner")
                        .font(semibold_font(15.5))
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .font(mono_font(10.5))
                        .color(p.text_muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut theme_choice = self.config.theme;
                if sun_moon_icon_toggle(ui, p, &mut theme_choice) {
                    self.config.theme = theme_choice;
                    let _ = self.config.save();
                    self.applied_dwm_theme = None;
                }
            });
        });

        ui.add_space(16.0);
        ui.spacing_mut().item_spacing.y = 4.0;

        let unsorted_total = self.scan.file_count + self.scan.folder_count;
        let sort_badge = if unsorted_total > 0 {
            Some(unsorted_total.to_string())
        } else {
            None
        };
        let clean_badge = self.deep_report.as_ref().and_then(|r| {
            let bytes = r.potential_cleanup_bytes();
            if bytes > 0 {
                Some(format_bytes(bytes))
            } else {
                None
            }
        });
        let video_badge = self.video_report.as_ref().and_then(|r| {
            if r.total_videos > 0 {
                Some(r.total_videos.to_string())
            } else {
                None
            }
        });

        if fluent_nav_item(
            ui,
            p,
            FluentIcon::Dashboard,
            "Dashboard",
            None,
            self.view == ActiveView::Dashboard,
        )
        .clicked()
        {
            self.view = ActiveView::Dashboard;
        }

        if fluent_nav_item(
            ui,
            p,
            FluentIcon::Sort,
            "Sort Folder",
            sort_badge.as_deref(),
            self.view == ActiveView::Sort,
        )
        .clicked()
        {
            self.view = ActiveView::Sort;
        }

        if fluent_nav_item(
            ui,
            p,
            FluentIcon::FolderSizes,
            "Folder Sizes",
            None,
            self.view == ActiveView::Sizes,
        )
        .clicked()
        {
            self.view = ActiveView::Sizes;
            if self.sizes_report.is_none() {
                self.trigger_size_calculation();
            }
        }

        if fluent_nav_item(
            ui,
            p,
            FluentIcon::Clean,
            "Deep Clean",
            clean_badge.as_deref(),
            self.view == ActiveView::Clean,
        )
        .clicked()
        {
            self.view = ActiveView::Clean;
        }

        if fluent_nav_item(
            ui,
            p,
            FluentIcon::Videos,
            "Videos",
            video_badge.as_deref(),
            self.view == ActiveView::Videos,
        )
        .clicked()
        {
            self.view = ActiveView::Videos;
        }

        // Bottom Target Folder & Engine Telemetry Footer
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            let folder_name = self
                .target_dir
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| self.target_dir.display().to_string());

            Frame::new()
                .fill(p.frosted_fill)
                .stroke(Stroke::new(1.0_f32, p.frosted_border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        let mode = if self.using_default_folder {
                            "PINNED FOLDER"
                        } else {
                            "AUTO FOLDER"
                        };
                        ui.label(
                            RichText::new(mode)
                                .font(semibold_font(9.5))
                                .color(p.accent_text),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(folder_name)
                                .font(mono_font(11.0))
                                .color(p.text_primary),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new("Win32 FindFirstFileEx • BLAKE3")
                            .font(regular_font(10.0))
                            .color(p.text_muted),
                    );
                });
        });
    }

    // ── VIEW 1: DASHBOARD (SYSTEM OVERVIEW) ────────────────────────────────────

    fn render_dashboard_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("Dashboard")
                                .font(bold_font(22.0))
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new("SYSTEM OVERVIEW")
                                .font(semibold_font(10.5))
                                .color(p.text_muted),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let scanning_clean = self.deep_rx.is_some();
                        if primary_fluent_cta(
                            ui,
                            p,
                            if scanning_clean {
                                "Analyzing..."
                            } else {
                                "Analyze Cleanup"
                            },
                            Vec2::new(134.0, 32.0),
                            !scanning_clean,
                        )
                        .clicked()
                        {
                            self.trigger_deep_clean_scan();
                            self.trigger_drives_refresh();
                            self.trigger_sort_scan(false);
                        }

                        if fluent_button(ui, p, "Refresh Drives", Vec2::new(110.0, 32.0), true)
                            .clicked()
                        {
                            self.trigger_drives_refresh();
                        }
                    });
                });

                ui.add_space(12.0);

                // Live scan banner if Deep Clean is running from Dashboard
                if let Some(ref prog) = self.deep_progress.clone() {
                    let files = prog.scanned_files.load(Ordering::Relaxed);
                    let bytes = prog.scanned_bytes.load(Ordering::Relaxed);
                    let stats = format!(
                        "{files} files ({})  •  {:.1}s",
                        format_bytes(bytes),
                        prog.elapsed_secs()
                    );
                    render_live_scan_banner(ui, p, prog.stage_label(), &stats, || {
                        prog.request_cancel();
                    });
                    ui.add_space(12.0);
                }

                // Top Hero KPI Row: Total Storage + Potential Cleanup
                let total_storage: u64 = self.drives.iter().map(|d| d.total_bytes).sum();
                let total_free: u64 = self.drives.iter().map(|d| d.free_bytes).sum();
                let total_used = total_storage.saturating_sub(total_free);

                let deep_reclaim = self
                    .deep_report
                    .as_ref()
                    .map(|r| r.potential_cleanup_bytes())
                    .unwrap_or(0);
                let unsorted_items = self.scan.file_count + self.scan.folder_count;

                let gap = 12.0;
                let half_w = ((ui.available_width() - gap) * 0.5).max(200.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // KPI 1: Total Storage
                    ui.allocate_ui(Vec2::new(half_w, 96.0), |ui| {
                        frosted_card(ui, p, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(
                                RichText::new(format_bytes(total_storage))
                                    .font(bold_font(25.0))
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new("Total storage")
                                    .font(semibold_font(12.5))
                                    .color(p.text_secondary),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} used  •  {} free ({} drives)",
                                    format_bytes(total_used),
                                    format_bytes(total_free),
                                    self.drives.len()
                                ))
                                .font(mono_font(11.0))
                                .color(p.text_muted),
                            );
                        });
                    });

                    // KPI 2: Potential Cleanup
                    ui.allocate_ui(Vec2::new(half_w, 96.0), |ui| {
                        frosted_card(ui, p, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let headline = if self.deep_report.is_some() {
                                format_bytes(deep_reclaim)
                            } else if self.scan.total_file_bytes > 0 {
                                format_bytes(self.scan.total_file_bytes)
                            } else {
                                "0 B".to_string()
                            };
                            let sub_detail = if let Some(ref rep) = self.deep_report {
                                format!(
                                    "{} duplicates  •  {} junk  •  {} unsorted",
                                    format_bytes(rep.duplicate_wasted_bytes),
                                    format_bytes(rep.junk_bytes),
                                    unsorted_items
                                )
                            } else {
                                format!(
                                    "{unsorted_items} unsorted in target folder • click Analyze Cleanup"
                                )
                            };

                            ui.label(
                                RichText::new(headline)
                                    .font(bold_font(25.0))
                                    .color(p.accent_text),
                            );
                            ui.label(
                                RichText::new(if self.deep_report.is_some() {
                                    "Potential cleanup"
                                } else {
                                    "Unsorted target payload"
                                })
                                .font(semibold_font(12.5))
                                .color(p.text_secondary),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(sub_detail)
                                        .font(mono_font(11.0))
                                        .color(p.text_muted),
                                )
                                .truncate(),
                            );
                        });
                    });
                });

                ui.add_space(16.0);

                // Storage Overview Section
                ui.label(
                    RichText::new("Storage overview")
                        .font(semibold_font(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    if self.drives.is_empty() {
                        ui.label(
                            RichText::new("Enumerating mounted Windows volumes...")
                                .font(regular_font(12.5))
                                .color(p.text_muted),
                        );
                    } else {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        for (idx, d) in self.drives.iter().enumerate() {
                            if idx > 0 {
                                let (sep, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 1.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(sep, CornerRadius::ZERO, p.divider);
                            }

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                ui.horizontal(|ui| {
                                    let (ic_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                                    paint_fluent_icon(
                                        ui.painter(),
                                        ic_rect.center(),
                                        16.0,
                                        FluentIcon::Drive,
                                        p.accent,
                                    );

                                    ui.label(
                                        RichText::new(format!(
                                            "{} Drive  •  {}",
                                            d.letter, d.volume_name
                                        ))
                                        .font(semibold_font(13.0))
                                        .color(p.text_primary),
                                    );

                                    if !d.file_system.is_empty() {
                                        Frame::new()
                                            .fill(p.solid_fill)
                                            .stroke(Stroke::new(1.0_f32, p.solid_border))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(Margin::symmetric(6, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(&d.file_system)
                                                        .font(mono_font(10.0))
                                                        .color(p.text_muted),
                                                );
                                            });
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!("{}% used", d.used_percent()))
                                                    .font(semibold_font(12.5))
                                                    .color(if d.used_percent() >= 90 {
                                                        p.danger
                                                    } else {
                                                        p.text_primary
                                                    }),
                                            );
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} free of {}",
                                                    format_bytes(d.free_bytes),
                                                    format_bytes(d.total_bytes)
                                                ))
                                                .font(mono_font(11.5))
                                                .color(p.text_muted),
                                            );
                                        },
                                    );
                                });

                                let bar_col = if d.used_percent() >= 90 {
                                    p.danger
                                } else if d.used_percent() >= 78 {
                                    p.warning
                                } else {
                                    p.accent
                                };
                                paint_fluent_meter(
                                    ui,
                                    p,
                                    ("drive_meter", &d.letter),
                                    d.used_fraction(),
                                    6.0,
                                    bar_col,
                                );
                            });
                        }
                    }
                });

                ui.add_space(16.0);

                // Quick Actions Grid (Matches conceptual direction + Sort Folder)
                ui.label(
                    RichText::new("Quick actions")
                        .font(semibold_font(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                let card_w = ((ui.available_width() - gap) * 0.5).max(200.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let sizes_sub = match self.sizes_report {
                        Some(ref r) => format!(
                            "Analyze storage ({} measured)",
                            format_bytes(r.total_dir_bytes)
                        ),
                        None => "Analyze storage breakdown".to_string(),
                    };
                    if fluent_quick_action_card(
                        ui,
                        p,
                        "qa_sizes",
                        FluentIcon::FolderSizes,
                        "Folder sizes",
                        &sizes_sub,
                        card_w,
                    )
                    .clicked()
                    {
                        self.view = ActiveView::Sizes;
                        if self.sizes_report.is_none() {
                            self.trigger_size_calculation();
                        }
                    }

                    let dup_sub = match self.deep_report {
                        Some(ref r) if r.duplicate_wasted_bytes > 0 => format!(
                            "{} redundant via BLAKE3",
                            format_bytes(r.duplicate_wasted_bytes)
                        ),
                        _ => "Find redundant files (256-bit BLAKE3)".to_string(),
                    };
                    if fluent_quick_action_card(
                        ui,
                        p,
                        "qa_dups",
                        FluentIcon::Duplicates,
                        "Duplicates",
                        &dup_sub,
                        card_w,
                    )
                    .clicked()
                    {
                        self.view = ActiveView::Clean;
                        self.clean_view = CleanSubView::Duplicates;
                        if self.deep_report.is_none() {
                            self.trigger_deep_clean_scan();
                        }
                    }
                });

                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let clean_sub = match self.deep_report {
                        Some(ref r) => format!(
                            "{} temp/junk • {} empty dirs",
                            r.junk_files.len(),
                            r.empty_dirs.len()
                        ),
                        None => "Recover disk space from temp & empty dirs".to_string(),
                    };
                    if fluent_quick_action_card(
                        ui,
                        p,
                        "qa_clean",
                        FluentIcon::Clean,
                        "Clean",
                        &clean_sub,
                        card_w,
                    )
                    .clicked()
                    {
                        self.view = ActiveView::Clean;
                        self.clean_view = CleanSubView::Junk;
                        if self.deep_report.is_none() {
                            self.trigger_deep_clean_scan();
                        }
                    }

                    let vid_sub = match self.video_report {
                        Some(ref r) => format!(
                            "{} videos ({})",
                            r.total_videos,
                            format_bytes(r.total_video_bytes)
                        ),
                        None => "Locate media files across drives".to_string(),
                    };
                    if fluent_quick_action_card(
                        ui,
                        p,
                        "qa_videos",
                        FluentIcon::Videos,
                        "Videos",
                        &vid_sub,
                        card_w,
                    )
                    .clicked()
                    {
                        self.view = ActiveView::Videos;
                    }
                });

                ui.add_space(10.0);

                let sort_sub = if unsorted_items > 0 {
                    format!(
                        "{unsorted_items} unsorted items ({}) in target folder",
                        format_bytes(self.scan.total_file_bytes)
                    )
                } else {
                    "Target folder is clean & organized".to_string()
                };
                if fluent_quick_action_card(
                    ui,
                    p,
                    "qa_sort",
                    FluentIcon::Sort,
                    "Sort folder",
                    &sort_sub,
                    ui.available_width(),
                )
                .clicked()
                {
                    self.view = ActiveView::Sort;
                }
            });
    }

    // ── SHARED ACRYLIC TARGET FOLDER COMMAND BAR ───────────────────────────────

    fn render_target_command_bar(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        acrylic_panel(ui, p, Margin::symmetric(14, 10), |ui| {
            ui.horizontal(|ui| {
                let badge = if self.using_default_folder {
                    "Pinned"
                } else {
                    "Auto"
                };
                Frame::new()
                    .fill(p.accent_subtle_fill)
                    .stroke(Stroke::new(1.0_f32, p.accent_subtle_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(badge)
                                .font(semibold_font(11.0))
                                .color(p.accent_text),
                        );
                    });

                Frame::new()
                    .fill(p.table_bg)
                    .stroke(Stroke::new(1.0_f32, p.solid_border))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        let w = (ui.available_width() - 252.0).max(120.0);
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

                if fluent_button(ui, p, "Browse", Vec2::new(68.0, 30.0), true).clicked() {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_directory(&self.target_dir)
                        .pick_folder()
                    {
                        self.set_target_directory(folder, false);
                    }
                }

                if fluent_button(ui, p, "Pin", Vec2::new(48.0, 30.0), true)
                    .on_hover_text("Save as persistent default folder")
                    .clicked()
                {
                    self.config.default_folder = Some(self.target_dir.clone());
                    self.using_default_folder = true;
                    let _ = self.config.save();
                    self.status = "Pinned default folder".to_string();
                }

                if fluent_button(ui, p, "Auto", Vec2::new(52.0, 30.0), true)
                    .on_hover_text("Use folder where BeeCleaner.exe is kept")
                    .clicked()
                {
                    self.config.default_folder = None;
                    let _ = self.config.save();
                    let (dir, is_def) = self.config.resolve_target_dir();
                    self.set_target_directory(dir, is_def);
                }

                if fluent_button(ui, p, "Open", Vec2::new(54.0, 30.0), true)
                    .on_hover_text("Open target folder in File Explorer")
                    .clicked()
                {
                    reveal_in_explorer(&self.target_dir);
                }
            });
        });
    }

    // ── VIEW 2: SORT FOLDER ────────────────────────────────────────────────────

    fn render_sort_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        let busy = self.sort_scan_rx.is_some() || self.sort_op_rx.is_some();

        frosted_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let can_sort = !busy && !self.scan.moves.is_empty();
                if primary_fluent_cta(ui, p, "Clean & Sort", Vec2::new(132.0, 32.0), can_sort)
                    .clicked()
                {
                    self.trigger_sort_execute();
                }

                if fluent_button(
                    ui,
                    p,
                    "Undo",
                    Vec2::new(70.0, 32.0),
                    !busy && !self.last_moves.is_empty(),
                )
                .clicked()
                {
                    self.trigger_sort_undo();
                }

                if fluent_button(ui, p, "Refresh", Vec2::new(78.0, 32.0), !busy).clicked() {
                    self.trigger_sort_scan(true);
                }

                if !self.log.is_empty()
                    && fluent_button(ui, p, "Preview", Vec2::new(76.0, 32.0), !busy).clicked()
                {
                    self.log.clear();
                }

                ui.add_space(8.0);
                let mut changed = false;
                if fluent_toggle_switch(
                    ui,
                    p,
                    &mut self.config.group_by_extension_subfolder,
                    "Category\\ext\\",
                ) {
                    changed = true;
                }
                ui.add_space(6.0);
                if fluent_toggle_switch(ui, p, &mut self.config.organize_subfolders, "Subfolders") {
                    changed = true;
                }
                if changed {
                    let _ = self.config.save();
                    self.trigger_sort_scan(true);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let col = if self.status_is_error {
                        p.danger
                    } else if self.scan.moves.is_empty() {
                        p.success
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
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for (cat, count) in &self.scan.category_counts {
                        let bytes = self.scan.category_bytes.get(cat).copied().unwrap_or(0);
                        let label = if bytes > 0 {
                            format!("{cat}  {count} ({})", format_bytes(bytes))
                        } else {
                            format!("{cat}  {count}")
                        };
                        Frame::new()
                            .fill(p.solid_fill)
                            .stroke(Stroke::new(1.0_f32, p.solid_border))
                            .corner_radius(CornerRadius::same(6))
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
        });

        ui.add_space(10.0);

        // Layer 4: Solid Surface Virtualized Compact Table
        let avail_h = ui.available_height().max(120.0);
        solid_table_frame(ui, p, |ui| {
            ui.set_min_height(avail_h);
            render_compact_table_header(
                ui,
                p,
                &[
                    (92.0, "SIZE / TYPE"),
                    (230.0, "ITEM"),
                    (0.0, "DESTINATION"),
                ],
            );

            let body_h = (avail_h - 32.0).max(80.0);
            let row_h = 26.0;

            if !self.log.is_empty() {
                let total = self.log.len();
                egui::ScrollArea::vertical()
                    .max_height(body_h)
                    .auto_shrink([false; 2])
                    .show_rows(ui, row_h, total, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for i in range {
                            let entry = &self.log[i];
                            let col = if entry.is_error { p.danger } else { p.success };
                            render_virtual_3col_row(
                                ui,
                                p,
                                i,
                                row_h,
                                entry.tag,
                                col,
                                &entry.source,
                                &entry.target,
                                None,
                            );
                        }
                    });
            } else if self.scan.moves.is_empty() {
                ui.allocate_ui(Vec2::new(ui.available_width(), body_h), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Everything in this folder is cleanly organized.")
                                .font(regular_font(13.0))
                                .color(p.text_muted),
                        );
                    });
                });
            } else {
                let total = self.scan.moves.len();
                let root = self.target_dir.clone();
                egui::ScrollArea::vertical()
                    .max_height(body_h)
                    .auto_shrink([false; 2])
                    .show_rows(ui, row_h, total, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for i in range {
                            let item = &self.scan.moves[i];
                            let name = item
                                .from
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("item");
                            let rel = item
                                .to
                                .strip_prefix(&root)
                                .map(|path| path.display().to_string())
                                .unwrap_or_else(|_| item.to.display().to_string());
                            let tag = if item.is_dir {
                                "FOLDER".to_string()
                            } else {
                                format_bytes(item.size_bytes)
                            };
                            render_virtual_3col_row(
                                ui,
                                p,
                                i,
                                row_h,
                                &tag,
                                p.accent_text,
                                name,
                                &rel,
                                None,
                            );
                        }
                    });
            }
        });
    }

    // ── VIEW 3: FOLDER SIZES ───────────────────────────────────────────────────

    fn render_sizes_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        let busy = self.sizes_rx.is_some();

        frosted_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                if primary_fluent_cta(
                    ui,
                    p,
                    if busy { "Analyzing..." } else { "Recalculate Sizes" },
                    Vec2::new(142.0, 32.0),
                    !busy,
                )
                .clicked()
                {
                    self.trigger_size_calculation();
                }

                ui.add_space(6.0);
                if fluent_pill_tab(
                    ui,
                    p,
                    "All Subfolders",
                    self.sizes_scope == SizesScope::AllFolders,
                )
                .clicked()
                {
                    self.sizes_scope = SizesScope::AllFolders;
                }
                if fluent_pill_tab(
                    ui,
                    p,
                    "Sorted Categories",
                    self.sizes_scope == SizesScope::SortedCategories,
                )
                .clicked()
                {
                    self.sizes_scope = SizesScope::SortedCategories;
                }

                if let Some(ref rep) = self.sizes_report {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (bytes, files) = match self.sizes_scope {
                            SizesScope::AllFolders => (rep.total_dir_bytes, rep.total_dir_files),
                            SizesScope::SortedCategories => {
                                (rep.total_sorted_bytes, rep.total_sorted_files)
                            }
                        };
                        ui.label(
                            RichText::new(format!(
                                "{}  •  {} files  ({} ms)",
                                format_bytes(bytes),
                                files,
                                rep.elapsed_ms
                            ))
                            .font(mono_font(11.5))
                            .color(p.text_secondary),
                        );
                    });
                }
            });
        });

        ui.add_space(10.0);

        let avail_h = ui.available_height().max(140.0);
        frosted_card(ui, p, |ui| {
            ui.set_min_height((avail_h - 28.0).max(100.0));
            if let Some(ref rep) = self.sizes_report {
                let items: &[CategorySizeStat] = match self.sizes_scope {
                    SizesScope::AllFolders => &rep.all_folders,
                    SizesScope::SortedCategories => &rep.categories,
                };

                let denom_bytes = match self.sizes_scope {
                    SizesScope::AllFolders => rep.total_dir_bytes.max(1),
                    SizesScope::SortedCategories => rep.total_sorted_bytes.max(1),
                };

                if items.is_empty() && rep.loose_root_files == 0 {
                    ui.label(
                        RichText::new("No matching folders found in this directory yet.")
                            .font(regular_font(12.5))
                            .color(p.text_muted),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for stat in items {
                                let pct = (stat.bytes as f64 / denom_bytes as f64 * 100.0) as f32;
                                Frame::new()
                                    .fill(p.table_bg)
                                    .stroke(Stroke::new(1.0_f32, p.table_border))
                                    .corner_radius(CornerRadius::same(9))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&stat.category)
                                                    .font(semibold_font(13.0))
                                                    .color(p.text_primary),
                                            );
                                            if stat.is_sorted_category {
                                                Frame::new()
                                                    .fill(p.accent_subtle_fill)
                                                    .corner_radius(CornerRadius::same(4))
                                                    .inner_margin(Margin::symmetric(5, 1))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new("Category")
                                                                .font(semibold_font(10.0))
                                                                .color(p.accent_text),
                                                        );
                                                    });
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} files  •  {:.1}%",
                                                    stat.files, pct
                                                ))
                                                .font(mono_font(11.0))
                                                .color(p.text_muted),
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if fluent_button(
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
                                                            .color(p.accent_text),
                                                    );
                                                },
                                            );
                                        });

                                        ui.add_space(4.0);
                                        paint_fluent_meter(
                                            ui,
                                            p,
                                            ("folder_sz", &stat.path),
                                            (pct / 100.0).clamp(0.012, 1.0),
                                            5.0,
                                            p.accent,
                                        );
                                    });
                            }

                            if self.sizes_scope == SizesScope::AllFolders && rep.loose_root_files > 0
                            {
                                let pct =
                                    (rep.loose_root_bytes as f64 / denom_bytes as f64 * 100.0) as f32;
                                Frame::new()
                                    .fill(p.table_bg)
                                    .stroke(Stroke::new(1.0_f32, p.table_border))
                                    .corner_radius(CornerRadius::same(9))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("(Loose files in root)")
                                                    .font(semibold_font(12.5))
                                                    .color(p.text_secondary),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} files  •  {:.1}%",
                                                    rep.loose_root_files, pct
                                                ))
                                                .font(mono_font(11.0))
                                                .color(p.text_muted),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format_bytes(
                                                            rep.loose_root_bytes,
                                                        ))
                                                        .font(mono_font(12.5))
                                                        .color(p.text_secondary),
                                                    );
                                                },
                                            );
                                        });
                                    });
                            }
                        });
                }
            } else if busy {
                ui.label(
                    RichText::new("Enumerating folder sizes with Win32 FindFirstFileEx...")
                        .font(regular_font(12.5))
                        .color(p.text_muted),
                );
            }
        });
    }

    // ── VIEW 4: DEEP CLEAN (3-Stage Parallel BLAKE3 Duplicates / Junk / Empty) ─

    fn render_clean_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        let busy = self.deep_rx.is_some() || self.cleanup_rx.is_some();

        frosted_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                if primary_fluent_cta(
                    ui,
                    p,
                    if self.deep_rx.is_some() {
                        "Scanning..."
                    } else {
                        "Scan Folder"
                    },
                    Vec2::new(124.0, 32.0),
                    !busy,
                )
                .clicked()
                {
                    self.trigger_deep_clean_scan();
                }

                if let Some(ref rep) = self.deep_report {
                    ui.add_space(4.0);
                    for (sub, title) in [
                        (
                            CleanSubView::Duplicates,
                            format!("Duplicates ({})", format_bytes(rep.duplicate_wasted_bytes)),
                        ),
                        (
                            CleanSubView::Junk,
                            format!("Temp & Junk ({})", rep.junk_files.len()),
                        ),
                        (
                            CleanSubView::EmptyDirs,
                            format!("Empty ({})", rep.empty_dirs.len()),
                        ),
                        (
                            CleanSubView::LargeFiles,
                            format!("Largest ({})", rep.largest_files.len()),
                        ),
                    ] {
                        if fluent_pill_tab(ui, p, &title, self.clean_view == sub).clicked() {
                            self.clean_view = sub;
                        }
                    }
                }
            });

            let mut pending_cleanup: Option<(Vec<PathBuf>, Vec<PathBuf>)> = None;
            if let Some(ref rep) = self.deep_report {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Scanned {} files ({}) in {} ms",
                            rep.scanned_files,
                            format_bytes(rep.scanned_bytes),
                            rep.elapsed_ms
                        ))
                        .font(mono_font(11.0))
                        .color(p.text_muted),
                    );

                    if let Some((ref msg, is_err)) = self.clean_notice {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(msg)
                                .font(semibold_font(11.5))
                                .color(if is_err { p.danger } else { p.success }),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match self.clean_view {
                            CleanSubView::Duplicates if !rep.duplicate_groups.is_empty() => {
                                let lbl = format!(
                                    "Remove Extra Copies ({})",
                                    format_bytes(rep.duplicate_wasted_bytes)
                                );
                                if fluent_button(ui, p, &lbl, Vec2::new(190.0, 28.0), !busy)
                                    .clicked()
                                {
                                    let files: Vec<PathBuf> = rep
                                        .duplicate_groups
                                        .iter()
                                        .flat_map(|g| g.duplicates.iter().cloned())
                                        .collect();
                                    pending_cleanup = Some((files, Vec::new()));
                                }
                            }
                            CleanSubView::Junk if !rep.junk_files.is_empty() => {
                                let lbl = format!(
                                    "Clean All Temp/Junk ({})",
                                    format_bytes(rep.junk_bytes)
                                );
                                if fluent_button(ui, p, &lbl, Vec2::new(185.0, 28.0), !busy)
                                    .clicked()
                                {
                                    let files: Vec<PathBuf> =
                                        rep.junk_files.iter().map(|j| j.path.clone()).collect();
                                    pending_cleanup = Some((files, Vec::new()));
                                }
                            }
                            CleanSubView::EmptyDirs if !rep.empty_dirs.is_empty() => {
                                let lbl =
                                    format!("Remove {} Empty Folders", rep.empty_dirs.len());
                                if fluent_button(ui, p, &lbl, Vec2::new(185.0, 28.0), !busy)
                                    .clicked()
                                {
                                    pending_cleanup =
                                        Some((Vec::new(), rep.empty_dirs.clone()));
                                }
                            }
                            _ => {}
                        }
                    });
                });
            }
            if let Some((files, dirs)) = pending_cleanup {
                self.trigger_batch_cleanup(files, dirs);
            }
        });

        ui.add_space(10.0);

        if let Some(ref prog) = self.deep_progress.clone() {
            let files = prog.scanned_files.load(Ordering::Relaxed);
            let bytes = prog.scanned_bytes.load(Ordering::Relaxed);
            let matched = prog.matched_bytes.load(Ordering::Relaxed);
            let stats = format!(
                "{files} files ({})  •  {} duplicate bytes  •  {:.1}s",
                format_bytes(bytes),
                format_bytes(matched),
                prog.elapsed_secs()
            );
            render_live_scan_banner(ui, p, prog.stage_label(), &stats, || {
                prog.request_cancel();
            });
            ui.add_space(10.0);
        }

        let avail_h = ui.available_height().max(120.0);
        solid_table_frame(ui, p, |ui| {
            ui.set_min_height(avail_h);

            if let Some(ref rep) = self.deep_report {
                let row_h = 26.0;
                match self.clean_view {
                    CleanSubView::Duplicates => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[
                                (104.0, "SIZE / BLAKE3"),
                                (0.0, "ORIGINAL & REDUNDANT COPIES"),
                            ],
                        );
                        let body_h = (avail_h - 32.0).max(80.0);
                        if rep.duplicate_groups.is_empty() {
                            render_empty_table_state(ui, p, body_h, "No duplicate files found.");
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    ui.add_space(4.0);
                                    for g in &rep.duplicate_groups {
                                        Frame::new()
                                            .fill(p.table_row_alt)
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(12, 6))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} each  •  {} wasted",
                                                            format_bytes(g.size_bytes),
                                                            format_bytes(g.wasted_bytes())
                                                        ))
                                                        .font(semibold_font(11.5))
                                                        .color(p.accent_text),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "blake3:{}",
                                                            g.blake3_short
                                                        ))
                                                        .font(mono_font(10.5))
                                                        .color(p.text_muted),
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(format!(
                                                        "KEEP   {}",
                                                        g.original.display()
                                                    ))
                                                    .font(mono_font(11.5))
                                                    .color(p.success),
                                                );
                                                for dup in &g.duplicates {
                                                    ui.horizontal(|ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    "COPY   {}",
                                                                    dup.display()
                                                                ))
                                                                .font(mono_font(11.5))
                                                                .color(p.text_secondary),
                                                            )
                                                            .truncate(),
                                                        );
                                                    });
                                                }
                                            });
                                    }
                                });
                        }
                    }
                    CleanSubView::Junk => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[(96.0, "SIZE"), (0.0, "TEMP / JUNK FILE PATH")],
                        );
                        let body_h = (avail_h - 32.0).max(80.0);
                        if rep.junk_files.is_empty() {
                            render_empty_table_state(
                                ui,
                                p,
                                body_h,
                                "No temporary, .crdownload, or 0-byte files detected.",
                            );
                        } else {
                            let total = rep.junk_files.len();
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show_rows(ui, row_h, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let item = &rep.junk_files[i];
                                        let sz = format_bytes(item.size_bytes);
                                        let p_str = item.path.display().to_string();
                                        render_virtual_3col_row(
                                            ui,
                                            p,
                                            i,
                                            row_h,
                                            &sz,
                                            p.accent_text,
                                            &p_str,
                                            "",
                                            Some((&item.path, "Show")),
                                        );
                                    }
                                });
                        }
                    }
                    CleanSubView::EmptyDirs => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[(96.0, "STATE"), (0.0, "EMPTY DIRECTORY PATH")],
                        );
                        let body_h = (avail_h - 32.0).max(80.0);
                        if rep.empty_dirs.is_empty() {
                            render_empty_table_state(ui, p, body_h, "No empty folders detected.");
                        } else {
                            let total = rep.empty_dirs.len();
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show_rows(ui, row_h, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let dir = &rep.empty_dirs[i];
                                        let p_str = dir.display().to_string();
                                        render_virtual_3col_row(
                                            ui,
                                            p,
                                            i,
                                            row_h,
                                            "EMPTY",
                                            p.text_muted,
                                            &p_str,
                                            "",
                                            Some((dir, "Open")),
                                        );
                                    }
                                });
                        }
                    }
                    CleanSubView::LargeFiles => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[(96.0, "SIZE"), (0.0, "LARGEST FILES IN FOLDER")],
                        );
                        let body_h = (avail_h - 32.0).max(80.0);
                        if rep.largest_files.is_empty() {
                            render_empty_table_state(ui, p, body_h, "Folder contains no files.");
                        } else {
                            let total = rep.largest_files.len();
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show_rows(ui, row_h, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let f = &rep.largest_files[i];
                                        let sz = format_bytes(f.size_bytes);
                                        let p_str = f.path.display().to_string();
                                        render_virtual_3col_row(
                                            ui,
                                            p,
                                            i,
                                            row_h,
                                            &sz,
                                            p.accent_text,
                                            &p_str,
                                            "",
                                            Some((&f.path, "Show")),
                                        );
                                    }
                                });
                        }
                    }
                }
            } else if !busy {
                render_empty_table_state(
                    ui,
                    p,
                    avail_h,
                    "Click Scan Folder to run 3-stage parallel BLAKE3 duplicate & junk analysis.",
                );
            }
        });
    }

    // ── VIEW 5: MULTI-DRIVE PARALLEL VIDEO LOCATOR ─────────────────────────────

    fn render_videos_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        let busy = self.video_rx.is_some();

        frosted_card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                let all_roots: Vec<PathBuf> = self.drives.iter().map(|d| d.root.clone()).collect();
                if primary_fluent_cta(
                    ui,
                    p,
                    if busy {
                        "Scanning..."
                    } else {
                        "Scan All Drives"
                    },
                    Vec2::new(136.0, 32.0),
                    !busy && !all_roots.is_empty(),
                )
                .clicked()
                {
                    self.trigger_video_scan(all_roots);
                }

                for d in self.drives.clone() {
                    let lbl = format!("{} ({} free)", d.letter, format_bytes(d.free_bytes));
                    if fluent_button(ui, p, &lbl, Vec2::new(104.0, 32.0), !busy)
                        .on_hover_text(format!(
                            "Scan {} ({}) for video files",
                            d.letter, d.volume_name
                        ))
                        .clicked()
                    {
                        self.trigger_video_scan(vec![d.root]);
                    }
                }
            });

            if let Some(ref rep) = self.video_report {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} across {} videos  •  {} files ({}) scanned in {:.2}s",
                            format_bytes(rep.total_video_bytes),
                            rep.total_videos,
                            rep.scanned_files,
                            format_bytes(rep.scanned_bytes),
                            rep.elapsed_ms as f64 / 1000.0
                        ))
                        .font(semibold_font(12.0))
                        .color(p.text_primary),
                    );

                    for ds in &rep.per_drive {
                        Frame::new()
                            .fill(p.accent_subtle_fill)
                            .stroke(Stroke::new(1.0_f32, p.accent_subtle_border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} {} ({})",
                                        ds.drive,
                                        format_bytes(ds.total_bytes),
                                        ds.video_count
                                    ))
                                    .font(semibold_font(11.0))
                                    .color(p.accent_text),
                                );
                            });
                    }
                });
            }
        });

        ui.add_space(10.0);

        if let Some(ref prog) = self.video_progress.clone() {
            let scanned = prog.scanned_files.load(Ordering::Relaxed);
            let vids = prog.matched_items.load(Ordering::Relaxed);
            let vbytes = prog.matched_bytes.load(Ordering::Relaxed);
            let elapsed = prog.elapsed_secs().max(0.05);
            let rate = (scanned as f64 / elapsed).round() as u64;
            let stats = format!(
                "{scanned} files ({rate}/s)  •  {vids} videos ({})  •  {:.1}s",
                format_bytes(vbytes),
                prog.elapsed_secs()
            );
            render_live_scan_banner(ui, p, prog.stage_label(), &stats, || {
                prog.request_cancel();
            });
            ui.add_space(10.0);
        }

        if let Some(ref rep) = self.video_report {
            ui.horizontal(|ui| {
                if fluent_pill_tab(
                    ui,
                    p,
                    &format!("Storage Folders ({})", rep.hotspots.len()),
                    self.video_view == VideoSubView::Hotspots,
                )
                .clicked()
                {
                    self.video_view = VideoSubView::Hotspots;
                }
                if fluent_pill_tab(
                    ui,
                    p,
                    &format!("Largest Videos ({})", rep.videos.len()),
                    self.video_view == VideoSubView::Files,
                )
                .clicked()
                {
                    self.video_view = VideoSubView::Files;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.video_filter)
                            .hint_text("Filter drive or folder path...")
                            .desired_width(220.0),
                    );
                });
            });
            ui.add_space(8.0);
        }

        let avail_h = ui.available_height().max(120.0);
        solid_table_frame(ui, p, |ui| {
            ui.set_min_height(avail_h);

            if let Some(ref rep) = self.video_report {
                let needle = self.video_filter.trim().to_ascii_lowercase();
                let row_h = 27.0;
                let body_h = (avail_h - 32.0).max(80.0);

                match self.video_view {
                    VideoSubView::Hotspots => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[(98.0, "TOTAL SIZE"), (0.0, "VIDEO DIRECTORY HOTSPOT")],
                        );
                        let filtered: Vec<_> = rep
                            .hotspots
                            .iter()
                            .filter(|s| {
                                needle.is_empty()
                                    || s.folder
                                        .display()
                                        .to_string()
                                        .to_ascii_lowercase()
                                        .contains(&needle)
                            })
                            .collect();

                        let total = filtered.len();
                        egui::ScrollArea::vertical()
                            .max_height(body_h)
                            .auto_shrink([false; 2])
                            .show_rows(ui, row_h, total, |ui, range| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for i in range {
                                    let spot = filtered[i];
                                    let sz = format_bytes(spot.total_bytes);
                                    let label = format!(
                                        "[{}] ({} videos)  {}",
                                        spot.drive,
                                        spot.video_count,
                                        spot.folder.display()
                                    );
                                    render_virtual_3col_row(
                                        ui,
                                        p,
                                        i,
                                        row_h,
                                        &sz,
                                        p.accent_text,
                                        &label,
                                        "",
                                        Some((&spot.folder, "Open")),
                                    );
                                }
                            });
                    }
                    VideoSubView::Files => {
                        render_compact_table_header(
                            ui,
                            p,
                            &[(98.0, "FILE SIZE"), (0.0, "VIDEO FILE PATH")],
                        );
                        let filtered: Vec<_> = rep
                            .videos
                            .iter()
                            .filter(|v| {
                                needle.is_empty()
                                    || v.path
                                        .display()
                                        .to_string()
                                        .to_ascii_lowercase()
                                        .contains(&needle)
                            })
                            .collect();

                        let total = filtered.len();
                        egui::ScrollArea::vertical()
                            .max_height(body_h)
                            .auto_shrink([false; 2])
                            .show_rows(ui, row_h, total, |ui, range| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for i in range {
                                    let v = filtered[i];
                                    let sz = format_bytes(v.size_bytes);
                                    let label =
                                        format!("[{}]  {}", v.drive, v.path.display());
                                    render_virtual_3col_row(
                                        ui,
                                        p,
                                        i,
                                        row_h,
                                        &sz,
                                        p.accent_text,
                                        &label,
                                        "",
                                        Some((&v.path, "Show")),
                                    );
                                }
                            });
                    }
                }
            } else if !busy {
                render_empty_table_state(
                    ui,
                    p,
                    avail_h,
                    "Select a drive above or Scan All Drives to locate video storage hotspots.",
                );
            }
        });
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// COMPACT SOLID-SURFACE TABLE PRIMITIVES (O(visible_rows) Virtualized Layout)
// ─────────────────────────────────────────────────────────────────────────────

fn render_compact_table_header(
    ui: &mut egui::Ui,
    p: &FluentPalette,
    columns: &[(f32, &'static str)],
) {
    Frame::new()
        .fill(p.table_header_bg)
        .corner_radius(CornerRadius {
            nw: 10,
            ne: 10,
            sw: 0,
            se: 0,
        })
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for &(w, title) in columns {
                    if w > 0.0 {
                        ui.allocate_ui(Vec2::new(w, 16.0), |ui| {
                            ui.label(
                                RichText::new(title)
                                    .font(semibold_font(10.5))
                                    .color(p.text_muted),
                            );
                        });
                    } else {
                        ui.label(
                            RichText::new(title)
                                .font(semibold_font(10.5))
                                .color(p.text_muted),
                        );
                    }
                }
            });
        });

    let (sep, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(sep, CornerRadius::ZERO, p.table_border);
}

fn render_empty_table_state(ui: &mut egui::Ui, p: &FluentPalette, height: f32, message: &str) {
    ui.allocate_ui(Vec2::new(ui.available_width(), height), |ui| {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(message)
                    .font(regular_font(12.5))
                    .color(p.text_muted),
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_virtual_3col_row(
    ui: &mut egui::Ui,
    p: &FluentPalette,
    row_idx: usize,
    row_height: f32,
    tag: &str,
    tag_color: Color32,
    primary: &str,
    secondary: &str,
    action: Option<(&std::path::Path, &'static str)>,
) {
    let row_w = ui.available_width();
    let (row_rect, row_resp) = ui.allocate_exact_size(Vec2::new(row_w, row_height), Sense::hover());

    if ui.is_rect_visible(row_rect) {
        let bg = if row_resp.hovered() {
            p.table_row_hover
        } else if row_idx % 2 == 1 {
            p.table_row_alt
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(row_rect, CornerRadius::ZERO, bg);
        }

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row_rect.shrink2(Vec2::new(12.0, 2.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );

        child.allocate_ui(Vec2::new(88.0, row_height - 4.0), |ui| {
            ui.label(
                RichText::new(format!("{tag:>9}"))
                    .font(mono_font(11.0))
                    .color(tag_color),
            );
        });

        let right_reserve = if action.is_some() { 64.0 } else { 0.0 };
        let text_avail = (child.available_width() - right_reserve).max(80.0);

        if secondary.is_empty() {
            child.allocate_ui(Vec2::new(text_avail, row_height - 4.0), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(primary)
                            .font(mono_font(11.5))
                            .color(p.text_primary),
                    )
                    .truncate(),
                );
            });
        } else {
            let col1_w = (text_avail * 0.42).min(230.0);
            let col2_w = (text_avail - col1_w - 22.0).max(60.0);
            child.allocate_ui(Vec2::new(col1_w, row_height - 4.0), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(primary)
                            .font(mono_font(11.5))
                            .color(p.text_primary),
                    )
                    .truncate(),
                );
            });
            child.label(
                RichText::new("→")
                    .font(regular_font(11.5))
                    .color(p.text_muted),
            );
            child.allocate_ui(Vec2::new(col2_w, row_height - 4.0), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(secondary)
                            .font(mono_font(11.5))
                            .color(p.text_secondary),
                    )
                    .truncate(),
                );
            });
        }

        if let Some((path, btn_label)) = action {
            child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if fluent_button(ui, p, btn_label, Vec2::new(50.0, 21.0), true).clicked() {
                    reveal_in_explorer(path);
                }
            });
        }
    }
}
