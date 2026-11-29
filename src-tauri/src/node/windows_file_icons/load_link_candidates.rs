use std::path::Path;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use super::{inspect_link::inspect_link, types::IconCandidate};

pub(super) fn load_link_candidates(path: &Path) -> Result<Vec<IconCandidate>, String> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|error| format!("Could not initialize shortcut inspection: {error}"))?;
    }
    let candidates = inspect_link(path);
    unsafe {
        CoUninitialize();
    }
    candidates
}
