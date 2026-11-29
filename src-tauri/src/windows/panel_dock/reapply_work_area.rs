use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{SPI_SETWORKAREA, SPIF_SENDCHANGE, SystemParametersInfoW},
};

use super::appbar_state::AppBarState;

pub(super) fn reapply_work_area(state: &mut AppBarState) -> Result<bool, String> {
    let Some(mut reserved) = state.original_work_area else {
        return Ok(true);
    };
    for rectangle in state.rectangles.values() {
        reserved.top = reserved.top.max(rectangle.bottom);
    }
    if reserved.left >= reserved.right || reserved.top >= reserved.bottom {
        return Ok(false);
    }
    unsafe {
        SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&reserved as *const RECT as *mut RECT).cast()),
            SPIF_SENDCHANGE,
        )
    }
    .map_err(|error| format!("Could not reapply the Windows work area: {error}"))?;
    state.work_area_reserved = true;
    Ok(true)
}
