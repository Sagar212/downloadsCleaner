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
}

impl DriveInfo {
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
        // Keep root slash for "C:\" -> len == 3 with ':' at index 1
        if raw.len() == 3 && raw[1] == b':' as u16 {
            break;
        }
        raw.pop();
    }

    // Upgrade long paths (> 240 chars) to extended-length \\?\ prefix automatically
    let has_extended_prefix = raw.len() >= 4
        && raw[0] == b'\\' as u16
        && raw[1] == b'\\' as u16
        && raw[2] == b'?' as u16
        && raw[3] == b'\\' as u16;

    let mut pattern = Vec::with_capacity(raw.len() + 12);
    if !has_extended_prefix && raw.len() >= 240 {
        if raw.len() >= 2 && raw[0] == b'\\' as u16 && raw[1] == b'\\' as u16 {
            // UNC path \\server\share -> \\?\UNC\server\share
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

/// High-throughput zero-extra-syscall directory enumerator powered by Win32 `FindFirstFileExW`
/// (`FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH`).
#[cfg(windows)]
pub fn for_each_dir_entry<F>(dir: &Path, mut on_entry: F) -> io::Result<()>
where
    F: FnMut(FastDirEntry),
{
    use std::os::windows::ffi::OsStringExt;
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

            on_entry(FastDirEntry {
                name: OsString::from_wide(name_slice),
                size_bytes,
                is_dir,
                is_reparse_point,
            });
        }

        let has_more = unsafe { FindNextFileW(handle, &mut data) };
        if has_more == 0 {
            break;
        }
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn for_each_dir_entry<F>(dir: &Path, mut on_entry: F) -> io::Result<()>
where
    F: FnMut(FastDirEntry),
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
        on_entry(FastDirEntry {
            name: entry.file_name(),
            size_bytes,
            is_dir,
            is_reparse_point,
        });
    }
    Ok(())
}

pub fn enumerate_system_drives() -> Vec<DriveInfo> {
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
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn enumerates_files_and_dirs_via_find_first_file_ex() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("bee_winfs_test_{nanos}"));
        fs::create_dir_all(root.join("SubFolder")).unwrap();
        fs::write(root.join("sample.bin"), vec![9_u8; 4321]).unwrap();

        let mut found_file = None;
        let mut found_dir = false;
        for_each_dir_entry(&root, |entry| {
            let name = entry.name.to_string_lossy().to_string();
            if name == "sample.bin" && entry.is_regular_file() {
                found_file = Some(entry.size_bytes);
            } else if name == "SubFolder" && entry.is_real_dir() {
                found_dir = true;
            }
        })
        .unwrap();

        assert_eq!(found_file, Some(4321));
        assert!(found_dir);

        let _ = fs::remove_dir_all(&root);
    }
}
