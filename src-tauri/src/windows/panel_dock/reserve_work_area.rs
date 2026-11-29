use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{SPI_SETWORKAREA, SPIF_SENDCHANGE, SystemParametersInfoW},
};

use super::{
    appbar_state::AppBarState, calculate_reserved_work_area::calculate_reserved_work_area,
    capture_original_work_area::capture_original_work_area,
};

pub(super) fn reserve_work_area(state: &mut AppBarState, monitor: RECT) -> Result<bool, String> {
    capture_original_work_area(state)?;
    let original = state
        .original_work_area
        .ok_or_else(|| "The original Windows work area is unavailable".to_string())?;
    let Some(reserved) =
        calculate_reserved_work_area(original, state.rectangles.values().copied(), monitor)
    else {
        return Ok(false);
    };
    unsafe {
        SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&reserved as *const RECT as *mut RECT).cast()),
            SPIF_SENDCHANGE,
        )
    }
    .map_err(|error| format!("Could not reserve the Windows work area: {error}"))?;
    state.work_area_reserved = true;
    Ok(true)
}
