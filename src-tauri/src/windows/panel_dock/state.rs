use super::appbar_state::AppBarState;
use super::appbar_state_store::APPBAR_STATE;

pub(super) fn with_appbar_state<T>(
    operation: impl FnOnce(&mut AppBarState) -> Result<T, String>,
) -> Result<T, String> {
    let mut state = APPBAR_STATE
        .lock()
        .map_err(|_| "Windows panel dock state is unavailable".to_string())?;
    let state = state.get_or_insert_with(AppBarState::default);
    operation(state)
}
