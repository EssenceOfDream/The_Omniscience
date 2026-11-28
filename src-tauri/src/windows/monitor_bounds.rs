use std::mem::size_of;

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
};

pub(super) fn get_monitor_bounds(hwnd: usize, window_name: &str) -> Result<RECT, String> {
    let monitor = unsafe { MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return Err(format!(
            "Could not locate the {window_name} window's monitor"
        ));
    }

    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return Err(format!(
            "Could not read the {window_name} window's monitor bounds"
        ));
    }
    Ok(info.rcMonitor)
}
