use windows::Win32::Foundation::RECT;

pub(super) fn calculate_reserved_work_area(
    original: RECT,
    rectangles: impl Iterator<Item = RECT>,
    monitor: RECT,
) -> Option<RECT> {
    let mut reserved = original;
    for rectangle in rectangles {
        reserved.top = reserved.top.max(rectangle.bottom);
    }
    if reserved.left >= reserved.right || reserved.top >= reserved.bottom {
        return None;
    }
    reserved.left = reserved.left.max(monitor.left);
    reserved.top = reserved.top.max(monitor.top);
    reserved.right = reserved.right.min(monitor.right);
    reserved.bottom = reserved.bottom.min(monitor.bottom);
    (reserved.top < reserved.bottom).then_some(reserved)
}

#[cfg(test)]
mod tests;
