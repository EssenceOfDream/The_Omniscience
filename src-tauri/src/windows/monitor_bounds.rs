use std::mem::size_of;

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
};

fn get_monitor_info(
    hwnd: usize,
    window_name: &str,
) -> Result<windows::Win32::Graphics::Gdi::MONITORINFO, String> {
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
    Ok(info)
}

pub(super) fn get_monitor_bounds(hwnd: usize, window_name: &str) -> Result<RECT, String> {
    Ok(get_monitor_info(hwnd, window_name)?.rcMonitor)
}

pub(super) fn get_monitor_work_area(hwnd: usize, window_name: &str) -> Result<RECT, String> {
    Ok(get_monitor_info(hwnd, window_name)?.rcWork)
}
