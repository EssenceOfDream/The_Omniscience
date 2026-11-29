pub(super) fn expand_environment_variables(value: &str) -> String {
    let mut expanded = String::with_capacity(value.len());
    let mut remainder = value;

    while let Some(start) = remainder.find('%') {
        expanded.push_str(&remainder[..start]);
        let after_start = &remainder[start + 1..];
        let Some(end) = after_start.find('%') else {
            expanded.push_str(&remainder[start..]);
            return expanded;
        };
        let name = &after_start[..end];
        let replacement = std::env::vars_os()
            .find(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
            .map(|(_, value)| value.to_string_lossy().into_owned());
        if let Some(replacement) = replacement {
            expanded.push_str(&replacement);
        } else {
            expanded.push_str(&remainder[start..start + end + 2]);
        }
        remainder = &after_start[end + 1..];
    }

    expanded.push_str(remainder);
    expanded
}
