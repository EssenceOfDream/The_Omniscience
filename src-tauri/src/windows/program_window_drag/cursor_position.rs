use super::bounds::DragBounds;

const TITLEBAR_HEIGHT_LOGICAL: f64 = 24.0;
const TITLEBAR_TOP_OFFSET_LOGICAL: f64 = 1.0 - TITLEBAR_HEIGHT_LOGICAL;

pub(super) fn cursor_position(
    bounds: DragBounds,
    mode: &str,
    direction: &str,
    dpi: u32,
    has_custom_titlebar: bool,
) -> (i32, i32) {
    let x = bounds.x + bounds.width / 2;
    let titlebar_center_y = if has_custom_titlebar {
        let dpi_scale = dpi as f64 / 96.0;
        let titlebar_top = bounds.y + (TITLEBAR_TOP_OFFSET_LOGICAL * dpi_scale).round() as i32;
        let titlebar_height = (TITLEBAR_HEIGHT_LOGICAL * dpi_scale).round() as i32;
        titlebar_top + titlebar_height / 2
    } else {
        bounds.y + 20.min((bounds.height / 3).max(1))
    };
    if mode != "resize" {
        return (x, titlebar_center_y);
    }

    match direction {
        "nw" => (bounds.x, bounds.y),
        "n" => (x, bounds.y),
        "ne" => (bounds.x + bounds.width - 1, bounds.y),
        "e" => (bounds.x + bounds.width - 1, bounds.y + bounds.height / 2),
        "se" => (bounds.x + bounds.width - 1, bounds.y + bounds.height - 1),
        "s" => (x, bounds.y + bounds.height - 1),
        "sw" => (bounds.x, bounds.y + bounds.height - 1),
        "w" => (bounds.x, bounds.y + bounds.height / 2),
        _ => (x, titlebar_center_y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_drag_modes_and_resize_edges_to_window_coordinates() {
        let bounds = DragBounds {
            x: 100,
            y: 120,
            width: 800,
            height: 600,
        };
        assert_eq!(cursor_position(bounds, "move", "", 96, true), (500, 109));
        assert_eq!(cursor_position(bounds, "move", "", 192, true), (500, 98));
        assert_eq!(cursor_position(bounds, "move", "", 96, false), (500, 140));
        for (direction, expected) in [
            ("nw", (100, 120)),
            ("n", (500, 120)),
            ("ne", (899, 120)),
            ("w", (100, 420)),
            ("e", (899, 420)),
            ("sw", (100, 719)),
            ("s", (500, 719)),
            ("se", (899, 719)),
        ] {
            assert_eq!(
                cursor_position(bounds, "resize", direction, 96, true),
                expected
            );
        }
    }
}
