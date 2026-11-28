use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    },
};

pub(super) fn set_z_order(hwnd: usize) -> Result<bool, String> {
    let window = HWND(hwnd as *mut _);
    match unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
        )
    } {
        Ok(()) => Ok(true),
        Err(error) if error.code().0 as u32 & 0xffff == 5 => Err("access_denied".to_string()),
        Err(_) => Ok(false),
    }
}
