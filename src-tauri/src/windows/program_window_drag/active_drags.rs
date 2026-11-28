use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
};

pub(super) static ACTIVE_DRAGS: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

pub(super) fn remove(hwnd: usize) -> Result<(), String> {
    ACTIVE_DRAGS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| "Active window drag state is unavailable".to_string())?
        .remove(&hwnd);
    Ok(())
}
