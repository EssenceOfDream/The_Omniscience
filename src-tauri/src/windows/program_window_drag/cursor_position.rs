use super::bounds::DragBounds;

pub(super) fn cursor_position(bounds: DragBounds, mode: &str, direction: &str) -> (i32, i32) {
    let x = bounds.x + bounds.width / 2;
    let y = bounds.y + 20.min((bounds.height / 3).max(1));
    if mode != "resize" {
        return (x, y);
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
        _ => (x, y),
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
        assert_eq!(cursor_position(bounds, "move", ""), (500, 140));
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
            assert_eq!(cursor_position(bounds, "resize", direction), expected);
        }
    }
}
