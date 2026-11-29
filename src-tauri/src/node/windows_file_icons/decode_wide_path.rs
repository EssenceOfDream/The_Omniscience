pub(super) fn decode_wide_path(value: &[u16]) -> Option<String> {
    let end = value.iter().position(|character| *character == 0)?;
    if end == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&value[..end]))
}
