use super::is_taskbar_hidden::is_taskbar_hidden;

#[test]
fn matches_native_window_taskbar_visibility_rules() {
    assert!(!is_taskbar_hidden(true, false, false, false, false));
    assert!(is_taskbar_hidden(false, false, false, false, false));
    assert!(is_taskbar_hidden(true, true, false, false, false));
    assert!(is_taskbar_hidden(true, false, true, false, false));
    assert!(is_taskbar_hidden(true, false, false, true, false));
    assert!(!is_taskbar_hidden(true, false, false, true, true));
}
