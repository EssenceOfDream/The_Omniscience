pub(super) fn validate(id: &str, mode: &str, direction: Option<&str>) -> Result<usize, String> {
    let hwnd = id
        .parse::<usize>()
        .ok()
        .filter(|hwnd| *hwnd > 0 && hwnd.to_string() == id)
        .ok_or_else(|| "A valid native-window id is required".to_string())?;
    if mode != "move" && mode != "resize" {
        return Err("Unsupported native-window drag mode".to_string());
    }
    if mode == "resize"
        && !matches!(
            direction,
            Some("nw" | "n" | "ne" | "w" | "e" | "sw" | "s" | "se")
        )
    {
        return Err("Unsupported native-window resize direction".to_string());
    }
    Ok(hwnd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_native_window_drag_requests() {
        assert_eq!(validate("123", "move", None), Ok(123));
        assert_eq!(validate("123", "resize", Some("nw")), Ok(123));
        assert!(validate("0", "move", None).is_err());
        assert!(validate("0123", "move", None).is_err());
        assert!(validate("123", "rotate", None).is_err());
        assert!(validate("123", "resize", Some("north")).is_err());
    }
}
