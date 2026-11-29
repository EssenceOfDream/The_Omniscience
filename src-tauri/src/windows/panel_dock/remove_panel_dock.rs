use windows::Win32::UI::Shell::{ABM_REMOVE, SHAppBarMessage};

use super::{
    appbar_data::appbar_data, appbar_state::AppBarState, reapply_work_area::reapply_work_area,
    restore_work_area::restore_work_area,
};

pub(super) fn remove_panel_dock(state: &mut AppBarState, hwnd: usize) -> Result<bool, String> {
    let was_registered = state.appbars.remove(&hwnd);
    let removed = if was_registered {
        let mut data = appbar_data(hwnd, Default::default());
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) != 0 }
    } else {
        true
    };
    state.rectangles.remove(&hwnd);
    let restored = if state.appbars.is_empty() {
        restore_work_area(state)?
    } else {
        reapply_work_area(state)?
    };
    Ok(removed && restored)
}
