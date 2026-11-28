use std::path::PathBuf;

pub(super) struct ClipboardSnapshot {
    pub(super) paths: Vec<PathBuf>,
    pub(super) is_cut: bool,
}
