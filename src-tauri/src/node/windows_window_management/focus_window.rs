use windows::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            BringWindowToTop, GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId,
            IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
        },
    },
};

pub(super) fn focus_window(window: HWND) -> bool {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground == window {
        return true;
    }
    let current_thread = unsafe { GetCurrentThreadId() };
    let foreground_thread = if foreground.0.is_null() {
        0
    } else {
        unsafe { GetWindowThreadProcessId(foreground, None) }
    };
    let target_thread = unsafe { GetWindowThreadProcessId(window, None) };

    if unsafe { IsIconic(window) }.as_bool() || !unsafe { IsWindowVisible(window) }.as_bool() {
        unsafe {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
    }

    let attached_foreground = foreground_thread != 0
        && current_thread != foreground_thread
        && unsafe { AttachThreadInput(current_thread, foreground_thread, true) }.as_bool();
    let attached_target = target_thread != 0
        && current_thread != target_thread
        && unsafe { AttachThreadInput(current_thread, target_thread, true) }.as_bool();

    unsafe {
        let _ = SetForegroundWindow(window);
        let _ = BringWindowToTop(window);
        let _ = SetFocus(Some(window));
    }
    let active = unsafe { GetForegroundWindow() };
    let active_root = unsafe { GetAncestor(active, GA_ROOT) };
    let target_root = unsafe { GetAncestor(window, GA_ROOT) };
    let focused = active == window || active_root == target_root;

    if attached_target {
        unsafe {
            let _ = AttachThreadInput(current_thread, target_thread, false);
        }
    }
    if attached_foreground {
        unsafe {
            let _ = AttachThreadInput(current_thread, foreground_thread, false);
        }
    }
    focused
}
