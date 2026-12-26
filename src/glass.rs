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

#[cfg(windows)]
pub fn apply_windows_glass(theme: GlassTheme) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetForegroundWindow};

    unsafe {
        // Prefer exact window lookup by title, fall back to foreground window
        let title: Vec<u16> = "GlassClean\0".encode_utf16().collect();
        let mut hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            hwnd = GetForegroundWindow();
        }
        if hwnd.is_null() {
            return;
        }

        // Extend DWM glass sheet across entire client area
        let margins = Margins {
            cx_left_width: -1,
            cx_right_width: -1,
            cy_top_height: -1,
            cy_bottom_height: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // Sync Windows titlebar & Acrylic tint with White Glass (0) vs Black Glass (1)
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

        // Rounded Windows 11 corners (DWMWCP_ROUND = 2)
        let round_corners: i32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round_corners as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        // Windows 11 Acrylic backdrop (DWMSBT_TRANSIENTWINDOW = 3)
        let backdrop: i32 = 3;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &backdrop as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_windows_glass(_theme: GlassTheme) {}
