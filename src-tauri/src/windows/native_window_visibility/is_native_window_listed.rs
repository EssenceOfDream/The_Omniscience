use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GA_ROOT, GWL_EXSTYLE, GWL_HWNDPARENT, GetAncestor, GetWindowLongPtrW, GetWindowRect,
        GetWindowTextLengthW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, WS_EX_APPWINDOW,
        WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    },
};

use super::is_taskbar_hidden::is_taskbar_hidden;

pub(crate) fn is_native_window_listed(hwnd: isize, hidden: bool) -> bool {
    let window = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(Some(window)) }.as_bool()
        || unsafe { GetAncestor(window, GA_ROOT) } != window
        || unsafe { GetWindowTextLengthW(window) } <= 0
    {
        return false;
    }

    let mut process_id = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process_id));
    }
    if process_id == 0 || process_id == std::process::id() {
        return false;
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(window, &mut rect) }.is_err()
        || rect.right <= rect.left
        || rect.bottom <= rect.top
    {
        return false;
    }

    let visible = unsafe { IsWindowVisible(window) }.as_bool();
    let extended_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let has_owner = unsafe { GetWindowLongPtrW(window, GWL_HWNDPARENT) } != 0;
    let taskbar_hidden = is_taskbar_hidden(
        visible,
        extended_style & WS_EX_TOOLWINDOW.0 as isize != 0,
        extended_style & WS_EX_LAYERED.0 as isize != 0,
        has_owner,
        extended_style & WS_EX_APPWINDOW.0 as isize != 0,
    );

    if hidden {
        taskbar_hidden
    } else {
        visible && !taskbar_hidden
    }
}
