use serde_json::{Value, json};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_HWNDPARENT, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, WS_EX_APPWINDOW,
        WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    },
};

use crate::windows::{
    native_window_list::list_state::NativeWindowListState,
    native_window_visibility::is_taskbar_hidden,
};

use super::process_image_path::process_image_path;

pub(super) fn read_native_window(
    hwnd: HWND,
    state: &mut NativeWindowListState,
) -> Result<Option<Value>, String> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == state.own_pid {
        return Ok(None);
    }

    let mut title_buffer = [0u16; 2048];
    let title_length = unsafe { GetWindowTextW(hwnd, &mut title_buffer) };
    if title_length <= 0 {
        return Ok(None);
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return Ok(None);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Ok(None);
    }

    let extended_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    let has_owner = unsafe { GetWindowLongPtrW(hwnd, GWL_HWNDPARENT) } != 0;
    let taskbar_hidden = is_taskbar_hidden(
        visible,
        extended_style & WS_EX_TOOLWINDOW.0 as isize != 0,
        extended_style & WS_EX_LAYERED.0 as isize != 0,
        has_owner,
        extended_style & WS_EX_APPWINDOW.0 as isize != 0,
    );
    let image_path = process_image_path(pid)?;
    let title = String::from_utf16_lossy(&title_buffer[..title_length as usize]);

    Ok(Some(json!({
        "id": (hwnd.0 as isize).to_string(),
        "title": title,
        "pid": pid as i32,
        "imagePath": image_path,
        "x": rect.left,
        "y": rect.top,
        "width": width,
        "height": height,
        "visible": visible,
        "taskbarHidden": taskbar_hidden,
        "minimized": unsafe { IsIconic(hwnd) }.as_bool(),
        "maximized": unsafe { IsZoomed(hwnd) }.as_bool(),
        "focused": hwnd == state.foreground,
    })))
}
