use serde_json::Value;

use super::{
    create_entry, delete_path, drop_paths, get_user_directories, list_directory, parent_directory,
    read_desktop_directory, rename_entry, write_dropped_files,
};

pub(in crate::node) fn dispatch(method: &str, payload: &Value) -> Result<Option<Value>, String> {
    let result = match method {
        "list-directory" => list_directory::list_directory(payload).map(Some),
        "get-user-dirs" => get_user_directories::get_user_directories().map(Some),
        "read-desktop-directory" => Ok(Some(read_desktop_directory::read_desktop_directory(
            payload,
        ))),
        "create-folder" => create_entry::create_entry(payload, true).map(Some),
        "create-file" => create_entry::create_entry(payload, false).map(Some),
        "rename-path" => rename_entry::rename_entry(payload).map(Some),
        "delete-path" => delete_path::delete_path(payload).map(Some),
        "parent-directory" => parent_directory::parent_directory(payload).map(Some),
        "write-dropped-files" => write_dropped_files::write_dropped_files(payload).map(Some),
        "drop-paths" => drop_paths::drop_paths(payload).map(Some),
        _ => return Ok(None),
    };
    result
}
