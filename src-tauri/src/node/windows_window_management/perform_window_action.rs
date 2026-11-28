use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{
        IsWindow, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, ShowWindowAsync, WM_CLOSE,
    },
};

use crate::windows::native_window_focus::focus_window;

pub(super) fn perform_window_action(hwnd: isize, action: &str, maximize: bool) -> bool {
    let window = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return false;
    }
    match action {
        "focus" => focus_window(window),
        "minimize" => {
            unsafe {
                let _ = ShowWindowAsync(window, SW_MINIMIZE);
            }
            true
        }
        "maximize" => {
            unsafe {
                let _ = ShowWindowAsync(window, if maximize { SW_MAXIMIZE } else { SW_RESTORE });
            }
            true
        }
        "close" => unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() },
        _ => false,
    }
}
