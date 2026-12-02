use std::process::Command;

use serde_json::{Value, json};

pub(super) async fn dispatch(method: &str, payload: &Value) -> Result<Option<Value>, String> {
    let commands = match hotspot_commands(method, payload) {
        Ok(Some(commands)) => commands,
        Ok(None) => return Ok(None),
        Err(error) => return Ok(Some(json!({ "success": false, "error": error }))),
    };

    let result = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        for arguments in commands {
            run_netsh(&arguments)?;
        }
        Ok(())
    })
    .await
    .map_err(|error| format!("Windows hotspot task failed: {error}"))?;
    Ok(Some(match result {
        Ok(()) => json!({ "success": true }),
        Err(error) => json!({ "success": false, "error": error }),
    }))
}

fn hotspot_commands(method: &str, payload: &Value) -> Result<Option<Vec<Vec<String>>>, String> {
    match method {
        "wifi:start-hotspot" => {
            let arguments = payload.as_array();
            let ssid = arguments
                .and_then(|arguments| arguments.first())
                .and_then(Value::as_str);
            let password = arguments
                .and_then(|arguments| arguments.get(1))
                .and_then(Value::as_str);

            let Some(ssid) =
                ssid.filter(|ssid| !ssid.trim().is_empty() && ssid.encode_utf16().count() <= 32)
            else {
                return Err("Имя точки доступа должно содержать от 1 до 32 символов".to_string());
            };
            let Some(password) =
                password.filter(|password| (8..=63).contains(&password.encode_utf16().count()))
            else {
                return Err("Пароль точки доступа должен содержать от 8 до 63 символов".to_string());
            };

            Ok(Some(vec![
                vec![
                    "wlan".to_string(),
                    "set".to_string(),
                    "hostednetwork".to_string(),
                    "mode=allow".to_string(),
                    format!("ssid={ssid}"),
                    format!("key={password}"),
                ],
                vec![
                    "wlan".to_string(),
                    "start".to_string(),
                    "hostednetwork".to_string(),
                ],
            ]))
        }
        "wifi:stop-hotspot" => Ok(Some(vec![vec![
            "wlan".to_string(),
            "stop".to_string(),
            "hostednetwork".to_string(),
        ]])),
        _ => Ok(None),
    }
}

fn run_netsh(arguments: &[String]) -> Result<(), String> {
    let mut command = Command::new("netsh.exe");
    command.args(arguments);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        Err(format!("netsh.exe exited with status {}", output.status))
    } else {
        Err(stderr)
    }
}

#[cfg(test)]
mod tests {
    use super::hotspot_commands;
    use serde_json::json;

    #[test]
    fn validates_hotspot_arguments_and_preserves_argument_boundaries() {
        assert_eq!(
            hotspot_commands(
                "wifi:start-hotspot",
                &json!(["office wifi", "a password with spaces"]),
            )
            .unwrap(),
            Some(vec![
                vec![
                    "wlan".to_string(),
                    "set".to_string(),
                    "hostednetwork".to_string(),
                    "mode=allow".to_string(),
                    "ssid=office wifi".to_string(),
                    "key=a password with spaces".to_string(),
                ],
                vec![
                    "wlan".to_string(),
                    "start".to_string(),
                    "hostednetwork".to_string(),
                ],
            ])
        );
        assert!(hotspot_commands("wifi:start-hotspot", &json!(["", "12345678"])).is_err());
        assert!(hotspot_commands("wifi:start-hotspot", &json!(["valid", "short"])).is_err());
        assert_eq!(
            hotspot_commands("wifi:stop-hotspot", &json!([])).unwrap(),
            Some(vec![vec![
                "wlan".to_string(),
                "stop".to_string(),
                "hostednetwork".to_string()
            ]])
        );
        assert_eq!(hotspot_commands("wifi:scan", &json!([])).unwrap(), None);
    }
}
