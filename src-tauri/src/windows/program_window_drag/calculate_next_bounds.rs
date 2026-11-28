use super::bounds::DragBounds;

pub(super) fn calculate_next_bounds(
    initial: DragBounds,
    delta_x: i32,
    delta_y: i32,
    mode: &str,
    direction: &str,
    min_width: i32,
    min_height: i32,
) -> DragBounds {
    let mut next = initial;
    if mode == "move" {
        next.x += delta_x;
        next.y += delta_y;
        return next;
    }
    if mode != "resize" {
        return next;
    }

    if direction.contains('n') {
        next.height = min_height.max(initial.height - delta_y);
        next.y = initial.y + initial.height - next.height;
    }
    if direction.contains('s') {
        next.height = min_height.max(initial.height + delta_y);
    }
    if direction.contains('w') {
        next.width = min_width.max(initial.width - delta_x);
        next.x = initial.x + initial.width - next.width;
    }
    if direction.contains('e') {
        next.width = min_width.max(initial.width + delta_x);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_opposite_edges_when_resize_reaches_minimum_size() {
        let initial = DragBounds {
            x: 100,
            y: 120,
            width: 800,
            height: 600,
        };
        let resized = calculate_next_bounds(initial, 900, 700, "resize", "nw", 200, 150);
        assert_eq!(
            resized,
            DragBounds {
                x: 700,
                y: 570,
                width: 200,
                height: 150,
            }
        );
    }

    #[test]
    fn moves_from_the_initial_window_bounds() {
        let initial = DragBounds {
            x: -40,
            y: 75,
            width: 320,
            height: 240,
        };
        assert_eq!(
            calculate_next_bounds(initial, 25, -10, "move", "", 120, 80),
            DragBounds {
                x: -15,
                y: 65,
                ..initial
            }
        );
    }
}
