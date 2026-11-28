use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{FindWindowW, GetWindowRect},
};
use windows::core::{PCWSTR, w};

pub(crate) fn primary_taskbar_height() -> Result<Option<i32>, String> {
    let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok();
    let Some(taskbar) = taskbar else {
        return Ok(None);
    };

    let mut bounds = RECT::default();
    unsafe { GetWindowRect(taskbar, &mut bounds) }
        .map_err(|error| format!("Could not read the Explorer taskbar bounds: {error}"))?;
    Ok(Some(bounds.bottom - bounds.top))
}
