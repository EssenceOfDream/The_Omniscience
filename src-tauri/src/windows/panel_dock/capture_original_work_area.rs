use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    },
};

use super::appbar_state::AppBarState;

pub(super) fn capture_original_work_area(state: &mut AppBarState) -> Result<(), String> {
    if state.original_work_area.is_some() {
        return Ok(());
    }
    let mut original = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut original as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_err(|error| format!("Could not capture the original Windows work area: {error}"))?;
    state.original_work_area = Some(original);
    Ok(())
}
