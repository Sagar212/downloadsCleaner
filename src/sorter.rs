use crate::config::AppConfig;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PARENT_CATEGORIES: &[&str] = &[
    "Images",
    "Videos",
    "Audio",
    "Documents",
    "Archives",
    "Programs",
    "Code",
    "Others",
    "Folders",
];

#[derive(Debug, Clone)]
pub struct PlannedMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub moves: Vec<PlannedMove>,
    pub category_counts: BTreeMap<String, usize>,
    pub category_bytes: BTreeMap<String, u64>,
    pub file_count: usize,
    pub folder_count: usize,
    pub total_file_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct ExecutedMove {
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct RunResult {
    pub moved: Vec<ExecutedMove>,
    pub errors: Vec<String>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn is_parent_category(name: &str) -> bool {
    PARENT_CATEGORIES
        .iter()
        .any(|c| c.eq_ignore_ascii_case(name))
}

pub fn is_video_extension(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "mp4"
            | "mkv"
            | "avi"
            | "mov"
            | "wmv"
            | "flv"
            | "webm"
            | "m4v"
            | "3gp"
            | "ts"
            | "m2ts"
            | "mts"
            | "mpg"
            | "mpeg"
            | "vob"
            | "ogv"
    )
}

pub fn category_for_extension(ext: &str) -> Option<&'static str> {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if is_video_extension(&e) {
        return Some("Videos");
    }
    match e.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" | "heic" | "tif"
        | "tiff" | "avif" | "raw" => Some("Images"),
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" => Some("Audio"),
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "csv" | "rtf"
        | "md" | "odt" | "ods" | "odp" | "epub" => Some("Documents"),
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "torrent" | "001" | "002"
        | "003" | "004" | "005" | "006" | "007" | "008" | "009" => Some("Archives"),
        "exe" | "msi" | "apk" | "dmg" | "deb" | "bat" | "cmd" | "ps1" | "sh" => Some("Programs"),
        "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "htm" | "css" | "scss" | "json" | "xml"
        | "java" | "c" | "cpp" | "h" | "cs" | "go" | "rs" | "php" | "rb" | "sql" | "yaml"
        | "yml" | "toml" => Some("Code"),
        _ => None,
    }
}

#[inline]
pub fn fast_entry_size(entry: &fs::DirEntry) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        entry.metadata().map(|m| m.file_size()).unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        entry.metadata().map(|m| m.len()).unwrap_or(0)
    }
}

pub fn scan_directory(
    target_dir: &Path,
    group_by_extension_subfolder: bool,
    organize_subfolders: bool,
) -> Result<ScanReport, String> {
    let entries = fs::read_dir(target_dir)
        .map_err(|e| format!("Cannot read directory {}: {e}", target_dir.display()))?;

    let mut report = ScanReport::default();

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        let Ok(ft) = entry.file_type() else {
            continue;
        };

        if ft.is_dir() {
            if !organize_subfolders || is_parent_category(name) {
                continue;
            }
            let parent_cat = if name.eq_ignore_ascii_case("NoExtension") {
                "Others"
            } else if let Some(cat) = category_for_extension(name) {
                cat
            } else {
                "Folders"
            };

            let dest = target_dir.join(parent_cat).join(name);
            *report
                .category_counts
                .entry(parent_cat.to_string())
                .or_insert(0) += 1;
            report.folder_count += 1;
            report.moves.push(PlannedMove {
                from: path,
                to: dest,
                is_dir: true,
                size_bytes: 0,
            });
        } else if ft.is_file() {
            if AppConfig::is_protected_file(&path) {
                continue;
            }

            let size_bytes = fast_entry_size(&entry);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());

            let (parent_cat, sub) = match ext {
                Some(ref e) if !e.is_empty() => (
                    category_for_extension(e).unwrap_or("Others"),
                    e.as_str(),
                ),
                _ => ("Others", "NoExtension"),
            };

            let dest = if group_by_extension_subfolder {
                target_dir.join(parent_cat).join(sub).join(name)
            } else {
                target_dir.join(parent_cat).join(name)
            };

            *report
                .category_counts
                .entry(parent_cat.to_string())
                .or_insert(0) += 1;
            *report
                .category_bytes
                .entry(parent_cat.to_string())
                .or_insert(0) += size_bytes;
            report.file_count += 1;
            report.total_file_bytes += size_bytes;
            report.moves.push(PlannedMove {
                from: path,
                to: dest,
                is_dir: false,
                size_bytes,
            });
        }
    }

    report.moves.sort_by(|a, b| a.from.cmp(&b.from));
    Ok(report)
}

fn unique_dest_path(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("item");
    let ext = dest.extension().and_then(|e| e.to_str());

    for i in 1..10_000 {
        let candidate_name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dest.to_path_buf()
}

pub fn execute_plan(plan: &[PlannedMove]) -> RunResult {
    let mut result = RunResult::default();

    for item in plan {
        if let Some(parent) = item.to.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                result.errors.push(format!(
                    "Failed to create folder {}: {e}",
                    parent.display()
                ));
                continue;
            }
        }

        let final_dest = unique_dest_path(&item.to);
        match fs::rename(&item.from, &final_dest) {
            Ok(()) => {
                result.moved.push(ExecutedMove {
                    from: item.from.clone(),
                    to: final_dest,
                });
            }
            Err(e) => {
                result
                    .errors
                    .push(format!("Failed to move {}: {e}", item.from.display()));
            }
        }
    }

    result
}

pub fn undo_moves(moves: &[ExecutedMove]) -> (usize, Vec<String>) {
    let mut restored = 0;
    let mut errors = Vec::new();

    for m in moves.iter().rev() {
        if !m.to.exists() {
            continue;
        }
        let target = unique_dest_path(&m.from);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::rename(&m.to, &target) {
            Ok(()) => restored += 1,
            Err(e) => errors.push(format!("Failed to restore {}: {e}", m.to.display())),
        }
    }

    (restored, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("bee_clean_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sorts_files_and_folders_and_undoes() {
        let dir = make_temp_dir("sort");
        fs::write(dir.join("photo.jpg"), b"imgdata").unwrap();
        fs::write(dir.join("notes.pdf"), b"doc").unwrap();
        fs::write(dir.join("readme"), b"noext").unwrap();
        fs::create_dir_all(dir.join("png")).unwrap();
        fs::create_dir_all(dir.join("MyProject")).unwrap();

        let report = scan_directory(&dir, true, true).unwrap();
        assert_eq!(report.file_count, 3);
        assert_eq!(report.folder_count, 2);
        assert_eq!(report.total_file_bytes, 15);

        let res = execute_plan(&report.moves);
        assert!(res.errors.is_empty());
        assert_eq!(res.moved.len(), 5);
        assert!(dir.join("Images").join("jpg").join("photo.jpg").exists());
        assert!(dir.join("Documents").join("pdf").join("notes.pdf").exists());
        assert!(dir.join("Others").join("NoExtension").join("readme").exists());
        assert!(dir.join("Images").join("png").is_dir());
        assert!(dir.join("Folders").join("MyProject").is_dir());

        let (restored, undo_errs) = undo_moves(&res.moved);
        assert!(undo_errs.is_empty());
        assert_eq!(restored, 5);
        assert!(dir.join("photo.jpg").exists());
        assert!(dir.join("MyProject").is_dir());

        let _ = fs::remove_dir_all(&dir);
    }
}
