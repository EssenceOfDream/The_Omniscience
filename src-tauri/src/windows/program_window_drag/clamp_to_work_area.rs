use std::mem::size_of;

use windows::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
};

use super::bounds::DragBounds;

pub(super) fn clamp_to_work_area(mut bounds: DragBounds) -> Result<DragBounds, String> {
    let requested = RECT {
        left: bounds.x,
        top: bounds.y,
        right: bounds.x.saturating_add(bounds.width.max(1)),
        bottom: bounds.y.saturating_add(bounds.height.max(1)),
    };
    let monitor = unsafe { MonitorFromRect(&requested, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return Err("Could not locate the window's work area".to_string());
    }

    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return Err("Could not read the window's work area".to_string());
    }
    let area = info.rcWork;
    let area_width = area.right - area.left;
    let area_height = area.bottom - area.top;
    if area_width <= 0 || area_height <= 0 {
        return Err("The window's work area has invalid bounds".to_string());
    }

    bounds.width = bounds.width.max(1).min(area_width);
    bounds.height = bounds.height.max(1).min(area_height);
    bounds.x = bounds.x.max(area.left).min(area.right - bounds.width);
    bounds.y = bounds.y.max(area.top).min(area.bottom - bounds.height);
    Ok(bounds)
}
