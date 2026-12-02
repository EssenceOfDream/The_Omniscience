use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::node::filesystem::resolve_absolute_path;

pub(super) fn resolve_output_path(payload: &Value) -> Value {
    match resolve_output_path_inner(payload) {
        Ok(path) => json!({ "ok": true, "path": path }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn resolve_output_path_inner(payload: &Value) -> Result<String, String> {
    let raw_path = payload
        .as_array()
        .and_then(|arguments| arguments.first())
        .and_then(Value::as_str)
        .ok_or_else(|| "Путь пуст".to_string())?;
    let trimmed_path = raw_path.trim();
    if trimmed_path.is_empty() {
        return Err("Путь пуст".to_string());
    }

    let unquoted_path = trimmed_path.strip_prefix('"').unwrap_or(trimmed_path);
    let unquoted_path = unquoted_path.strip_suffix('"').unwrap_or(unquoted_path);
    let path = PathBuf::from(unquoted_path);
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(path)
    };
    let path = resolve_absolute_path(path.to_str(), "Путь пуст")?;

    fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    if !fs::metadata(&path)
        .map_err(|error| error.to_string())?
        .is_dir()
    {
        return Err("Это не папка".to_string());
    }

    let probe_path = path.join(format!(".write-test-{}", uuid::Uuid::new_v4()));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|error| error.to_string())?;
    fs::remove_file(probe_path).map_err(|error| error.to_string())?;

    Ok(path.to_string_lossy().into_owned())
}

pub(super) fn save_text_to_temp(payload: &Value) -> Value {
    let Some(text) = payload
        .as_array()
        .and_then(|arguments| arguments.first())
        .and_then(Value::as_str)
    else {
        return json!({ "ok": false, "error": "Ожидался текст" });
    };

    let directory = std::env::temp_dir().join(format!("omni-archiver-{}", std::process::id()));
    match save_text_to_temp_in(&directory, text) {
        Ok(path) => json!({ "ok": true, "path": path }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn save_text_to_temp_in(directory: &Path, text: &str) -> Result<String, String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let path = directory.join(format!("clip-{}.txt", uuid::Uuid::new_v4()));
    fs::write(&path, text).map_err(|error| error.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

pub(super) fn enumerate_paths(payload: &Value) -> Value {
    match enumerate_paths_inner(payload) {
        Ok(result) => result,
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn enumerate_paths_inner(payload: &Value) -> Result<Value, String> {
    let paths = payload
        .as_array()
        .and_then(|arguments| arguments.first())
        .and_then(Value::as_array)
        .ok_or_else(|| "Input paths must be an array".to_string())?;
    let mut directories = Vec::new();
    let mut files = Vec::new();
    let mut total_bytes = 0u64;

    for path in paths {
        let path = path
            .as_str()
            .ok_or_else(|| "Input paths must contain only strings".to_string())?;
        let source = Path::new(path);
        let metadata = fs::symlink_metadata(source).map_err(|error| error.to_string())?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        let base = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if metadata.is_dir() {
            directories.push(base.clone());
            enumerate_directory(
                source,
                Path::new(&base),
                &mut directories,
                &mut files,
                &mut total_bytes,
            )?;
        } else if metadata.is_file() {
            files.push(json!({
                "source": source.to_string_lossy(),
                "destRelative": base,
                "size": metadata.len(),
            }));
            total_bytes += metadata.len();
        }
    }

    Ok(json!({
        "ok": true,
        "directories": directories,
        "files": files,
        "totalBytes": total_bytes,
    }))
}

fn enumerate_directory(
    directory: &Path,
    relative_directory: &Path,
    directories: &mut Vec<String>,
    files: &mut Vec<Value>,
    total_bytes: &mut u64,
) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if file_type.is_symlink() {
            continue;
        }
        let source = entry.path();
        let relative = relative_directory.join(entry.file_name());
        if file_type.is_dir() {
            directories.push(relative.to_string_lossy().into_owned());
            enumerate_directory(&source, &relative, directories, files, total_bytes)?;
        } else if file_type.is_file() {
            let size = fs::metadata(&source)
                .map_err(|error| error.to_string())?
                .len();
            files.push(json!({
                "source": source.to_string_lossy(),
                "destRelative": relative.to_string_lossy(),
                "size": size,
            }));
            *total_bytes += size;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_returns_an_output_directory() {
        let root = std::env::temp_dir().join(format!("omni-archiver-{}", uuid::Uuid::new_v4()));
        let output = root.join("nested");
        let result = resolve_output_path(&json!([format!("\"{}\"", output.display())]));

        assert_eq!(result["ok"], true);
        assert_eq!(result["path"], output.to_string_lossy().as_ref());
        assert!(output.is_dir());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_empty_output_paths() {
        let result = resolve_output_path(&json!(["   "]));

        assert_eq!(result, json!({ "ok": false, "error": "Путь пуст" }));
    }

    #[test]
    fn saves_text_to_a_unique_temp_file() {
        let root = std::env::temp_dir().join(format!("omni-archiver-{}", uuid::Uuid::new_v4()));
        let first = save_text_to_temp_in(&root, "clipboard text").unwrap();
        let second = save_text_to_temp_in(&root, "other text").unwrap();

        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(&first).unwrap(), "clipboard text");
        assert_eq!(fs::read_to_string(&second).unwrap(), "other text");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn enumerates_files_and_nested_directories() {
        let root = std::env::temp_dir().join(format!("omni-enumerate-{}", uuid::Uuid::new_v4()));
        let nested = root.join("source").join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("source").join("root.txt"), "root").unwrap();
        fs::write(nested.join("child.txt"), "child").unwrap();
        let result = enumerate_paths(&json!([[root.join("source")]]));

        assert_eq!(result["ok"], true);
        assert_eq!(
            result["directories"],
            json!([
                "source",
                Path::new("source").join("nested").to_string_lossy()
            ])
        );
        assert_eq!(result["files"].as_array().unwrap().len(), 2);
        assert_eq!(result["totalBytes"], 9);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_non_string_temp_text() {
        assert_eq!(
            save_text_to_temp(&json!([null])),
            json!({ "ok": false, "error": "Ожидался текст" })
        );
    }
}
