use super::covers_monitor;

#[test]
fn applies_the_existing_two_pixel_monitor_edge_tolerance() {
    assert!(covers_monitor(2, 2, 1918, 1078, 0, 0, 1920, 1080));
    assert!(!covers_monitor(3, 0, 1920, 1080, 0, 0, 1920, 1080));
    assert!(!covers_monitor(0, 0, 1917, 1080, 0, 0, 1920, 1080));
}
