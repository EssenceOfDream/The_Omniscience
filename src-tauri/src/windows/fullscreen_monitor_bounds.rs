pub(super) fn covers_monitor(
    window_left: i32,
    window_top: i32,
    window_right: i32,
    window_bottom: i32,
    monitor_left: i32,
    monitor_top: i32,
    monitor_right: i32,
    monitor_bottom: i32,
) -> bool {
    window_left <= monitor_left + 2
        && window_top <= monitor_top + 2
        && window_right >= monitor_right - 2
        && window_bottom >= monitor_bottom - 2
}

#[cfg(test)]
#[path = "fullscreen_monitor_bounds_tests.rs"]
mod tests;
