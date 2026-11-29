mod build_clipboard_payload;
#[cfg(test)]
mod build_clipboard_payload_tests;
mod clear_file_clipboard;
mod clipboard_lock;
mod clipboard_snapshot;
mod dispatch;
mod dispatch_sync;
mod paste_files;
mod read_file_clipboard;
mod set_desktop_clipboard;
mod set_file_clipboard;
mod validate_clipboard_paths;
#[cfg(test)]
mod validate_clipboard_paths_tests;
mod validate_paste_destination;
mod with_open_clipboard;

pub(super) use dispatch::dispatch;
