use crate::config::GlassTheme;

#[cfg(windows)]
#[repr(C)]
struct Margins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: *mut core::ffi::c_void, mar_inset: *const Margins) -> i32;
}

/// Applies native Windows 11 DWM Mica material (`DWMSBT_MAINWINDOW = 2`), rounded window geometry,
/// and immersive dark/light native title bar synchronization.
#[cfg(windows)]
pub fn apply_windows_mica(theme: GlassTheme) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow};

    const DWMSBT_MAINWINDOW_MICA: i32 = 2;
    const DWMWCP_ROUND: i32 = 2;
    const DWMWA_MICA_EFFECT_LEGACY: u32 = 1029;

    unsafe {
        let title: Vec<u16> = "BeeCleaner\0".encode_utf16().collect();
        let mut hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            hwnd = GetForegroundWindow();
        }
        if hwnd.is_null() {
            return;
        }

        let margins = Margins {
            cx_left_width: -1,
            cx_right_width: -1,
            cy_top_height: -1,
            cy_bottom_height: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        let dark: i32 = match theme {
            GlassTheme::BlackGlass => 1,
            GlassTheme::WhiteGlass => 0,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &DWMWCP_ROUND as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        // Windows 11 22H2+ native Mica backdrop
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &DWMSBT_MAINWINDOW_MICA as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        // Fallback for Windows 11 21H2 (Build 22000)
        if hr != 0 {
            let enable_mica: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_MICA_EFFECT_LEGACY,
                &enable_mica as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn apply_windows_mica(_theme: GlassTheme) {}
