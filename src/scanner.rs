use crate::config::AppConfig;
use crate::sorter::{fast_entry_size, is_video_extension, PARENT_CATEGORIES};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

// ─────────────────────────────────────────────────────────────────────────────
// 1. SORTED CATEGORY FOLDER SIZE CALCULATOR (Multi-threaded)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct CategorySizeStat {
    pub category: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone, Default)]
pub struct FolderSizeReport {
    pub categories: Vec<CategorySizeStat>,
    pub total_sorted_bytes: u64,
    pub total_sorted_files: u64,
    pub elapsed_ms: u128,
}

pub fn calculate_sorted_folder_sizes(target_dir: &Path) -> FolderSizeReport {
    let start = Instant::now();
    let mut handles = Vec::new();

    for &cat in PARENT_CATEGORIES {
        let cat_path = target_dir.join(cat);
        if cat_path.is_dir() {
            let name = cat.to_string();
            handles.push(thread::spawn(move || {
                let (bytes, files) = dir_size_fast(&cat_path);
                CategorySizeStat {
                    category: name,
                    path: cat_path,
                    bytes,
                    files,
                }
            }));
        }
    }

    let mut categories: Vec<CategorySizeStat> =
        handles.into_iter().filter_map(|h| h.join().ok()).collect();
    categories.sort_by(|a, b| b.bytes.cmp(&a.bytes));

    let total_sorted_bytes = categories.iter().map(|c| c.bytes).sum();
    let total_sorted_files = categories.iter().map(|c| c.files).sum();

    FolderSizeReport {
        categories,
        total_sorted_bytes,
        total_sorted_files,
        elapsed_ms: start.elapsed().as_millis(),
    }
}

fn dir_size_fast(root: &Path) -> (u64, u64) {
    let mut total_bytes = 0_u64;
    let mut total_files = 0_u64;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total_bytes += fast_entry_size(&entry);
                total_files += 1;
            }
        }
    }
    (total_bytes, total_files)
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. DEEP FOLDER INSIGHTS (Duplicates, Temp/Junk, Empty Folders, Largest Files)
//    Inspired by open-source Rust cleaners Czkawka & dua-cli
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub size_bytes: u64,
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
    pub elapsed_ms: u128,
}

pub fn is_junk_or_temp_file(path: &Path, size_bytes: u64) -> bool {
    if size_bytes == 0 {
        return true;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower_name = name.to_ascii_lowercase();
    if matches!(lower_name.as_str(), "thumbs.db" | ".ds_store")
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

pub fn analyze_deep_clean(root: &Path, cancel: &AtomicBool) -> DeepCleanReport {
    let start = Instant::now();
    let mut all_files: Vec<FileStatEntry> = Vec::new();
    let mut empty_dirs: Vec<PathBuf> = Vec::new();

    collect_folder_tree(root, true, cancel, &mut all_files, &mut empty_dirs);

    let scanned_files = all_files.len();
    let mut junk_files = Vec::new();
    let mut junk_bytes = 0_u64;
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();

    for f in &all_files {
        if cancel.load(Ordering::Relaxed) {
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

    // Stage 1 -> Stage 2 (8 KB head+tail fast fingerprint) -> Stage 3 (full 128-bit content hash)
    let size_groups: Vec<(u64, Vec<PathBuf>)> = by_size
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .collect();

    let mut duplicate_groups = find_duplicates_3stage(size_groups, cancel);
    duplicate_groups.sort_by(|a, b| b.wasted_bytes().cmp(&a.wasted_bytes()));
    let duplicate_wasted_bytes = duplicate_groups.iter().map(|g| g.wasted_bytes()).sum();

    junk_files.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

    let mut largest_files = all_files;
    largest_files.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    largest_files.truncate(50);

    DeepCleanReport {
        duplicate_groups,
        duplicate_wasted_bytes,
        junk_files,
        junk_bytes,
        empty_dirs,
        largest_files,
        scanned_files,
        elapsed_ms: start.elapsed().as_millis(),
    }
}

/// Bottom-up recursive walk collecting all files + detecting empty directories
fn collect_folder_tree(
    dir: &Path,
    is_root: bool,
    cancel: &AtomicBool,
    files: &mut Vec<FileStatEntry>,
    empty_dirs: &mut Vec<PathBuf>,
) -> bool {
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };

    let mut has_live_children = false;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            has_live_children = true;
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            let child_non_empty = collect_folder_tree(&path, false, cancel, files, empty_dirs);
            if child_non_empty {
                has_live_children = true;
            }
        } else if ft.is_file() {
            has_live_children = true;
            let size_bytes = fast_entry_size(&entry);
            files.push(FileStatEntry { path, size_bytes });
        }
    }

    if !is_root && !has_live_children {
        empty_dirs.push(dir.to_path_buf());
    }
    has_live_children
}

fn find_duplicates_3stage(
    size_groups: Vec<(u64, Vec<PathBuf>)>,
    cancel: &AtomicBool,
) -> Vec<DuplicateGroup> {
    let mut results = Vec::new();

    for (size, paths) in size_groups {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        // Stage 2: Fast 8 KB (4 KB head + 4 KB tail) fingerprint for files > 8 KB
        let candidate_buckets: Vec<Vec<PathBuf>> = if size > 8192 {
            let mut partial_map: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if let Ok(fp) = partial_fingerprint(&p, size) {
                    partial_map.entry(fp).or_default().push(p);
                }
            }
            partial_map
                .into_values()
                .filter(|v| v.len() > 1)
                .collect()
        } else {
            vec![paths]
        };

        // Stage 3: Full 128-bit streaming content hash
        for bucket in candidate_buckets {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut full_map: HashMap<u128, Vec<PathBuf>> = HashMap::new();
            for p in bucket {
                if let Ok(digest) = full_hash_128(&p) {
                    full_map.entry(digest).or_default().push(p);
                }
            }
            for (_, mut identical) in full_map {
                if identical.len() > 1 {
                    identical.sort();
                    let original = identical.remove(0);
                    results.push(DuplicateGroup {
                        size_bytes: size,
                        original,
                        duplicates: identical,
                    });
                }
            }
        }
    }

    results
}

fn partial_fingerprint(path: &Path, size: u64) -> std::io::Result<u64> {
    let mut file = File::open(path)?;
    let mut buf = [0_u8; 4096];
    let n1 = file.read(&mut buf)?;
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in &buf[..n1] {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    if size > 4096 {
        file.seek(SeekFrom::End(-4096))?;
        let n2 = file.read(&mut buf)?;
        for &b in &buf[..n2] {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    Ok(h)
}

fn full_hash_128(path: &Path) -> std::io::Result<u128> {
    let mut file = File::open(path)?;
    let mut buf = vec![0_u8; 131_072]; // 128 KB streaming chunks
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for (i, &b) in buf[..n].iter().enumerate() {
            h1 ^= b as u64;
            h1 = h1.wrapping_mul(0x100000001b3);
            h2 = h2.rotate_left(5) ^ ((b as u64).wrapping_add(i as u64));
            h2 = h2.wrapping_mul(0x9e3779b97f4a7c15);
        }
    }
    Ok(((h1 as u128) << 64) | (h2 as u128))
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. MULTI-DRIVE PARALLEL VIDEO LOCATOR & SIZE ANALYZER (On-Demand)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub root: PathBuf,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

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
    pub elapsed_ms: u128,
}

pub struct LiveScanProgress {
    pub scanned_files: AtomicU64,
    pub found_videos: AtomicU64,
    pub found_video_bytes: AtomicU64,
    pub cancel: AtomicBool,
}

impl Default for LiveScanProgress {
    fn default() -> Self {
        Self {
            scanned_files: AtomicU64::new(0),
            found_videos: AtomicU64::new(0),
            found_video_bytes: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDiskFreeSpaceExW(
        lp_directory_name: *const u16,
        lp_free_bytes_available_to_caller: *mut u64,
        lp_total_number_of_bytes: *mut u64,
        lp_total_number_of_free_bytes: *mut u64,
    ) -> i32;
}

pub fn list_available_drives() -> Vec<DriveInfo> {
    #[cfg(windows)]
    {
        let mut drives = Vec::new();
        let mask = unsafe { GetLogicalDrives() };
        for i in 0..26_u32 {
            if (mask & (1 << i)) != 0 {
                let letter = (b'A' + (i as u8)) as char;
                let root_str = format!("{letter}:\\");
                let wide: Vec<u16> = format!("{root_str}\0").encode_utf16().collect();
                let mut avail: u64 = 0;
                let mut total: u64 = 0;
                let mut free: u64 = 0;
                let ok = unsafe {
                    GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free)
                };
                if ok != 0 && total > 0 {
                    drives.push(DriveInfo {
                        root: PathBuf::from(&root_str),
                        label: format!("{letter}:"),
                        total_bytes: total,
                        free_bytes: free,
                    });
                }
            }
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec![DriveInfo {
            root: PathBuf::from("/"),
            label: "/".to_string(),
            total_bytes: 0,
            free_bytes: 0,
        }]
    }
}

fn should_skip_system_dir(name: &str) -> bool {
    name.eq_ignore_ascii_case("$Recycle.Bin")
        || name.eq_ignore_ascii_case("System Volume Information")
        || name.eq_ignore_ascii_case("WinSxS")
        || name.eq_ignore_ascii_case("$WinREAgent")
        || name.eq_ignore_ascii_case("Config.Msi")
        || name.eq_ignore_ascii_case("Recovery")
}

/// Parallel work-queue directory scanner across `available_parallelism()` worker threads
pub fn scan_drives_for_videos(
    roots: Vec<PathBuf>,
    progress: Arc<LiveScanProgress>,
) -> DiskVideoReport {
    let start = Instant::now();
    let queue: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(roots));
    let active_workers = Arc::new(AtomicUsize::new(0));
    let collected: Arc<Mutex<Vec<VideoFileEntry>>> = Arc::new(Mutex::new(Vec::new()));

    let worker_count = thread::available_parallelism()
        .map(|n| n.get().clamp(2, 16))
        .unwrap_or(8);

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
                if prog.cancel.load(Ordering::Relaxed) {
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

                if let Ok(entries) = fs::read_dir(&dir) {
                    let mut batch_files = 0_u64;
                    for entry in entries.flatten() {
                        let Ok(ft) = entry.file_type() else {
                            continue;
                        };
                        if ft.is_symlink() {
                            continue;
                        }
                        if ft.is_dir() {
                            let file_name = entry.file_name();
                            if let Some(s) = file_name.to_str() {
                                if should_skip_system_dir(s) {
                                    continue;
                                }
                            }
                            local_sub_dirs.push(entry.path());
                        } else if ft.is_file() {
                            batch_files += 1;
                            let path = entry.path();
                            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                                if is_video_extension(ext) {
                                    let size_bytes = fast_entry_size(&entry);
                                    let drive = drive_prefix(&path);
                                    prog.found_videos.fetch_add(1, Ordering::Relaxed);
                                    prog.found_video_bytes
                                        .fetch_add(size_bytes, Ordering::Relaxed);
                                    local_videos.push(VideoFileEntry {
                                        path,
                                        drive,
                                        size_bytes,
                                    });
                                }
                            }
                        }
                    }
                    if batch_files > 0 {
                        prog.scanned_files.fetch_add(batch_files, Ordering::Relaxed);
                    }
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
    hotspots.truncate(80);

    // Keep top 300 largest individual videos for snappy UI rendering
    videos.truncate(300);

    DiskVideoReport {
        per_drive,
        hotspots,
        videos,
        total_videos,
        total_video_bytes,
        scanned_files: progress.scanned_files.load(Ordering::Relaxed),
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
    fn detects_duplicates_junk_empty_and_videos() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("bee_scan_test_{nanos}"));
        fs::create_dir_all(root.join("EmptySub")).unwrap();
        fs::create_dir_all(root.join("Videos")).unwrap();

        let payload = vec![42_u8; 16_384];
        fs::write(root.join("doc_a.pdf"), &payload).unwrap();
        fs::write(root.join("doc_b_copy.pdf"), &payload).unwrap();
        fs::write(root.join("partial.crdownload"), b"temp").unwrap();
        fs::write(root.join("Videos").join("clip.mp4"), vec![7_u8; 20_000]).unwrap();

        let cancel = AtomicBool::new(false);
        let deep = analyze_deep_clean(&root, &cancel);
        assert_eq!(deep.duplicate_groups.len(), 1);
        assert_eq!(deep.duplicate_wasted_bytes, 16_384);
        assert_eq!(deep.junk_files.len(), 1);
        assert_eq!(deep.empty_dirs.len(), 1);

        let sizes = calculate_sorted_folder_sizes(&root);
        assert_eq!(sizes.total_sorted_bytes, 20_000);

        let prog = Arc::new(LiveScanProgress::default());
        let vid = scan_drives_for_videos(vec![root.clone()], prog);
        assert_eq!(vid.total_videos, 1);
        assert_eq!(vid.total_video_bytes, 20_000);

        let _ = fs::remove_dir_all(&root);
    }
}
