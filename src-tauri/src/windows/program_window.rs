mod is_supported_popup_url;
#[cfg(test)]
mod is_supported_popup_url_tests;
mod open_program;
mod popup_window_handler;
mod popup_window_id;
mod program_window_id;

use is_supported_popup_url::is_supported_popup_url;
pub(crate) use open_program::{open_extension_tab_window, open_program};
use popup_window_handler::popup_window_handler;
