use super::{remove_panel_dock::remove_panel_dock, state::with_appbar_state};

pub(crate) fn release_panel_work_area(hwnd: usize) -> Result<bool, String> {
    with_appbar_state(|state| remove_panel_dock(state, hwnd))
}
