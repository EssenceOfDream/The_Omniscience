use std::sync::Mutex;

use super::appbar_state::AppBarState;

pub(super) static APPBAR_STATE: Mutex<Option<AppBarState>> = Mutex::new(None);
