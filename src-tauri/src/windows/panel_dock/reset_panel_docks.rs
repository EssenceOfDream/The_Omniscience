use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_REMOVE};

use super::{
    appbar_data::appbar_data, restore_work_area::restore_work_area, state::with_appbar_state,
};

pub(crate) fn reset_panel_docks() -> Result<bool, String> {
    with_appbar_state(|state| {
        let appbars = state.appbars.iter().copied().collect::<Vec<_>>();
        let mut removed = true;
        for hwnd in appbars {
            let mut data = appbar_data(hwnd, Default::default());
            if unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) } == 0 {
                removed = false;
            }
        }
        state.appbars.clear();
        state.rectangles.clear();
        let restored = restore_work_area(state)?;
        Ok(removed && restored)
    })
}
