use crate::blake3::{full_file_blake3, partial_file_blake3, OUT_LEN};
use crate::config::AppConfig;
use crate::sorter::{is_parent_category, is_video_extension};
use crate::win_fs::for_each_dir_entry;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

pub use crate::win_fs::{enumerate_system_drives, DriveInfo};

// ─────────────────────────────────────────────────────────────────────────────
// SHARED ATOMIC TELEMETRY & CANCELLATION TOKEN
// ─────────────────────────────────────────────────────────────────────────────

pub const STAGE_ENUMERATING: usize = 0;
pub const STAGE_BLAKE3_PREFILTER: usize = 1;
pub const STAGE_BLAKE3_FULL: usize = 2;
pub const STAGE_AGGREGATING: usize = 3;

pub struct LiveScanProgress {
    pub scanned_files: AtomicU64,
    pub scanned_bytes: AtomicU64,
    pub matched_items: AtomicU64,
    pub matched_bytes: AtomicU64,
    pub stage: AtomicUsize,
    pub cancel: AtomicBool,
    pub started_at: Instant,
}

impl Default for LiveScanProgress {
    fn default() -> Self {
        Self {
            scanned_files: AtomicU64::new(0),
            scanned_bytes: AtomicU64::new(0),
            matched_items: AtomicU64::new(0),
            matched_bytes: AtomicU64::new(0),
            stage: AtomicUsize::new(STAGE_ENUMERATING),
            cancel: AtomicBool::new(false),
            started_at: Instant::now(),
        }
    }
}

impl LiveScanProgress {
    #[inline]
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn stage_label(&self) -> &'static str {
        match self.stage.load(Ordering::Relaxed) {
            STAGE_ENUMERATING => "Enumerating file tree (Win32 FindFirstFileEx)",
            STAGE_BLAKE3_PREFILTER => "Pre-filtering 8 KB BLAKE3 fingerprints",
            STAGE_BLAKE3_FULL => "Verifying 256-bit BLAKE3 content digests",
            _ => "Aggregating storage snapshot",
        }
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.started_at.elapsed().as_secs_f64()
    }
}

fn worker_pool_size() -> usize {
    thread::available_parallelism()
        .map(|n| n.get().clamp(2, 16))
        .unwrap_or(8)
}

// ─────────────────────────────────────────────────────────────────────────────
// 1. PARALLEL FOLDER & SORTED CATEGORY SIZE ANALYZER
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct CategorySizeStat {
    pub category: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
    pub is_sorted_category: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FolderSizeReport {
    pub categories: Vec<CategorySizeStat>,
    pub all_folders: Vec<CategorySizeStat>,
    pub loose_root_bytes: u64,
    pub loose_root_files: u64,
    pub total_sorted_bytes: u64,
    pub total_sorted_files: u64,
    pub total_dir_bytes: u64,
    pub total_dir_files: u64,
    pub elapsed_ms: u128,
}

pub fn calculate_sorted_folder_sizes(target_dir: &Path) -> FolderSizeReport {
    let start = Instant::now();
    let mut subdirs: Vec<(String, PathBuf, bool)> = Vec::new();
    let mut loose_root_bytes = 0_u64;
    let mut loose_root_files = 0_u64;

    let _ = for_each_dir_entry(target_dir, |entry| {
        if entry.is_reparse_point {
            return;
        }
        if entry.is_dir {
            let name = entry.name.to_string_lossy().to_string();
            let is_cat = is_parent_category(&name);
            subdirs.push((name, target_dir.join(&entry.name), is_cat));
        } else {
            loose_root_bytes += entry.size_bytes;
            loose_root_files += 1;
        }
    });

    let cursor = Arc::new(AtomicUsize::new(0));
    let subdirs_arc = Arc::new(subdirs);
    let workers = worker_pool_size().min(subdirs_arc.len().max(1));
    let mut handles = Vec::with_capacity(workers);

    for _ in 0..workers {
        let idx = Arc::clone(&cursor);
        let items = Arc::clone(&subdirs_arc);
        handles.push(thread::spawn(move || {
            let mut local = Vec::new();
            loop {
                let i = idx.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                let (ref name, ref path, is_cat) = items[i];
                let (bytes, files) = dir_size_fast(path);
                local.push(CategorySizeStat {
                    category: name.clone(),
                    path: path.clone(),
                    bytes,
                    files,
                    is_sorted_category: is_cat,
                });
            }
            local
        }));
    }

    let mut all_folders: Vec<CategorySizeStat> = Vec::with_capacity(subdirs_arc.len());
    for h in handles {
        if let Ok(mut part) = h.join() {
            all_folders.append(&mut part);
        }
    }
    all_folders.sort_by(|a, b| b.bytes.cmp(&a.bytes));

    let categories: Vec<CategorySizeStat> = all_folders
        .iter()
        .filter(|c| c.is_sorted_category)
        .cloned()
        .collect();

    let total_sorted_bytes = categories.iter().map(|c| c.bytes).sum();
    let total_sorted_files = categories.iter().map(|c| c.files).sum();
    let folders_bytes: u64 = all_folders.iter().map(|c| c.bytes).sum();
    let folders_files: u64 = all_folders.iter().map(|c| c.files).sum();

    FolderSizeReport {
        categories,
        all_folders,
        loose_root_bytes,
        loose_root_files,
        total_sorted_bytes,
        total_sorted_files,
        total_dir_bytes: folders_bytes + loose_root_bytes,
        total_dir_files: folders_files + loose_root_files,
        elapsed_ms: start.elapsed().as_millis(),
    }
}

fn dir_size_fast(root: &Path) -> (u64, u64) {
    let mut total_bytes = 0_u64;
    let mut total_files = 0_u64;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let _ = for_each_dir_entry(&dir, |entry| {
            if entry.is_reparse_point {
                return;
            }
            if entry.is_dir {
                stack.push(dir.join(entry.name));
            } else {
                total_bytes += entry.size_bytes;
                total_files += 1;
            }
        });
    }
    (total_bytes, total_files)
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. DEEP FOLDER CLEANER (3-Stage Parallel BLAKE3 Duplicates, Temp/Junk, Empty)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub size_bytes: u64,
    pub blake3_short: String,
    pub original: PathBuf,
    pub duplicates: Vec<PathBuf>,
}

impl DuplicateGroup {
    pub fn wasted_bytes(&self) -> u64 {
        self.size_bytes * (self.duplicates.len() as u64)
    }
}

#[derive(Debug, Clone)]
pub struct FileStatEntry {
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DeepCleanReport {
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub duplicate_wasted_bytes: u64,
    pub junk_files: Vec<FileStatEntry>,
    pub junk_bytes: u64,
    pub empty_dirs: Vec<PathBuf>,
    pub largest_files: Vec<FileStatEntry>,
    pub scanned_files: usize,
    pub scanned_bytes: u64,
    pub elapsed_ms: u128,
}

impl DeepCleanReport {
    pub fn potential_cleanup_bytes(&self) -> u64 {
        self.duplicate_wasted_bytes + self.junk_bytes
    }
}

pub fn is_junk_or_temp_file(path: &Path, size_bytes: u64) -> bool {
    if size_bytes == 0 {
        return true;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower_name = name.to_ascii_lowercase();
    if matches!(lower_name.as_str(), "thumbs.db" | ".ds_store" | "desktop.ini.bak")
        || lower_name.starts_with("~$")
    {
        return true;
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        return matches!(
            ext.to_ascii_lowercase().as_str(),
            "tmp" | "temp" | "crdownload" | "part" | "bak" | "old" | "dmp" | "chk"
        );
    }
    false
}

pub fn analyze_deep_clean(root: &Path, progress: &LiveScanProgress) -> DeepCleanReport {
    let start = Instant::now();
    progress.stage.store(STAGE_ENUMERATING, Ordering::Relaxed);

    let mut all_files: Vec<FileStatEntry> = Vec::new();
    let mut empty_dirs: Vec<PathBuf> = Vec::new();

    collect_folder_tree(root, true, progress, &mut all_files, &mut empty_dirs);

    let scanned_files = all_files.len();
    let scanned_bytes = progress.scanned_bytes.load(Ordering::Relaxed);
    let mut junk_files = Vec::new();
    let mut junk_bytes = 0_u64;
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();

    for f in &all_files {
        if progress.is_cancelled() {
            break;
        }
        if AppConfig::is_protected_file(&f.path) {
            continue;
        }
        if is_junk_or_temp_file(&f.path, f.size_bytes) {
            junk_bytes += f.size_bytes;
            junk_files.push(f.clone());
        }
        if f.size_bytes > 0 {
            by_size.entry(f.size_bytes).or_default().push(f.path.clone());
        }
    }

    let size_groups: Vec<(u64, Vec<PathBuf>)> = by_size
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .collect();

    let mut duplicate_groups = find_duplicates_parallel_blake3(size_groups, progress);
    progress.stage.store(STAGE_AGGREGATING, Ordering::Relaxed);

    duplicate_groups.sort_by(|a, b| b.wasted_bytes().cmp(&a.wasted_bytes()));
    let duplicate_wasted_bytes = duplicate_groups.iter().map(|g| g.wasted_bytes()).sum();

    junk_files.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

    let mut largest_files = all_files;
    largest_files.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    largest_files.truncate(100);

    DeepCleanReport {
        duplicate_groups,
        duplicate_wasted_bytes,
        junk_files,
        junk_bytes,
        empty_dirs,
        largest_files,
        scanned_files,
        scanned_bytes,
        elapsed_ms: start.elapsed().as_millis(),
    }
}

fn collect_folder_tree(
    dir: &Path,
    is_root: bool,
    progress: &LiveScanProgress,
    files: &mut Vec<FileStatEntry>,
    empty_dirs: &mut Vec<PathBuf>,
) -> bool {
    if progress.is_cancelled() {
        return false;
    }

    let mut child_dirs: Vec<PathBuf> = Vec::new();
    let mut batch_files = 0_u64;
    let mut batch_bytes = 0_u64;
    let mut has_live_children = false;

    let res = for_each_dir_entry(dir, |entry| {
        if entry.is_reparse_point {
            has_live_children = true;
            return;
        }
        let path = dir.join(entry.name);
        if entry.is_dir {
            child_dirs.push(path);
        } else {
            has_live_children = true;
            batch_files += 1;
            batch_bytes += entry.size_bytes;
            files.push(FileStatEntry {
                path,
                size_bytes: entry.size_bytes,
            });
        }
    });

    if res.is_err() {
        return false;
    }

    if batch_files > 0 {
        progress
            .scanned_files
            .fetch_add(batch_files, Ordering::Relaxed);
        progress
            .scanned_bytes
            .fetch_add(batch_bytes, Ordering::Relaxed);
    }

    for sub in child_dirs {
        if collect_folder_tree(&sub, false, progress, files, empty_dirs) {
            has_live_children = true;
        }
    }

    if !is_root && !has_live_children && !progress.is_cancelled() {
        empty_dirs.push(dir.to_path_buf());
    }
    has_live_children
}

fn short_hex(digest: &[u8; OUT_LEN]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5]
    )
}

fn find_duplicates_parallel_blake3(
    size_groups: Vec<(u64, Vec<PathBuf>)>,
    progress: &LiveScanProgress,
) -> Vec<DuplicateGroup> {
    if size_groups.is_empty() || progress.is_cancelled() {
        return Vec::new();
    }

    // Separate small files (<= 8 KB, skip straight to full BLAKE3) and larger files (> 8 KB, 8 KB pre-filter)
    let mut full_candidates: Vec<(u64, PathBuf)> = Vec::new();
    let mut prefilter_tasks: Vec<(u64, PathBuf)> = Vec::new();

    for (size, paths) in size_groups {
        if size <= 8192 {
            for p in paths {
                full_candidates.push((size, p));
            }
        } else {
            for p in paths {
                prefilter_tasks.push((size, p));
            }
        }
    }

    // Stage 2: Parallel 8 KB Head+Tail BLAKE3 Pre-filter across CPU worker pool
    if !prefilter_tasks.is_empty() && !progress.is_cancelled() {
        progress
            .stage
            .store(STAGE_BLAKE3_PREFILTER, Ordering::Relaxed);

        let tasks_arc = Arc::new(prefilter_tasks);
        let cursor = Arc::new(AtomicUsize::new(0));
        let workers = worker_pool_size().min(tasks_arc.len().max(1));

        let partial_results: Vec<(u64, [u8; OUT_LEN], PathBuf)> = thread::scope(|s| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let tasks = Arc::clone(&tasks_arc);
                let idx = Arc::clone(&cursor);
                handles.push(s.spawn(move || {
                    let mut out = Vec::new();
                    loop {
                        if progress.is_cancelled() {
                            break;
                        }
                        let i = idx.fetch_add(1, Ordering::Relaxed);
                        if i >= tasks.len() {
                            break;
                        }
                        let (size, ref path) = tasks[i];
                        if let Ok(fp) = partial_file_blake3(path, size) {
                            out.push((size, fp, path.clone()));
                        }
                    }
                    out
                }));
            }

            let mut merged = Vec::new();
            for h in handles {
                if let Ok(mut v) = h.join() {
                    merged.append(&mut v);
                }
            }
            merged
        });

        let mut partial_buckets: HashMap<(u64, [u8; OUT_LEN]), Vec<PathBuf>> = HashMap::new();
        for (size, fp, path) in partial_results {
            partial_buckets.entry((size, fp)).or_default().push(path);
        }

        for ((size, _), bucket) in partial_buckets {
            if bucket.len() > 1 {
                for p in bucket {
                    full_candidates.push((size, p));
                }
            }
        }
    }

    if full_candidates.is_empty() || progress.is_cancelled() {
        return Vec::new();
    }

    // Stage 3: Parallel 256-bit Streaming BLAKE3 Verification across CPU worker pool
    progress.stage.store(STAGE_BLAKE3_FULL, Ordering::Relaxed);

    let full_arc = Arc::new(full_candidates);
    let cursor = Arc::new(AtomicUsize::new(0));
    let workers = worker_pool_size().min(full_arc.len().max(1));

    let full_results: Vec<(u64, [u8; OUT_LEN], PathBuf)> = thread::scope(|s| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let tasks = Arc::clone(&full_arc);
            let idx = Arc::clone(&cursor);
            handles.push(s.spawn(move || {
                let mut out = Vec::new();
                loop {
                    if progress.is_cancelled() {
                        break;
                    }
                    let i = idx.fetch_add(1, Ordering::Relaxed);
                    if i >= tasks.len() {
                        break;
                    }
                    let (size, ref path) = tasks[i];
                    if let Ok(Some(digest)) = full_file_blake3(path, &progress.cancel) {
                        out.push((size, digest, path.clone()));
                    }
                }
                out
            }));
        }

        let mut merged = Vec::new();
        for h in handles {
            if let Ok(mut v) = h.join() {
                merged.append(&mut v);
            }
        }
        merged
    });

    let mut exact_buckets: HashMap<(u64, [u8; OUT_LEN]), Vec<PathBuf>> = HashMap::new();
    for (size, digest, path) in full_results {
        exact_buckets.entry((size, digest)).or_default().push(path);
    }

    let mut groups = Vec::new();
    for ((size, digest), mut identical) in exact_buckets {
        if identical.len() > 1 {
            identical.sort();
            let original = identical.remove(0);
            let dup_count = identical.len() as u64;
            progress
                .matched_items
                .fetch_add(dup_count, Ordering::Relaxed);
            progress
                .matched_bytes
                .fetch_add(size * dup_count, Ordering::Relaxed);
            groups.push(DuplicateGroup {
                size_bytes: size,
                blake3_short: short_hex(&digest),
                original,
                duplicates: identical,
            });
        }
    }

    groups
}

/// Asynchronous cleanup helper for removing duplicate copies, junk files, or empty directories off the UI thread.
pub fn delete_paths_batch(files: Vec<PathBuf>, dirs: Vec<PathBuf>) -> (usize, Vec<String>) {
    let mut removed = 0_usize;
    let mut errors = Vec::new();

    for f in files {
        if AppConfig::is_protected_file(&f) {
            continue;
        }
        match fs::remove_file(&f) {
            Ok(()) => removed += 1,
            Err(e) => errors.push(format!("{}: {e}", f.display())),
        }
    }

    // Remove deepest directories first so parent directories that become empty are removed cleanly
    let mut sorted_dirs = dirs;
    sorted_dirs.sort_by_key(|b| std::cmp::Reverse(b.components().count()));
    for d in sorted_dirs {
        match fs::remove_dir(&d).or_else(|_| fs::remove_dir_all(&d)) {
            Ok(()) => removed += 1,
            Err(e) => errors.push(format!("{}: {e}", d.display())),
        }
    }

    (removed, errors)
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. MULTI-DRIVE PARALLEL VIDEO LOCATOR & SIZE ANALYZER (Win32 FindFirstFileEx)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct DriveVideoSummary {
    pub drive: String,
    pub video_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct VideoFolderHotspot {
    pub folder: PathBuf,
    pub drive: String,
    pub video_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct VideoFileEntry {
    pub path: PathBuf,
    pub drive: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DiskVideoReport {
    pub per_drive: Vec<DriveVideoSummary>,
    pub hotspots: Vec<VideoFolderHotspot>,
    pub videos: Vec<VideoFileEntry>,
    pub total_videos: usize,
    pub total_video_bytes: u64,
    pub scanned_files: u64,
    pub scanned_bytes: u64,
    pub elapsed_ms: u128,
}

fn should_skip_system_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("$Recycle.Bin")
        || name.eq_ignore_ascii_case("System Volume Information")
        || name.eq_ignore_ascii_case("WinSxS")
        || name.eq_ignore_ascii_case("$WinREAgent")
        || name.eq_ignore_ascii_case("Config.Msi")
        || name.eq_ignore_ascii_case("Recovery")
}

pub fn scan_drives_for_videos(
    roots: Vec<PathBuf>,
    progress: Arc<LiveScanProgress>,
) -> DiskVideoReport {
    let start = Instant::now();
    progress.stage.store(STAGE_ENUMERATING, Ordering::Relaxed);

    let queue: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(roots));
    let active_workers = Arc::new(AtomicUsize::new(0));
    let collected: Arc<Mutex<Vec<VideoFileEntry>>> = Arc::new(Mutex::new(Vec::new()));

    let worker_count = worker_pool_size();
    let mut handles = Vec::with_capacity(worker_count);

    for _ in 0..worker_count {
        let q = Arc::clone(&queue);
        let active = Arc::clone(&active_workers);
        let out = Arc::clone(&collected);
        let prog = Arc::clone(&progress);

        handles.push(thread::spawn(move || {
            let mut local_videos: Vec<VideoFileEntry> = Vec::new();
            let mut local_sub_dirs: Vec<PathBuf> = Vec::with_capacity(32);

            loop {
                if prog.is_cancelled() {
                    break;
                }

                let next_dir = {
                    let mut guard = q.lock().unwrap();
                    if let Some(d) = guard.pop() {
                        active.fetch_add(1, Ordering::SeqCst);
                        Some(d)
                    } else if active.load(Ordering::SeqCst) == 0 {
                        break;
                    } else {
                        None
                    }
                };

                let Some(dir) = next_dir else {
                    thread::yield_now();
                    continue;
                };

                let mut batch_files = 0_u64;
                let mut batch_bytes = 0_u64;
                let mut batch_vids = 0_u64;
                let mut batch_vid_bytes = 0_u64;

                let _ = for_each_dir_entry(&dir, |entry| {
                    if entry.is_reparse_point {
                        return;
                    }
                    if entry.is_dir {
                        if let Some(s) = entry.name.to_str() {
                            if should_skip_system_dir(s) {
                                return;
                            }
                        }
                        local_sub_dirs.push(dir.join(entry.name));
                    } else {
                        batch_files += 1;
                        batch_bytes += entry.size_bytes;
                        let name_path = Path::new(&entry.name);
                        if let Some(ext) = name_path.extension().and_then(|e| e.to_str()) {
                            if is_video_extension(ext) {
                                let full_path = dir.join(&entry.name);
                                let drive = drive_prefix(&full_path);
                                batch_vids += 1;
                                batch_vid_bytes += entry.size_bytes;
                                local_videos.push(VideoFileEntry {
                                    path: full_path,
                                    drive,
                                    size_bytes: entry.size_bytes,
                                });
                            }
                        }
                    }
                });

                if batch_files > 0 {
                    prog.scanned_files.fetch_add(batch_files, Ordering::Relaxed);
                    prog.scanned_bytes.fetch_add(batch_bytes, Ordering::Relaxed);
                }
                if batch_vids > 0 {
                    prog.matched_items.fetch_add(batch_vids, Ordering::Relaxed);
                    prog.matched_bytes
                        .fetch_add(batch_vid_bytes, Ordering::Relaxed);
                }

                if !local_sub_dirs.is_empty() {
                    let mut guard = q.lock().unwrap();
                    guard.append(&mut local_sub_dirs);
                }

                active.fetch_sub(1, Ordering::SeqCst);
            }

            if !local_videos.is_empty() {
                out.lock().unwrap().extend(local_videos);
            }
        }));
    }

    for h in handles {
        let _ = h.join();
    }

    progress.stage.store(STAGE_AGGREGATING, Ordering::Relaxed);

    let mut videos = match Arc::try_unwrap(collected) {
        Ok(mutex) => mutex.into_inner().unwrap_or_default(),
        Err(arc) => arc.lock().unwrap().clone(),
    };

    videos.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

    let total_videos = videos.len();
    let total_video_bytes: u64 = videos.iter().map(|v| v.size_bytes).sum();

    let mut drive_map: HashMap<String, (usize, u64)> = HashMap::new();
    let mut folder_map: HashMap<PathBuf, (String, usize, u64)> = HashMap::new();

    for v in &videos {
        let d = drive_map.entry(v.drive.clone()).or_insert((0, 0));
        d.0 += 1;
        d.1 += v.size_bytes;

        if let Some(parent) = v.path.parent() {
            let f = folder_map
                .entry(parent.to_path_buf())
                .or_insert_with(|| (v.drive.clone(), 0, 0));
            f.1 += 1;
            f.2 += v.size_bytes;
        }
    }

    let mut per_drive: Vec<DriveVideoSummary> = drive_map
        .into_iter()
        .map(|(drive, (video_count, total_bytes))| DriveVideoSummary {
            drive,
            video_count,
            total_bytes,
        })
        .collect();
    per_drive.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));

    let mut hotspots: Vec<VideoFolderHotspot> = folder_map
        .into_iter()
        .map(|(folder, (drive, video_count, total_bytes))| VideoFolderHotspot {
            folder,
            drive,
            video_count,
            total_bytes,
        })
        .collect();
    hotspots.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    hotspots.truncate(150);

    // Keep top 500 largest individual videos; virtualized UI renders them in O(visible_rows)
    videos.truncate(500);

    DiskVideoReport {
        per_drive,
        hotspots,
        videos,
        total_videos,
        total_video_bytes,
        scanned_files: progress.scanned_files.load(Ordering::Relaxed),
        scanned_bytes: progress.scanned_bytes.load(Ordering::Relaxed),
        elapsed_ms: start.elapsed().as_millis(),
    }
}

fn drive_prefix(path: &Path) -> String {
    let s = path.display().to_string();
    if s.len() >= 2 && s.as_bytes()[1] == b':' {
        s[..2].to_ascii_uppercase()
    } else {
        "Drive".to_string()
    }
}

pub fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        use std::process::Command;
        if path.is_dir() {
            let _ = Command::new("explorer.exe").arg(path).spawn();
        } else {
            let _ = Command::new("explorer.exe")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn detects_blake3_duplicates_junk_empty_and_videos() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("bee_scan_test_{nanos}"));
        fs::create_dir_all(root.join("EmptySub")).unwrap();
        fs::create_dir_all(root.join("Videos")).unwrap();
        fs::create_dir_all(root.join("CustomWork")).unwrap();

        let payload = vec![42_u8; 16_384];
        fs::write(root.join("doc_a.pdf"), &payload).unwrap();
        fs::write(root.join("doc_b_copy.pdf"), &payload).unwrap();
        fs::write(root.join("partial.crdownload"), b"temp").unwrap();
        fs::write(root.join("Videos").join("clip.mp4"), vec![7_u8; 20_000]).unwrap();
        fs::write(root.join("CustomWork").join("asset.bin"), vec![1_u8; 5_000]).unwrap();

        let deep_prog = LiveScanProgress::default();
        let deep = analyze_deep_clean(&root, &deep_prog);
        assert_eq!(deep.duplicate_groups.len(), 1);
        assert_eq!(deep.duplicate_wasted_bytes, 16_384);
        assert_eq!(deep.duplicate_groups[0].blake3_short.len(), 12);
        assert_eq!(deep.junk_files.len(), 1);
        assert_eq!(deep.empty_dirs.len(), 1);

        let sizes = calculate_sorted_folder_sizes(&root);
        assert_eq!(sizes.total_sorted_bytes, 20_000);
        assert_eq!(sizes.all_folders.len(), 3);

        let prog = Arc::new(LiveScanProgress::default());
        let vid = scan_drives_for_videos(vec![root.clone()], prog);
        assert_eq!(vid.total_videos, 1);
        assert_eq!(vid.total_video_bytes, 20_000);

        let _ = fs::remove_dir_all(&root);
    }
}
