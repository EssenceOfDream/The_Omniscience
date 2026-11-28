use std::mem::size_of;

use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    UI::Shell::{ABE_TOP, APPBARDATA},
};

pub(super) fn appbar_data(hwnd: usize, rect: RECT) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: HWND(hwnd as *mut _),
        uCallbackMessage: 0x8000 + 57,
        uEdge: ABE_TOP,
        rc: rect,
        lParam: LPARAM(0),
    }
}
