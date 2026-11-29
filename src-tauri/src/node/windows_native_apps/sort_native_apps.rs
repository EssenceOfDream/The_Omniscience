use std::cmp::Ordering;

use serde_json::Value;
use windows::{
    Win32::Globalization::{
        COMPARE_STRING_FLAGS, CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringEx,
    },
    core::w,
};

pub(super) fn sort_native_apps(apps: &mut [Value]) -> Result<(), String> {
    let mut comparison_failed = false;
    apps.sort_by(|left, right| {
        let left_name = left.get("name").and_then(Value::as_str).unwrap_or_default();
        let right_name = right
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let left_utf16 = left_name.encode_utf16().collect::<Vec<_>>();
        let right_utf16 = right_name.encode_utf16().collect::<Vec<_>>();
        let result = unsafe {
            CompareStringEx(
                w!("ru-RU"),
                COMPARE_STRING_FLAGS(0),
                &left_utf16,
                &right_utf16,
                None,
                None,
                None,
            )
        };
        match result {
            CSTR_LESS_THAN => Ordering::Less,
            CSTR_EQUAL => Ordering::Equal,
            CSTR_GREATER_THAN => Ordering::Greater,
            _ => {
                comparison_failed = true;
                left_name.cmp(right_name)
            }
        }
    });

    if comparison_failed {
        return Err("Could not sort native apps using the Russian Windows locale".to_string());
    }
    Ok(())
}
