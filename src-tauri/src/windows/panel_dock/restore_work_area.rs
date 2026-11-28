use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{SPI_SETWORKAREA, SPIF_SENDCHANGE, SystemParametersInfoW},
};

use super::appbar_state::AppBarState;

pub(super) fn restore_work_area(state: &mut AppBarState) -> Result<bool, String> {
    let Some(original) = state.original_work_area else {
        state.work_area_reserved = false;
        return Ok(true);
    };
    if !state.work_area_reserved {
        state.original_work_area = None;
        return Ok(true);
    }
    unsafe {
        SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&original as *const RECT as *mut RECT).cast()),
            SPIF_SENDCHANGE,
        )
    }
    .map_err(|error| format!("Could not restore the Windows work area: {error}"))?;
    state.original_work_area = None;
    state.work_area_reserved = false;
    Ok(true)
}
