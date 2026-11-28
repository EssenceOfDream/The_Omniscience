use windows::Win32::Foundation::RECT;

use super::calculate_reserved_work_area;

#[test]
fn reserves_top_panel_and_clamps_to_monitor() {
    let result = calculate_reserved_work_area(
        RECT {
            left: -20,
            top: 20,
            right: 2000,
            bottom: 1100,
        },
        [RECT {
            left: 0,
            top: 20,
            right: 1920,
            bottom: 64,
        }]
        .into_iter(),
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        },
    );

    assert_eq!(
        result,
        Some(RECT {
            left: 0,
            top: 64,
            right: 1920,
            bottom: 1080,
        })
    );
}
