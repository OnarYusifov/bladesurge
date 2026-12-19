//! The parts of the look that come from Windows: the colour of the taskbar,
//! the animations, the size of a tray icon and the size of the popup window.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD, RegCloseKey,
    RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetClassNameW, GetClientRect, GetSystemMetrics, GetWindowRect, SM_CXSMICON,
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, SystemParametersInfoW,
};
use windows::core::{BOOL, PCWSTR, w};

/// The key with the colours of Windows.
const THEME_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
/// The class of a window that GPUI makes.
const GPUI_WINDOW_CLASS: &str = "Zed::Window";
/// The normal DPI. A scale of 100 percent.
const NORMAL_DPI: f32 = 96.0;

/// Tell if the taskbar is light. The taskbar is dark when Windows tells
/// nothing.
pub fn taskbar_is_light() -> bool {
    let mut value = 0_u32;
    let mut length = size_of::<u32>() as u32;
    // SAFETY: The key and the name are constant strings. `value` and `length`
    // are valid for the call, and `length` is the size of `value`. The flag
    // allows only a value of this size.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            THEME_KEY,
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut length),
        )
    };
    result.is_ok() && value != 0
}

/// Call `changed` after each change of the colours of Windows. The function
/// makes a thread that lives until the end of the program.
pub fn watch_theme(changed: impl Fn() + Send + 'static) {
    let watch = move || {
        let mut key = HKEY::default();
        // SAFETY: The name is a constant string, and `key` is valid for the
        // call. The key stays open while the thread lives.
        let opened =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, THEME_KEY, None, KEY_NOTIFY, &mut key) };
        if opened.is_err() {
            return;
        }
        // SAFETY: `key` is open. With no event and no asynchronous mode, the
        // call waits until the key changes.
        while unsafe {
            RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false)
        }
        .is_ok()
        {
            changed();
        }
        // SAFETY: `key` is open, and nothing uses it after this call.
        let _ = unsafe { RegCloseKey(key) };
    };
    // With no thread, the icon keeps its colour until the next change of the
    // state.
    let _ = std::thread::Builder::new()
        .name("theme".to_owned())
        .spawn(watch);
}

/// Tell if "Animation effects" is on in Windows.
pub fn animations_are_on() -> bool {
    let mut on = BOOL(1);
    // SAFETY: The action writes one BOOL to the pointer, and `on` is valid
    // for the call.
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            Default::default(),
        )
    };
    result.is_err() || on.as_bool()
}

/// The size of a tray icon, in pixels.
pub fn tray_icon_size() -> u32 {
    // SAFETY: The call reads one number and has no precondition.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    u32::try_from(size)
        .ok()
        .filter(|size| *size > 0)
        .unwrap_or(16)
}

/// Find the popup: the only GPUI window of this thread.
fn popup_window() -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let mut name = [0_u16; 64];
        // SAFETY: `window` comes from the system, and `name` is a valid buffer.
        let length = unsafe { GetClassNameW(window, &mut name) };
        let name = String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)]);
        if name != GPUI_WINDOW_CLASS {
            return BOOL(1);
        }
        // SAFETY: `found` is the pointer that `popup_window` gives below. It
        // is valid for the time of the enumeration.
        unsafe { *(found.0 as *mut Option<HWND>) = Some(window) };
        BOOL(0)
    }
    let mut found: Option<HWND> = None;
    // SAFETY: `look` has the correct type. `found` lives longer than the call.
    let _ = unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(look),
            LPARAM(&raw mut found as isize),
        )
    };
    found
}

fn popup_height(logical: f32, dpi: u32, frame: i32) -> i32 {
    (logical * dpi as f32 / NORMAL_DPI).round() as i32 + frame
}

/// Give the content of the popup a height in logical pixels. The top edge or the bottom edge
/// stays in place. Call it on the thread of the window.
pub fn set_popup_height(height: f32, keep_top: bool) {
    let Some(window) = popup_window() else {
        return;
    };
    let mut rect = RECT::default();
    let mut content = RECT::default();
    // SAFETY: `window` is a window of this thread, and both buffers are valid for
    // the calls. The size changes, and the order and the focus do not.
    unsafe {
        if GetWindowRect(window, &mut rect).is_err() || GetClientRect(window, &mut content).is_err()
        {
            return;
        }
        // Windows adds an invisible frame at the bottom of the content.
        let frame = (rect.bottom - rect.top) - (content.bottom - content.top);
        let height = popup_height(height, GetDpiForWindow(window), frame);
        if height == rect.bottom - rect.top {
            return;
        }
        let top = if keep_top {
            rect.top
        } else {
            rect.bottom - height
        };
        let _ = SetWindowPos(
            window,
            None,
            rect.left,
            top,
            rect.right - rect.left,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_frame_keeps_its_physical_size_at_each_scale() {
        for (dpi, settings, checks) in [
            (96, 321, 288),
            (120, 401, 360),
            (144, 482, 432),
            (192, 642, 576),
        ] {
            for frame in [0, 8] {
                assert_eq!(popup_height(321.0, dpi, frame), settings + frame);
                assert_eq!(popup_height(288.0, dpi, frame), checks + frame);
            }
        }
    }
}
