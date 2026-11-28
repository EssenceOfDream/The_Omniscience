mod set_desktop_bottom;
mod set_z_order;

pub(crate) fn set_shell_window_layer(hwnd: usize, layer: &str) -> Result<bool, String> {
    match layer {
        "desktop" => set_desktop_bottom::set_desktop_bottom(hwnd),
        "top" => set_z_order::set_z_order(hwnd),
        _ => Err("Unsupported shell window layer".to_string()),
    }
}

#[cfg(test)]
#[path = "shell_window_layer_tests.rs"]
mod tests;
