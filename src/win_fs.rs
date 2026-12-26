use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FastDirEntry {
    pub name: OsString,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub is_reparse_point: bool,
}

#[cfg(test)]
impl FastDirEntry {
    #[inline]
    pub fn is_regular_file(&self) -> bool {
        !self.is_dir && !self.is_reparse_point
    }

    #[inline]
    pub fn is_real_dir(&self) -> bool {
        self.is_dir && !self.is_reparse_point
    }
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub root: PathBuf,
    pub letter: String,
    pub volume_name: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// Windows volume HealthStatus (`Healthy` / `Warning` / `Unhealthy` / `Unknown`).
    pub health_status: String,
}

impl DriveInfo {
    /// Health score 0-100: volume status from Windows, penalised when the drive is nearly full.
    pub fn health_percent(&self) -> u32 {
        let used = self.used_percent() as f32;
        let penalty = (used - 80.0).max(0.0) * 1.5;
        let (base, cap) = match self.health_status.as_str() {
            "Healthy" => (100.0_f32, 100.0_f32),
            "Warning" => (70.0, 70.0),
            "Unhealthy" => (30.0, 30.0),
            _ => (92.0, 100.0),
        };
        (base - penalty).clamp(0.0, cap).round() as u32
    }

    pub fn health_label(&self) -> &'static str {
        match self.health_status.as_str() {
            "Unhealthy" => "Unhealthy",
            "Warning" => "Warning",
            _ => {
                let pct = self.health_percent();
                if pct >= 85 {
                    "Healthy"
                } else if pct >= 60 {
                    "Fair"
                } else {
                    "Low space"
                }
            }
        }
    }
    #[inline]
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.free_bytes)
    }

    #[inline]
    pub fn used_fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes() as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }

    #[inline]
    pub fn used_percent(&self) -> u32 {
        (self.used_fraction() * 100.0).round() as u32
    }
}

#[cfg(windows)]
struct FindHandleGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for FindHandleGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows_sys::Win32::Storage::FileSystem::FindClose(self.0);
        }
    }
}

#[cfg(windows)]
fn build_win32_search_pattern(dir: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    let mut raw: Vec<u16> = dir.as_os_str().encode_wide().collect();
    while raw.last() == Some(&(b'\\' as u16)) || raw.last() == Some(&(b'/' as u16)) {
        if raw.len() == 3 && raw[1] == b':' as u16 {
            break;
        }
        raw.pop();
    }

    let has_extended_prefix = raw.len() >= 4
        && raw[0] == b'\\' as u16
        && raw[1] == b'\\' as u16
        && raw[2] == b'?' as u16
        && raw[3] == b'\\' as u16;

    let mut pattern = Vec::with_capacity(raw.len() + 12);
    if !has_extended_prefix && raw.len() >= 240 {
        if raw.len() >= 2 && raw[0] == b'\\' as u16 && raw[1] == b'\\' as u16 {
            pattern.extend_from_slice(&[
                b'\\' as u16,
                b'\\' as u16,
                b'?' as u16,
                b'\\' as u16,
                b'U' as u16,
                b'N' as u16,
                b'C' as u16,
            ]);
            pattern.extend_from_slice(&raw[1..]);
        } else if raw.len() >= 2 && raw[1] == b':' as u16 {
            pattern.extend_from_slice(&[b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16]);
            pattern.extend_from_slice(&raw);
        } else {
            pattern.extend_from_slice(&raw);
        }
    } else {
        pattern.extend_from_slice(&raw);
    }

    if pattern.last() != Some(&(b'\\' as u16)) && pattern.last() != Some(&(b'/' as u16)) {
        pattern.push(b'\\' as u16);
    }
    pattern.push(b'*' as u16);
    pattern.push(0);
    pattern
}

/// Zero-heap-allocation raw UTF-16 directory enumerator using Win32 `FindFirstFileExW`
/// (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`).
/// Passes `(name_utf16_slice, size_bytes, is_dir, is_reparse_point)` directly from the stack buffer.
#[cfg(windows)]
pub fn for_each_dir_entry_raw<F>(dir: &Path, mut on_entry: F) -> io::Result<()>
where
    F: FnMut(&[u16], u64, bool, bool),
{
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
        WIN32_FIND_DATAW,
    };

    let pattern = build_win32_search_pattern(dir);
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };

    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            &mut data as *mut WIN32_FIND_DATAW as *mut core::ffi::c_void,
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };

    if handle == INVALID_HANDLE_VALUE {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
            return Ok(());
        }
        return Err(err);
    }

    let _guard = FindHandleGuard(handle);

    loop {
        let nul_pos = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name_slice = &data.cFileName[..nul_pos];

        let is_dot = name_slice == [b'.' as u16];
        let is_dotdot = name_slice == [b'.' as u16, b'.' as u16];

        if !is_dot && !is_dotdot && !name_slice.is_empty() {
            let attrs = data.dwFileAttributes;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
            let is_reparse_point = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
            let size_bytes = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);

            on_entry(name_slice, size_bytes, is_dir, is_reparse_point);
        }

        let has_more = unsafe { FindNextFileW(handle, &mut data) };
        if has_more == 0 {
            break;
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn for_each_dir_entry_raw<F>(dir: &Path, mut on_entry: F) -> io::Result<()>
where
    F: FnMut(&[u16], u64, bool, bool),
{
    for entry in std::fs::read_dir(dir)?.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let is_reparse_point = ft.is_symlink();
        let is_dir = ft.is_dir();
        let size_bytes = if ft.is_file() {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        let utf16: Vec<u16> = entry.file_name().to_string_lossy().encode_utf16().collect();
        on_entry(&utf16, size_bytes, is_dir, is_reparse_point);
    }
    Ok(())
}

/// High-throughput directory enumerator yielding `FastDirEntry`.
pub fn for_each_dir_entry<F>(dir: &Path, mut on_entry: F) -> io::Result<()>
where
    F: FnMut(FastDirEntry),
{
    for_each_dir_entry_raw(dir, |name_u16, size_bytes, is_dir, is_reparse_point| {
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(name_u16)
        };
        #[cfg(not(windows))]
        let name = OsString::from(String::from_utf16_lossy(name_u16));

        on_entry(FastDirEntry {
            name,
            size_bytes,
            is_dir,
            is_reparse_point,
        });
    })
}

/// Reads per-volume HealthStatus (no admin needed) via `Get-Volume`; runs on a worker thread.
#[cfg(windows)]
fn query_volume_health() -> std::collections::HashMap<char, String> {
    use std::os::windows::process::CommandExt;
    let mut map = std::collections::HashMap::new();
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-Volume | Where-Object DriveLetter | ForEach-Object { \"$($_.DriveLetter)|$($_.HealthStatus)\" }",
        ])
        .creation_flags(0x0800_0000)
        .output();
    if let Ok(o) = out {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let mut it = line.trim().splitn(2, '|');
            if let (Some(l), Some(s)) = (it.next(), it.next()) {
                if let Some(c) = l.chars().next() {
                    map.insert(c.to_ascii_uppercase(), s.trim().to_string());
                }
            }
        }
    }
    map
}

pub fn enumerate_system_drives() -> Vec<DriveInfo> {
    #[cfg(windows)]
    let health_map = query_volume_health();
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetLogicalDrives, GetVolumeInformationW,
        };

        let mut drives = Vec::new();
        let mask = unsafe { GetLogicalDrives() };

        for i in 0..26_u32 {
            if (mask & (1 << i)) == 0 {
                continue;
            }
            let letter_char = (b'A' + (i as u8)) as char;
            let root_str = format!("{letter_char}:\\");
            let wide_root: Vec<u16> = format!("{root_str}\0").encode_utf16().collect();

            let mut avail: u64 = 0;
            let mut total: u64 = 0;
            let mut free: u64 = 0;
            let ok = unsafe {
                GetDiskFreeSpaceExW(wide_root.as_ptr(), &mut avail, &mut total, &mut free)
            };
            if ok == 0 || total == 0 {
                continue;
            }

            let mut vol_buf = [0_u16; 128];
            let mut fs_buf = [0_u16; 64];
            let vol_ok = unsafe {
                GetVolumeInformationW(
                    wide_root.as_ptr(),
                    vol_buf.as_mut_ptr(),
                    vol_buf.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    fs_buf.as_mut_ptr(),
                    fs_buf.len() as u32,
                )
            };

            let volume_name = if vol_ok != 0 {
                let len = vol_buf.iter().position(|&c| c == 0).unwrap_or(0);
                let decoded = String::from_utf16_lossy(&vol_buf[..len]).trim().to_string();
                if decoded.is_empty() {
                    "Local Disk".to_string()
                } else {
                    decoded
                }
            } else {
                "Local Disk".to_string()
            };

            let file_system = if vol_ok != 0 {
                let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(0);
                String::from_utf16_lossy(&fs_buf[..len]).trim().to_string()
            } else {
                String::new()
            };

            drives.push(DriveInfo {
                root: PathBuf::from(&root_str),
                letter: format!("{letter_char}:"),
                volume_name,
                file_system,
                total_bytes: total,
                free_bytes: free,
                health_status: health_map
                    .get(&letter_char)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
            });
        }
        drives
    }
    #[cfg(not(windows))]
    {
        vec![DriveInfo {
            root: PathBuf::from("/"),
            letter: "/".to_string(),
            volume_name: "Root".to_string(),
            file_system: "ext4".to_string(),
            total_bytes: 0,
            free_bytes: 0,
            health_status: "Unknown".to_string(),
        }]
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// NATIVE WIN32 SHELL EXPLORER REVEAL (Fixes paths with spaces, commas & parens)
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    fn ILCreateFromPathW(psz_path: *const u16) -> *mut core::ffi::c_void;
    fn ILFree(pidl: *const core::ffi::c_void);
    fn SHOpenFolderAndSelectItems(
        pidl_folder: *const core::ffi::c_void,
        cidl: u32,
        apidl: *const *const core::ffi::c_void,
        dw_flags: u32,
    ) -> i32;
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

#[cfg(windows)]
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *const core::ffi::c_void, dw_co_init: u32) -> i32;
    fn CoUninitialize();
}

/// Normalizes a path into standard Win32 backslash format (`C:\Users\name\file.bin`),
/// stripping any `\\?\` extended prefix so Windows Shell PIDL & Explorer parse it cleanly.
pub fn normalize_explorer_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.display().to_string().replace('/', "\\");
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw
    }
}

/// Opens Windows File Explorer and highlights the exact file (or opens the folder),
/// running asynchronously on a worker thread via native `SHOpenFolderAndSelectItems`
/// so paths containing spaces, parentheses, or commas never fall back to `Documents`.
pub fn reveal_path_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let target = path.to_path_buf();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            use std::process::Command;

            const COINIT_APARTMENTTHREADED: u32 = 0x2;
            const SW_SHOWNORMAL: i32 = 1;

            let clean = normalize_explorer_path(&target);
            let is_dir = target.is_dir();

            unsafe {
                let hr_com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED);
                let should_uninit = hr_com >= 0;

                if is_dir {
                    let op: Vec<u16> = "open\0".encode_utf16().collect();
                    let wide: Vec<u16> = format!("{clean}\0").encode_utf16().collect();
                    let res = ShellExecuteW(
                        std::ptr::null_mut(),
                        op.as_ptr(),
                        wide.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        SW_SHOWNORMAL,
                    );
                    if should_uninit {
                        CoUninitialize();
                    }
                    if res > 32 {
                        return;
                    }
                    let _ = Command::new("explorer.exe")
                        .raw_arg(format!("\"{clean}\""))
                        .spawn();
                    return;
                }

                // File selection via official Shell PIDL API (cidl = 0 selects pidl itself in parent folder)
                let wide: Vec<u16> = format!("{clean}\0").encode_utf16().collect();
                let pidl = ILCreateFromPathW(wide.as_ptr());
                if !pidl.is_null() {
                    let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
                    ILFree(pidl);
                    if should_uninit {
                        CoUninitialize();
                    }
                    if hr >= 0 {
                        return;
                    }
                } else if should_uninit {
                    CoUninitialize();
                }
            }

            // Fallback: use raw_arg so `/select,"C:\path with spaces\file.bin"` is NEVER wrapped as `"/select,..."`
            if target.exists() {
                let _ = Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{clean}\""))
                    .spawn();
            } else if let Some(parent) = target.parent() {
                let clean_parent = normalize_explorer_path(parent);
                let _ = Command::new("explorer.exe")
                    .raw_arg(format!("\"{clean_parent}\""))
                    .spawn();
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn enumerates_files_and_normalizes_complex_explorer_paths() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("bee winfs (test, {nanos})"));
        fs::create_dir_all(root.join("SubFolder")).unwrap();
        let complex_file = root.join("All Games(select all and drag).rar");
        fs::write(&complex_file, vec![9_u8; 4321]).unwrap();

        let mut found_file = None;
        let mut found_dir = false;
        for_each_dir_entry(&root, |entry| {
            let name = entry.name.to_string_lossy().to_string();
            if name == "All Games(select all and drag).rar" && entry.is_regular_file() {
                found_file = Some(entry.size_bytes);
            } else if name == "SubFolder" && entry.is_real_dir() {
                found_dir = true;
            }
        })
        .unwrap();

        assert_eq!(found_file, Some(4321));
        assert!(found_dir);

        let norm = normalize_explorer_path(&complex_file);
        assert!(!norm.starts_with(r"\\?\"));
        assert!(norm.ends_with("All Games(select all and drag).rar"));

        let _ = fs::remove_dir_all(&root);
    }
}
