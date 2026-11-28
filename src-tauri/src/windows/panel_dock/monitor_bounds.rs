use std::mem::size_of;

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
};

pub(super) fn monitor_bounds(hwnd: usize) -> Result<RECT, String> {
    let window = HWND(hwnd as *mut _);
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return Err("Could not locate the panel window's monitor".to_string());
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return Err("Could not read the panel window's monitor bounds".to_string());
    }
    Ok(info.rcMonitor)
}
