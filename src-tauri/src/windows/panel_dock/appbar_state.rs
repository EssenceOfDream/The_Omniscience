use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::RECT;

#[derive(Default)]
pub(super) struct AppBarState {
    pub(super) appbars: HashSet<usize>,
    pub(super) rectangles: HashMap<usize, RECT>,
    pub(super) original_work_area: Option<RECT>,
    pub(super) work_area_reserved: bool,
}
