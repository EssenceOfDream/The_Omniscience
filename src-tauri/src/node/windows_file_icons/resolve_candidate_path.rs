use std::path::{Path, PathBuf};

pub(super) fn resolve_candidate_path(shortcut_path: &Path, candidate: PathBuf) -> PathBuf {
    if candidate.is_absolute() {
        candidate
    } else {
        shortcut_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(candidate)
    }
}
