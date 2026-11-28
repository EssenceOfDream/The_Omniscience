use serde_json::Value;
use windows::Win32::Foundation::HWND;

pub(super) struct NativeWindowListState {
    pub(super) foreground: HWND,
    pub(super) own_pid: u32,
    pub(super) windows: Vec<Value>,
    pub(super) error: Option<String>,
}
