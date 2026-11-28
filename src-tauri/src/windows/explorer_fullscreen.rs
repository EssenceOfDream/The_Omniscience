use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        FindWindowW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
    },
};
use windows::core::{PCWSTR, w};

use super::fullscreen_monitor_bounds::covers_monitor;

pub(crate) fn is_foreground_fullscreen_on_taskbar_monitor(
    excluded_window_handle: usize,
) -> Result<bool, String> {
    let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }
        .map_err(|_| "Explorer taskbar window was not found".to_string())?;
    let foreground = unsafe { GetForegroundWindow() };
    if foreground == HWND::default()
        || foreground.0 as usize == excluded_window_handle
        || !unsafe { IsWindowVisible(foreground) }.as_bool()
        || unsafe { IsIconic(foreground) }.as_bool()
    {
        return Ok(false);
    }

    let taskbar_monitor = unsafe { MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST) };
    if taskbar_monitor.0.is_null() {
        return Err("Could not locate the Explorer taskbar monitor".to_string());
    }
    let foreground_monitor = unsafe { MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST) };
    if foreground_monitor != taskbar_monitor {
        return Ok(false);
    }

    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    if !unsafe { GetMonitorInfoW(taskbar_monitor, &mut monitor_info) }.as_bool() {
        return Err("Could not read the Explorer taskbar monitor bounds".to_string());
    }
    let mut window_bounds = RECT::default();
    unsafe { GetWindowRect(foreground, &mut window_bounds) }
        .map_err(|_| "Could not read the foreground window bounds".to_string())?;

    let monitor_bounds = monitor_info.rcMonitor;
    Ok(covers_monitor(
        window_bounds.left,
        window_bounds.top,
        window_bounds.right,
        window_bounds.bottom,
        monitor_bounds.left,
        monitor_bounds.top,
        monitor_bounds.right,
        monitor_bounds.bottom,
    ))
}
