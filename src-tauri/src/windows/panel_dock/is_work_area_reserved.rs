use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    },
};

use super::appbar_state::AppBarState;

pub(super) fn is_work_area_reserved(state: &AppBarState) -> Result<bool, String> {
    let mut current = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut current as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_err(|error| format!("Could not verify the Windows work area: {error}"))?;
    Ok(state
        .rectangles
        .values()
        .all(|rectangle| current.top >= rectangle.bottom - 2))
}
