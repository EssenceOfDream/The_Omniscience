use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetWindowRect, HWND_BOTTOM, HWND_NOTOPMOST, IsWindow, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos,
    },
};

use crate::windows::monitor_bounds::get_monitor_bounds;

pub(super) fn set_desktop_bottom(hwnd: usize) -> Result<bool, String> {
    let window = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return Ok(false);
    }
    let bounds = get_monitor_bounds(hwnd, "desktop")?;
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;

    unsafe {
        SetWindowPos(
            window,
            Some(HWND_NOTOPMOST),
            bounds.left,
            bounds.top,
            width,
            height,
            SWP_NOACTIVATE,
        )
    }
    .map_err(|error| {
        let code = error.code().0 as u32 & 0xffff;
        if code == 5 {
            "access_denied".to_string()
        } else {
            format!("SetWindowPos(HWND_NOTOPMOST) failed: {code}")
        }
    })?;

    unsafe {
        SetWindowPos(
            window,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
        )
    }
    .map_err(|error| {
        let code = error.code().0 as u32 & 0xffff;
        if code == 5 {
            "access_denied".to_string()
        } else {
            format!("SetWindowPos(HWND_BOTTOM) failed: {code}")
        }
    })?;

    let mut actual = RECT::default();
    if unsafe { GetWindowRect(window, &mut actual) }.is_err()
        || actual.left != bounds.left
        || actual.top != bounds.top
        || actual.right != bounds.right
        || actual.bottom != bounds.bottom
    {
        return Err("Desktop window did not cover its monitor after repositioning".to_string());
    }
    Ok(true)
}
