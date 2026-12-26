use crate::config::{AppConfig, GlassTheme};
use crate::scanner::{
    analyze_deep_clean, calculate_sorted_folder_sizes, delete_paths_batch, enumerate_system_drives,
    reveal_in_explorer, scan_drives_for_videos, spawn_drive_breakdown_scan, worker_pool_size,
    CategorySizeStat, DeepCleanReport, DiskVideoReport, DriveBreakdownSnapshot,
    DriveCategoryTracker, DriveInfo, FolderSizeReport, LiveScanProgress,
};
use crate::sorter::{
    execute_plan, format_bytes, scan_directory, undo_moves, ExecutedMove, RunResult, ScanReport,
};
use crate::theme::{
    acrylic_panel, apply_egui_visuals, bold_font, fluent_button, fluent_icon_button,
    fluent_nav_item, fluent_pill_tab, fluent_quick_action_card, fluent_table_action_button,
    fluent_toggle_switch, frosted_card, install_windows_fonts, mono_font, paint_bee_logo,
    paint_fluent_icon, paint_fluent_meter, paint_ios_segmented_bar, paint_mica_canvas,
    primary_fluent_cta, regular_font, render_live_scan_banner, render_storage_legend_chip,
    semibold_font, solid_table_frame, sun_moon_icon_toggle, FluentIcon, FluentPalette,
    StorageSegment,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;

const TABLE_ROW_HEIGHT: f32 = 34.0;
const TABLE_COL_TAG_W: f32 = 88.0;
const TABLE_COL_GAP: f32 = 16.0;
const TABLE_COL_ACTION_W: f32 = 62.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Dashboard,
    Sort,
    Sizes,
    Clean,
    Videos,
    Settings,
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

    // Async System Drives + Live Per-Drive iOS Category Breakdown
    drives: Vec<DriveInfo>,
    drives_rx: Option<mpsc::Receiver<Vec<DriveInfo>>>,
    drive_trackers: HashMap<String, Arc<DriveCategoryTracker>>,
    drive_scan_cancel: Option<Arc<AtomicBool>>,
    initial_drive_scan_launched: bool,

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
            drive_trackers: HashMap::new(),
            drive_scan_cancel: None,
            initial_drive_scan_launched: false,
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

    fn is_any_drive_breakdown_scanning(&self) -> bool {
        self.drive_trackers
            .values()
            .any(|t| t.is_scanning.load(Ordering::Relaxed))
    }

    fn trigger_all_drives_breakdown(&mut self) {
        if self.drives.is_empty() {
            return;
        }
        if let Some(ref cancel) = self.drive_scan_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.drive_scan_cancel = Some(Arc::clone(&cancel));

        let mut trackers = Vec::with_capacity(self.drives.len());
        for d in &self.drives {
            let tracker = self
                .drive_trackers
                .entry(d.letter.clone())
                .or_insert_with(|| {
                    Arc::new(DriveCategoryTracker::new(d.root.clone()))
                })
                .clone();
            trackers.push(tracker);
        }

        spawn_drive_breakdown_scan(trackers, cancel, self.config.skip_system_dirs);
    }

    fn trigger_single_drive_breakdown(&mut self, letter: &str, root: PathBuf) {
        let tracker = self
            .drive_trackers
            .entry(letter.to_string())
            .or_insert_with(|| Arc::new(DriveCategoryTracker::new(root)))
            .clone();
        if tracker.is_scanning.load(Ordering::Relaxed) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if self.drive_scan_cancel.is_none() {
            self.drive_scan_cancel = Some(Arc::clone(&cancel));
        }
        spawn_drive_breakdown_scan(vec![tracker], cancel, self.config.skip_system_dirs);
    }

    fn stop_drive_breakdown(&mut self) {
        if let Some(ref cancel) = self.drive_scan_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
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
        let skip_sys = self.config.skip_system_dirs;
        let (tx, rx) = mpsc::channel();
        self.video_progress = Some(progress);
        self.video_rx = Some(rx);

        thread::spawn(move || {
            let report = scan_drives_for_videos(roots, prog_worker, skip_sys);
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
        let mut active = self.is_any_drive_breakdown_scanning();

        if let Some(ref rx) = self.drives_rx {
            if let Ok(drives) = rx.try_recv() {
                for d in &drives {
                    self.drive_trackers
                        .entry(d.letter.clone())
                        .or_insert_with(|| {
                            Arc::new(DriveCategoryTracker::new(d.root.clone()))
                        });
                }
                self.drives = drives;
                self.drives_rx = None;

                if !self.initial_drive_scan_launched {
                    self.initial_drive_scan_launched = true;
                    if self.config.auto_analyze_drives {
                        self.trigger_all_drives_breakdown();
                        active = true;
                    }
                }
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
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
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

        // Layer 2: Acrylic Left Navigation Sidebar
        egui::SidePanel::left("fluent_sidebar")
            .resizable(false)
            .exact_width(208.0)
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
                    ActiveView::Settings => self.render_settings_view(ui, &p),
                }
            });
    }
}

impl BeeCleanerApp {
    fn render_sidebar(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        // Top Brand Header + Minimal Icon-Only Sun/Moon Toggle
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

        // Bottom Footer: Target Folder Capsule + Settings Gear Icon Button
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
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let text_w = (ui.available_width() - 40.0).max(60.0);
                        ui.allocate_ui(Vec2::new(text_w, 34.0), |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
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
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(folder_name)
                                            .font(mono_font(11.0))
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                            });
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_icon_button(
                                ui,
                                p,
                                "sidebar_settings_gear",
                                FluentIcon::Settings,
                                self.view == ActiveView::Settings,
                            )
                            .on_hover_text("Configure BeeCleaner settings")
                            .clicked()
                            {
                                self.view = ActiveView::Settings;
                            }
                        });
                    });
                });

            ui.add_space(4.0);
            if fluent_nav_item(
                ui,
                p,
                FluentIcon::Settings,
                "Settings",
                None,
                self.view == ActiveView::Settings,
            )
            .clicked()
            {
                self.view = ActiveView::Settings;
            }

            let (sep, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(sep, CornerRadius::ZERO, p.divider);
            ui.add_space(4.0);
        });
    }

    // ── VIEW 1: DASHBOARD (5.00 TB STORAGE POOL + PER-DRIVE iOS BARS) ──────────

    fn render_dashboard_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        let drive_scanning = self.is_any_drive_breakdown_scanning();

        // Collect live atomic category snapshots across all mounted drives
        let mut drive_snaps: Vec<(DriveInfo, DriveBreakdownSnapshot)> =
            Vec::with_capacity(self.drives.len());
        let mut agg = DriveBreakdownSnapshot::default();
        let mut total_storage = 0_u64;
        let mut total_free = 0_u64;

        for d in &self.drives {
            total_storage = total_storage.saturating_add(d.total_bytes);
            total_free = total_free.saturating_add(d.free_bytes);
            let snap = self
                .drive_trackers
                .get(&d.letter)
                .map(|t| t.snapshot(d.used_bytes()))
                .unwrap_or_else(|| DriveBreakdownSnapshot {
                    system_other_bytes: d.used_bytes(),
                    ..Default::default()
                });
            agg.apps_bytes += snap.apps_bytes;
            agg.videos_bytes += snap.videos_bytes;
            agg.audio_bytes += snap.audio_bytes;
            agg.photos_bytes += snap.photos_bytes;
            agg.docs_archives_bytes += snap.docs_archives_bytes;
            agg.system_other_bytes += snap.system_other_bytes;
            agg.scanned_files += snap.scanned_files;
            agg.has_data |= snap.has_data;
            drive_snaps.push((d.clone(), snap));
        }

        let total_used = total_storage.saturating_sub(total_free);
        let overall_pct = if total_storage > 0 {
            (total_used as f64 / total_storage as f64 * 100.0) as f32
        } else {
            0.0
        };

        let mut trigger_all_drives = false;
        let mut stop_drives = false;
        let mut single_drive_trigger: Option<(String, PathBuf)> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // Top Page Title + Action Controls
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("Dashboard")
                                .font(bold_font(22.0))
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new("SYSTEM STORAGE & CLEANUP OVERVIEW")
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

                        if drive_scanning {
                            if fluent_button(ui, p, "Stop Breakdown", Vec2::new(118.0, 32.0), true)
                                .clicked()
                            {
                                stop_drives = true;
                            }
                        } else if fluent_button(
                            ui,
                            p,
                            "Scan Categories",
                            Vec2::new(122.0, 32.0),
                            !self.drives.is_empty(),
                        )
                        .on_hover_text(
                            "Scan Apps, Videos, Music, Photos & Archives across all drives",
                        )
                        .clicked()
                        {
                            trigger_all_drives = true;
                        }
                    });
                });

                ui.add_space(12.0);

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

                // ── HERO ROW: 5.00 TB STORAGE POOL CARD (63%) + POTENTIAL CLEANUP (37%) ──
                let gap = 12.0;
                let total_w = ui.available_width();
                let pool_w = ((total_w - gap) * 0.63).max(280.0);
                let clean_w = (total_w - gap - pool_w).max(180.0);

                let deep_reclaim = self
                    .deep_report
                    .as_ref()
                    .map(|r| r.potential_cleanup_bytes())
                    .unwrap_or(0);
                let unsorted_items = self.scan.file_count + self.scan.folder_count;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // LEFT HERO CARD: Multi-Drive System Storage Pool (e.g. 5.00 TB • 5 drives)
                    ui.allocate_ui_with_layout(
                        Vec2::new(pool_w, 152.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                        ui.set_max_width(pool_w);
                        frosted_card(ui, p, |ui| {
                            let inner_w = (pool_w - 36.0).max(200.0);
                            ui.set_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.set_min_height(124.0);

                            // Eyebrow + Drive Count Pill + % Used Pill
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("TOTAL STORAGE POOL")
                                        .font(semibold_font(10.5))
                                        .color(p.text_muted),
                                );

                                Frame::new()
                                    .fill(p.solid_fill)
                                    .stroke(Stroke::new(1.0_f32, p.solid_border))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        let cnt = self.drives.len();
                                        let word = if cnt == 1 { "drive" } else { "drives" };
                                        ui.label(
                                            RichText::new(format!("{cnt} {word}"))
                                                .font(semibold_font(10.5))
                                                .color(p.text_secondary),
                                        );
                                    });

                                ui.allocate_ui_with_layout(
                                    Vec2::new((inner_w - 250.0).max(80.0), 22.0),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        Frame::new()
                                            .fill(p.accent_subtle_fill)
                                            .stroke(Stroke::new(1.0_f32, p.accent_subtle_border))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(8, 2))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(format!("{overall_pct:.1}% used"))
                                                        .font(semibold_font(11.0))
                                                        .color(p.accent_text),
                                                );
                                            });
                                    },
                                );
                            });

                            ui.add_space(6.0);

                            // Main Capacity Row (painter-positioned: immune to layout collapse)
                            {
                                let worst = self.drives.iter().min_by_key(|d| d.health_percent());
                                let pool_hp = if self.drives.is_empty() {
                                    100
                                } else {
                                    self.drives.iter().map(|d| d.health_percent()).sum::<u32>()
                                        / self.drives.len() as u32
                                };
                                let pool_hl = worst.map(|d| d.health_label()).unwrap_or("Healthy");
                                let (row_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(inner_w, 56.0), Sense::hover());
                                let painter = ui.painter();
                                painter.text(
                                    row_rect.left_top(),
                                    egui::Align2::LEFT_TOP,
                                    format_bytes(total_storage),
                                    bold_font(28.0),
                                    p.text_primary,
                                );
                                painter.text(
                                    row_rect.left_top() + Vec2::new(0.0, 37.0),
                                    egui::Align2::LEFT_TOP,
                                    "Combined volume capacity",
                                    regular_font(11.5),
                                    p.text_muted,
                                );
                                let used_s = format_bytes(total_used);
                                let free_s = format_bytes(total_free);
                                let health_s = format!("{pool_hp}%  {pool_hl}");
                                let health_col = health_color(p, pool_hl);
                                let blocks: [(&str, &str, Color32); 3] = [
                                    ("USED SPACE", used_s.as_str(), p.accent_text),
                                    ("AVAILABLE", free_s.as_str(), p.success),
                                    ("DRIVE HEALTH", health_s.as_str(), health_col),
                                ];
                                let block_w = 122.0_f32;
                                let mut x = row_rect.right();
                                for (title, value, col) in blocks.iter().rev() {
                                    let left = x - block_w;
                                    if left < row_rect.left() + 190.0 {
                                        break;
                                    }
                                    let r = egui::Rect::from_min_size(
                                        egui::Pos2::new(left, row_rect.top() + 3.0),
                                        Vec2::new(block_w, 48.0),
                                    );
                                    painter.rect(
                                        r,
                                        CornerRadius::same(8),
                                        p.table_bg,
                                        Stroke::new(1.0_f32, p.table_border),
                                        egui::StrokeKind::Inside,
                                    );
                                    painter.text(
                                        r.left_top() + Vec2::new(10.0, 8.0),
                                        egui::Align2::LEFT_TOP,
                                        *title,
                                        semibold_font(9.5),
                                        *col,
                                    );
                                    painter.text(
                                        r.left_top() + Vec2::new(10.0, 24.0),
                                        egui::Align2::LEFT_TOP,
                                        *value,
                                        semibold_font(13.5),
                                        p.text_primary,
                                    );
                                    x = left - 8.0;
                                }
                            }

                            ui.add_space(10.0);

                            // Aggregated System-Wide iOS Multi-Segment Storage Bar
                            let pool_segments = [
                                StorageSegment {
                                    color: p.seg_apps,
                                    bytes: agg.apps_bytes,
                                },
                                StorageSegment {
                                    color: p.seg_videos,
                                    bytes: agg.videos_bytes,
                                },
                                StorageSegment {
                                    color: p.seg_audio,
                                    bytes: agg.audio_bytes,
                                },
                                StorageSegment {
                                    color: p.seg_photos,
                                    bytes: agg.photos_bytes,
                                },
                                StorageSegment {
                                    color: p.seg_docs,
                                    bytes: agg.docs_archives_bytes,
                                },
                                StorageSegment {
                                    color: p.seg_system,
                                    bytes: agg.system_other_bytes,
                                },
                            ];
                            paint_ios_segmented_bar(
                                ui,
                                p,
                                "pool_ios_bar",
                                total_storage,
                                &pool_segments,
                                10.0,
                            );

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_apps,
                                    "Apps",
                                    &format_bytes(agg.apps_bytes),
                                );
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_videos,
                                    "Videos",
                                    &format_bytes(agg.videos_bytes),
                                );
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_audio,
                                    "Music",
                                    &format_bytes(agg.audio_bytes),
                                );
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_photos,
                                    "Photos",
                                    &format_bytes(agg.photos_bytes),
                                );
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_docs,
                                    "Docs/Archives",
                                    &format_bytes(agg.docs_archives_bytes),
                                );
                                render_storage_legend_chip(
                                    ui,
                                    p,
                                    p.seg_system,
                                    "System/Other",
                                    &format_bytes(agg.system_other_bytes),
                                );
                            });
                        });
                    });

                    // RIGHT HERO CARD: Potential Cleanup Summary
                    ui.allocate_ui_with_layout(
                        Vec2::new(clean_w, 152.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                        ui.set_max_width(clean_w);
                        frosted_card(ui, p, |ui| {
                            let c_inner = (clean_w - 36.0).max(120.0);
                            ui.set_width(c_inner);
                            ui.set_max_width(c_inner);
                            ui.set_min_height(124.0);

                            ui.label(
                                RichText::new(if self.deep_report.is_some() {
                                    "POTENTIAL CLEANUP"
                                } else {
                                    "TARGET FOLDER PAYLOAD"
                                })
                                .font(semibold_font(10.5))
                                .color(p.text_muted),
                            );

                            ui.add_space(6.0);
                            let headline = if self.deep_report.is_some() {
                                format_bytes(deep_reclaim)
                            } else {
                                format_bytes(self.scan.total_file_bytes)
                            };
                            ui.label(
                                RichText::new(headline)
                                    .font(bold_font(28.0))
                                    .color(p.accent_text),
                            );

                            ui.add_space(6.0);
                            if let Some(ref rep) = self.deep_report {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(
                                    RichText::new(format!(
                                        "Duplicates: {} ({} groups)",
                                        format_bytes(rep.duplicate_wasted_bytes),
                                        rep.duplicate_groups.len()
                                    ))
                                    .font(mono_font(11.0))
                                    .color(p.text_secondary),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Temp & Junk: {} ({} files)",
                                        format_bytes(rep.junk_bytes),
                                        rep.junk_files.len()
                                    ))
                                    .font(mono_font(11.0))
                                    .color(p.text_secondary),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Empty dirs: {} • Unsorted: {unsorted_items}",
                                        rep.empty_dirs.len()
                                    ))
                                    .font(mono_font(11.0))
                                    .color(p.text_muted),
                                );
                            } else {
                                ui.label(
                                    RichText::new(format!(
                                        "{unsorted_items} unsorted items in active folder"
                                    ))
                                    .font(regular_font(12.0))
                                    .color(p.text_secondary),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Click Analyze Cleanup to measure BLAKE3 duplicates & junk.",
                                    )
                                    .font(regular_font(11.0))
                                    .color(p.text_muted),
                                );
                            }
                        });
                    });
                });

                ui.add_space(16.0);

                // ── PER-DRIVE iOS SEGMENTED STORAGE OVERVIEW ───────────────────
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Storage overview")
                            .font(semibold_font(14.5))
                            .color(p.text_primary),
                    );
                    if drive_scanning {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Live categorizing drives ({} files indexed)...",
                                agg.scanned_files
                            ))
                            .font(mono_font(11.0))
                            .color(p.accent_text),
                        );
                    }
                });
                ui.add_space(6.0);

                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    if drive_snaps.is_empty() {
                        ui.label(
                            RichText::new("Enumerating mounted Windows volumes...")
                                .font(regular_font(12.5))
                                .color(p.text_muted),
                        );
                    } else {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        for (idx, (d, snap)) in drive_snaps.iter().enumerate() {
                            if idx > 0 {
                                let (sep, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 1.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(sep, CornerRadius::ZERO, p.divider);
                            }

                            ui.push_id(("drive_card", &d.letter), |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;

                                    // Drive Header Line
                                    ui.horizontal(|ui| {
                                        let (ic_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(18.0),
                                            Sense::hover(),
                                        );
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

                                        {
                                            let hp = d.health_percent();
                                            let hl = d.health_label();
                                            let hc = health_color(p, hl);
                                            Frame::new()
                                                .fill(p.solid_fill)
                                                .stroke(Stroke::new(1.0_f32, hc))
                                                .corner_radius(CornerRadius::same(5))
                                                .inner_margin(Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(format!("{hl} {hp}%"))
                                                            .font(semibold_font(10.5))
                                                            .color(hc),
                                                    );
                                                });
                                        }
                                        if snap.is_scanning {
                                            ui.label(
                                                RichText::new("Scanning...")
                                                    .font(mono_font(10.5))
                                                    .color(p.accent_text),
                                            );
                                        } else if snap.is_complete && snap.scanned_files > 0 {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} files",
                                                    snap.scanned_files
                                                ))
                                                .font(mono_font(10.5))
                                                    .color(p.text_muted),
                                            );
                                        }

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if fluent_table_action_button(ui, p, "Open")
                                                    .on_hover_text(format!(
                                                        "Open {} in File Explorer",
                                                        d.letter
                                                    ))
                                                    .clicked()
                                                {
                                                    reveal_in_explorer(&d.root);
                                                }

                                                if !snap.has_data && !snap.is_scanning {
                                                    if fluent_table_action_button(ui, p, "Scan")
                                                        .clicked()
                                                    {
                                                        single_drive_trigger = Some((
                                                            d.letter.clone(),
                                                            d.root.clone(),
                                                        ));
                                                    }
                                                }

                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}%",
                                                        d.used_percent()
                                                    ))
                                                    .font(semibold_font(12.5))
                                                    .color(if d.used_percent() >= 90 {
                                                        p.danger
                                                    } else {
                                                        p.text_primary
                                                    }),
                                                );
                                                ui.add_space(6.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} used  •  {} free of {}",
                                                        format_bytes(d.used_bytes()),
                                                        format_bytes(d.free_bytes),
                                                        format_bytes(d.total_bytes)
                                                    ))
                                                    .font(mono_font(11.0))
                                                    .color(p.text_muted),
                                                );
                                            },
                                        );
                                    });

                                    // Per-Drive iOS Multi-Segment Progress Bar (11px rounded capsule)
                                    let segs = [
                                        StorageSegment {
                                            color: p.seg_apps,
                                            bytes: snap.apps_bytes,
                                        },
                                        StorageSegment {
                                            color: p.seg_videos,
                                            bytes: snap.videos_bytes,
                                        },
                                        StorageSegment {
                                            color: p.seg_audio,
                                            bytes: snap.audio_bytes,
                                        },
                                        StorageSegment {
                                            color: p.seg_photos,
                                            bytes: snap.photos_bytes,
                                        },
                                        StorageSegment {
                                            color: p.seg_docs,
                                            bytes: snap.docs_archives_bytes,
                                        },
                                        StorageSegment {
                                            color: p.seg_system,
                                            bytes: snap.system_other_bytes,
                                        },
                                    ];
                                    paint_ios_segmented_bar(
                                        ui,
                                        p,
                                        ("ios_drive_bar", &d.letter),
                                        d.total_bytes,
                                        &segs,
                                        11.0,
                                    );

                                    // Per-Drive Category Breakdown Legend Chips
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(14.0, 3.0);
                                        for (col, name, val) in [
                                            (p.seg_apps, "Apps", snap.apps_bytes),
                                            (p.seg_videos, "Videos", snap.videos_bytes),
                                            (p.seg_audio, "Music", snap.audio_bytes),
                                            (p.seg_photos, "Photos", snap.photos_bytes),
                                            (p.seg_docs, "Docs/Archives", snap.docs_archives_bytes),
                                            (
                                                p.seg_system,
                                                if snap.has_data {
                                                    "System/Other"
                                                } else {
                                                    "Used (unscanned)"
                                                },
                                                snap.system_other_bytes,
                                            ),
                                        ] {
                                            if val > 0 {
                                                render_storage_legend_chip(
                                                    ui,
                                                    p,
                                                    col,
                                                    name,
                                                    &format_bytes(val),
                                                );
                                            }
                                        }
                                    });
                                });
                            });
                        }
                    }
                });

                ui.add_space(16.0);

                // ── QUICK ACTIONS GRID ─────────────────────────────────────────
                ui.label(
                    RichText::new("Quick actions")
                        .font(semibold_font(14.5))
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

        if trigger_all_drives {
            self.trigger_all_drives_breakdown();
        }
        if stop_drives {
            self.stop_drive_breakdown();
        }
        if let Some((letter, root)) = single_drive_trigger {
            self.trigger_single_drive_breakdown(&letter, root);
        }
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

        let avail_h = ui.available_height().max(120.0);
        solid_table_frame(ui, p, |ui| {
            ui.set_min_height(avail_h);
            render_aligned_table_header(ui, p, "SIZE / TYPE", "ITEM  →  DESTINATION", false);

            let body_h = (avail_h - 34.0).max(80.0);

            if !self.log.is_empty() {
                let total = self.log.len();
                egui::ScrollArea::vertical()
                    .max_height(body_h)
                    .auto_shrink([false; 2])
                    .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for i in range {
                            let entry = &self.log[i];
                            let col = if entry.is_error { p.danger } else { p.success };
                            render_virtual_aligned_row(
                                ui,
                                p,
                                i,
                                entry.tag,
                                col,
                                &entry.source,
                                &entry.target,
                                None,
                            );
                        }
                    });
            } else if self.scan.moves.is_empty() {
                render_empty_table_state(
                    ui,
                    p,
                    body_h,
                    "Everything in this folder is cleanly organized.",
                );
            } else {
                let total = self.scan.moves.len();
                let root = self.target_dir.clone();
                egui::ScrollArea::vertical()
                    .max_height(body_h)
                    .auto_shrink([false; 2])
                    .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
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
                            render_virtual_aligned_row(
                                ui,
                                p,
                                i,
                                &tag,
                                p.accent_text,
                                name,
                                &rel,
                                Some((&item.from, "Show")),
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
                    if busy {
                        "Analyzing..."
                    } else {
                        "Recalculate Sizes"
                    },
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
                            for (idx, stat) in items.iter().enumerate() {
                                ui.push_id(("sz_row", idx), |ui| {
                                    let pct =
                                        (stat.bytes as f64 / denom_bytes as f64 * 100.0) as f32;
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
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if fluent_table_action_button(ui, p, "Open")
                                                            .clicked()
                                                        {
                                                            reveal_in_explorer(&stat.path);
                                                        }
                                                        ui.add_space(8.0);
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
                                });
                            }

                            if self.sizes_scope == SizesScope::AllFolders
                                && rep.loose_root_files > 0
                            {
                                let pct = (rep.loose_root_bytes as f64 / denom_bytes as f64
                                    * 100.0) as f32;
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
                match self.clean_view {
                    CleanSubView::Duplicates => {
                        render_aligned_table_header(
                            ui,
                            p,
                            "SIZE",
                            "ORIGINAL & REDUNDANT COPIES (256-BIT BLAKE3)",
                            true,
                        );
                        let body_h = (avail_h - 34.0).max(80.0);
                        if rep.duplicate_groups.is_empty() {
                            render_empty_table_state(ui, p, body_h, "No duplicate files found.");
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    ui.add_space(6.0);
                                    for (g_idx, g) in rep.duplicate_groups.iter().enumerate() {
                                        ui.push_id(("dup_grp", g_idx), |ui| {
                                            Frame::new()
                                                .fill(p.table_row_alt)
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(14, 8))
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
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if fluent_table_action_button(
                                                                    ui, p, "Show",
                                                                )
                                                                .clicked()
                                                                {
                                                                    reveal_in_explorer(&g.original);
                                                                }
                                                            },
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
                                                    for (d_idx, dup) in
                                                        g.duplicates.iter().enumerate()
                                                    {
                                                        ui.push_id(d_idx, |ui| {
                                                            ui.horizontal(|ui| {
                                                                let max_lbl = (ui.available_width()
                                                                    - 68.0)
                                                                    .max(80.0);
                                                                ui.allocate_ui(
                                                                    Vec2::new(max_lbl, 22.0),
                                                                    |ui| {
                                                                        ui.add(
                                                                            egui::Label::new(
                                                                                RichText::new(
                                                                                    format!(
                                                                                        "COPY   {}",
                                                                                        dup.display()
                                                                                    ),
                                                                                )
                                                                                .font(mono_font(
                                                                                    11.5,
                                                                                ))
                                                                                .color(
                                                                                    p.text_secondary,
                                                                                ),
                                                                            )
                                                                            .truncate(),
                                                                        );
                                                                    },
                                                                );
                                                                ui.with_layout(
                                                                    egui::Layout::right_to_left(
                                                                        egui::Align::Center,
                                                                    ),
                                                                    |ui| {
                                                                        if fluent_table_action_button(
                                                                            ui, p, "Show",
                                                                        )
                                                                        .clicked()
                                                                        {
                                                                            reveal_in_explorer(dup);
                                                                        }
                                                                    },
                                                                );
                                                            });
                                                        });
                                                    }
                                                });
                                        });
                                    }
                                });
                        }
                    }
                    CleanSubView::Junk => {
                        render_aligned_table_header(ui, p, "SIZE", "TEMP / JUNK FILE PATH", true);
                        let body_h = (avail_h - 34.0).max(80.0);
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
                                .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let item = &rep.junk_files[i];
                                        let sz = format_bytes(item.size_bytes);
                                        let p_str = item.path.display().to_string();
                                        render_virtual_aligned_row(
                                            ui,
                                            p,
                                            i,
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
                        render_aligned_table_header(
                            ui,
                            p,
                            "STATE",
                            "EMPTY DIRECTORY PATH",
                            true,
                        );
                        let body_h = (avail_h - 34.0).max(80.0);
                        if rep.empty_dirs.is_empty() {
                            render_empty_table_state(ui, p, body_h, "No empty folders detected.");
                        } else {
                            let total = rep.empty_dirs.len();
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let dir = &rep.empty_dirs[i];
                                        let p_str = dir.display().to_string();
                                        render_virtual_aligned_row(
                                            ui,
                                            p,
                                            i,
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
                        render_aligned_table_header(
                            ui,
                            p,
                            "SIZE",
                            "LARGEST FILES IN FOLDER",
                            true,
                        );
                        let body_h = (avail_h - 34.0).max(80.0);
                        if rep.largest_files.is_empty() {
                            render_empty_table_state(ui, p, body_h, "Folder contains no files.");
                        } else {
                            let total = rep.largest_files.len();
                            egui::ScrollArea::vertical()
                                .max_height(body_h)
                                .auto_shrink([false; 2])
                                .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for i in range {
                                        let f = &rep.largest_files[i];
                                        let sz = format_bytes(f.size_bytes);
                                        let p_str = f.path.display().to_string();
                                        render_virtual_aligned_row(
                                            ui,
                                            p,
                                            i,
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
                let body_h = (avail_h - 34.0).max(80.0);

                match self.video_view {
                    VideoSubView::Hotspots => {
                        render_aligned_table_header(
                            ui,
                            p,
                            "TOTAL SIZE",
                            "VIDEO DIRECTORY HOTSPOT",
                            true,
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
                            .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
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
                                    render_virtual_aligned_row(
                                        ui,
                                        p,
                                        i,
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
                        render_aligned_table_header(
                            ui,
                            p,
                            "FILE SIZE",
                            "VIDEO FILE PATH",
                            true,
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
                            .show_rows(ui, TABLE_ROW_HEIGHT, total, |ui, range| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for i in range {
                                    let v = filtered[i];
                                    let sz = format_bytes(v.size_bytes);
                                    let label = format!("[{}]  {}", v.drive, v.path.display());
                                    render_virtual_aligned_row(
                                        ui,
                                        p,
                                        i,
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

    // ── VIEW 6: WINDOWS 11 FLUENT SETTINGS CONFIGURATION ───────────────────────

    fn render_settings_view(&mut self, ui: &mut egui::Ui, p: &FluentPalette) {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new("Settings")
                            .font(bold_font(22.0))
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new("APPEARANCE, TARGET FOLDER & ENGINE CONFIGURATION")
                            .font(semibold_font(10.5))
                            .color(p.text_muted),
                    );
                });

                ui.add_space(14.0);

                // 1. Appearance & Material Theme
                ui.label(
                    RichText::new("Appearance")
                        .font(semibold_font(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Windows 11 Fluent Mica Material")
                                    .font(semibold_font(13.0))
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Switch between Dark Mica and Light Mica window backdrops",
                                )
                                .font(regular_font(12.0))
                                .color(p.text_muted),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_pill_tab(
                                ui,
                                p,
                                "Light Mica",
                                self.config.theme == GlassTheme::WhiteGlass,
                            )
                            .clicked()
                            {
                                self.config.theme = GlassTheme::WhiteGlass;
                                let _ = self.config.save();
                                self.applied_dwm_theme = None;
                            }
                            if fluent_pill_tab(
                                ui,
                                p,
                                "Dark Mica",
                                self.config.theme == GlassTheme::BlackGlass,
                            )
                            .clicked()
                            {
                                self.config.theme = GlassTheme::BlackGlass;
                                let _ = self.config.save();
                                self.applied_dwm_theme = None;
                            }
                        });
                    });
                });

                ui.add_space(14.0);

                // 2. Default Target Directory
                ui.label(
                    RichText::new("Default folder")
                        .font(semibold_font(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(
                        RichText::new(if self.using_default_folder {
                            "Pinned default folder (persisted in beecleaner.config.json)"
                        } else {
                            "Auto-pickup mode (uses the folder where BeeCleaner.exe is placed)"
                        })
                        .font(semibold_font(12.5))
                        .color(p.text_primary),
                    );

                    Frame::new()
                        .fill(p.table_bg)
                        .stroke(Stroke::new(1.0_f32, p.solid_border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.target_dir.display().to_string())
                                        .font(mono_font(12.0))
                                        .color(p.text_primary),
                                )
                                .truncate(),
                            );
                        });

                    ui.horizontal(|ui| {
                        if primary_fluent_cta(
                            ui,
                            p,
                            "Choose Default Folder",
                            Vec2::new(164.0, 31.0),
                            true,
                        )
                        .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_directory(&self.target_dir)
                                .pick_folder()
                            {
                                self.config.default_folder = Some(folder.clone());
                                let _ = self.config.save();
                                self.set_target_directory(folder, true);
                            }
                        }

                        if fluent_button(
                            ui,
                            p,
                            "Reset to Auto (.exe folder)",
                            Vec2::new(178.0, 31.0),
                            self.using_default_folder,
                        )
                        .clicked()
                        {
                            self.config.default_folder = None;
                            let _ = self.config.save();
                            let (dir, is_def) = self.config.resolve_target_dir();
                            self.set_target_directory(dir, is_def);
                        }
                    });
                });

                ui.add_space(14.0);

                // 3. Sorting & Scanner Preferences
                ui.label(
                    RichText::new("Sorting & storage engine")
                        .font(semibold_font(14.0))
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 12.0;

                    let mut save_needed = false;
                    let mut rescan_sort = false;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Group files into extension subfolders")
                                    .font(semibold_font(12.5))
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Organize into Category\\ext\\ (e.g. Images\\png\\) instead of flat Category\\",
                                )
                                .font(regular_font(11.5))
                                .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_toggle_switch(
                                ui,
                                p,
                                &mut self.config.group_by_extension_subfolder,
                                "",
                            ) {
                                save_needed = true;
                                rescan_sort = true;
                            }
                        });
                    });

                    let (s1, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(s1, CornerRadius::ZERO, p.divider);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Organize loose subfolders")
                                    .font(semibold_font(12.5))
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Move non-category folders into matching parent categories or Folders\\",
                                )
                                .font(regular_font(11.5))
                                .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_toggle_switch(
                                ui,
                                p,
                                &mut self.config.organize_subfolders,
                                "",
                            ) {
                                save_needed = true;
                                rescan_sort = true;
                            }
                        });
                    });

                    let (s2, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(s2, CornerRadius::ZERO, p.divider);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(
                                    "Auto-analyze iOS drive category bars on startup",
                                )
                                .font(semibold_font(12.5))
                                .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Compute Apps, Videos, Music, Photos & Docs segments across drives in the background",
                                )
                                .font(regular_font(11.5))
                                .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_toggle_switch(
                                ui,
                                p,
                                &mut self.config.auto_analyze_drives,
                                "",
                            ) {
                                save_needed = true;
                                if self.config.auto_analyze_drives {
                                    self.trigger_all_drives_breakdown();
                                }
                            }
                        });
                    });

                    let (s3, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(s3, CornerRadius::ZERO, p.divider);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Skip Windows system directories")
                                    .font(semibold_font(12.5))
                                    .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Skip $Recycle.Bin, System Volume Information, WinSxS & Recovery during drive scans",
                                )
                                .font(regular_font(11.5))
                                .color(p.text_muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_toggle_switch(ui, p, &mut self.config.skip_system_dirs, "") {
                                save_needed = true;
                            }
                        });
                    });

                    if save_needed {
                        let _ = self.config.save();
                    }
                    if rescan_sort {
                        self.trigger_sort_scan(true);
                    }
                });

                ui.add_space(14.0);

                // 4. Engine Diagnostics Footer Card
                frosted_card(ui, p, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(format!(
                                    "BeeCleaner v{}  •  {} Parallel Worker Threads",
                                    env!("CARGO_PKG_VERSION"),
                                    worker_pool_size()
                                ))
                                .font(semibold_font(12.5))
                                .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(
                                    "Win32 FindFirstFileExW (LARGE_FETCH, zero-alloc UTF-16) • 256-bit BLAKE3 • SHOpenFolderAndSelectItems",
                                )
                                .font(mono_font(11.0))
                                .color(p.text_muted),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if fluent_button(
                                ui,
                                p,
                                "Open Config Folder",
                                Vec2::new(136.0, 29.0),
                                true,
                            )
                            .clicked()
                            {
                                reveal_in_explorer(&AppConfig::exe_dir());
                            }
                        });
                    });
                });
            });
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// PIXEL-ALIGNED COMPACT SOLID-SURFACE TABLE PRIMITIVES (34px Rows, Zero Overlap)
// ─────────────────────────────────────────────────────────────────────────────

fn render_aligned_table_header(
    ui: &mut egui::Ui,
    p: &FluentPalette,
    col1_title: &'static str,
    col2_title: &'static str,
    has_action_col: bool,
) {
    let header_h = 33.0;
    let total_w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, header_h), Sense::hover());

    ui.painter().rect_filled(
        rect,
        CornerRadius {
            nw: 10,
            ne: 10,
            sw: 0,
            se: 0,
        },
        p.table_header_bg,
    );

    let inner = rect.shrink2(Vec2::new(14.0, 0.0));
    let cy = inner.center().y;

    // Column 1: Right-aligned on exact same vertical axis as row sizes
    let col1_right = inner.left() + TABLE_COL_TAG_W;
    ui.painter().text(
        egui::Pos2::new(col1_right, cy),
        egui::Align2::RIGHT_CENTER,
        col1_title,
        semibold_font(10.5),
        p.text_muted,
    );

    // Column 2: Left-aligned after fixed gutter
    let col2_left = col1_right + TABLE_COL_GAP;
    ui.painter().text(
        egui::Pos2::new(col2_left, cy),
        egui::Align2::LEFT_CENTER,
        col2_title,
        semibold_font(10.5),
        p.text_muted,
    );

    // Column 3: Optional right-aligned ACTION header directly above 56×22 Show/Open pill
    if has_action_col {
        ui.painter().text(
            egui::Pos2::new(inner.right(), cy),
            egui::Align2::RIGHT_CENTER,
            "ACTION",
            semibold_font(10.5),
            p.text_muted,
        );
    }

    let (sep, _) = ui.allocate_exact_size(Vec2::new(total_w, 1.0), Sense::hover());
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
fn render_virtual_aligned_row(
    ui: &mut egui::Ui,
    p: &FluentPalette,
    row_idx: usize,
    tag: &str,
    tag_color: Color32,
    primary: &str,
    secondary: &str,
    action: Option<(&std::path::Path, &'static str)>,
) {
    ui.push_id(("vrow", row_idx), |ui| {
        let row_w = ui.available_width();
        let (row_rect, row_resp) =
            ui.allocate_exact_size(Vec2::new(row_w, TABLE_ROW_HEIGHT), Sense::hover());

        if !ui.is_rect_visible(row_rect) {
            return;
        }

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

        let inner = row_rect.shrink2(Vec2::new(14.0, 0.0));
        let cy = inner.center().y;

        // Column 1: Right-aligned Size / Tag
        let col1_right = inner.left() + TABLE_COL_TAG_W;
        ui.painter().text(
            egui::Pos2::new(col1_right, cy),
            egui::Align2::RIGHT_CENTER,
            tag,
            mono_font(11.5),
            tag_color,
        );

        // Column 3 reserve (62px right-aligned slot for 56×22 action button)
        let action_reserve = if action.is_some() {
            TABLE_COL_ACTION_W + 12.0
        } else {
            0.0
        };

        let col2_left = col1_right + TABLE_COL_GAP;
        let col2_right = (inner.right() - action_reserve).max(col2_left + 60.0);
        let text_rect = egui::Rect::from_min_max(
            egui::Pos2::new(col2_left, row_rect.top() + 4.0),
            egui::Pos2::new(col2_right, row_rect.bottom() - 4.0),
        );

        let mut text_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );

        if secondary.is_empty() {
            text_ui.add(
                egui::Label::new(
                    RichText::new(primary)
                        .font(mono_font(11.5))
                        .color(p.text_primary),
                )
                .truncate(),
            );
        } else {
            let total_text_w = text_rect.width();
            let p_w = (total_text_w * 0.44).min(240.0);
            let s_w = (total_text_w - p_w - 24.0).max(60.0);
            text_ui.allocate_ui(Vec2::new(p_w, 22.0), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(primary)
                            .font(mono_font(11.5))
                            .color(p.text_primary),
                    )
                    .truncate(),
                );
            });
            text_ui.label(
                RichText::new("→")
                    .font(regular_font(11.5))
                    .color(p.text_muted),
            );
            text_ui.allocate_ui(Vec2::new(s_w, 22.0), |ui| {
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

        // Column 3: Vertically centered 56×22 action pill (6px top + 22px btn + 6px bottom = 34px)
        if let Some((path, btn_label)) = action {
            let btn_rect = egui::Rect::from_center_size(
                egui::Pos2::new(inner.right() - 28.0, cy),
                Vec2::new(56.0, 22.0),
            );
            let mut btn_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(btn_rect)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            if fluent_table_action_button(&mut btn_ui, p, btn_label).clicked() {
                reveal_in_explorer(path);
            }
        }
    });
}

fn health_color(p: &FluentPalette, label: &str) -> Color32 {
    match label {
        "Healthy" => p.success,
        "Unhealthy" | "Low space" => p.danger,
        _ => p.accent_text,
    }
}
