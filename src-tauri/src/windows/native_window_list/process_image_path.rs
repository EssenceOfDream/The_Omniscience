use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use super::read_process_image_path::read_process_image_path;

static IMAGE_PATH_CACHE: OnceLock<Mutex<HashMap<u32, Option<String>>>> = OnceLock::new();

pub(super) fn process_image_path(pid: u32) -> Result<Option<String>, String> {
    let cache = IMAGE_PATH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .map_err(|_| "The native process image cache is unavailable".to_string())?;
    if let Some(path) = cache.get(&pid) {
        return Ok(path.clone());
    }

    let path = read_process_image_path(pid);
    cache.insert(pid, path.clone());
    Ok(path)
}
