mod absolute_path;
mod create_entry;
mod delete_path;
mod dispatch;
mod drop_paths;
mod get_entry;
mod get_user_directories;
mod list_directory;
mod media_kind;
mod parent_directory;
mod read_desktop_directory;
mod rename_entry;
mod safe_entry_name;
#[cfg(test)]
mod tests;
mod write_dropped_files;

pub(super) use dispatch::dispatch;
pub(in crate::node) use drop_paths::drop_paths;

pub(crate) fn resolve_absolute_path(
    value: Option<&str>,
    error: &str,
) -> Result<std::path::PathBuf, String> {
    absolute_path::absolute_path(value, error)
}
