use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::node::NodeRuntime;

use super::{format_native_apps::format_native_apps, load_native_apps::load_native_apps};

pub(in crate::node) async fn list_native_apps(
    runtime: Arc<Mutex<NodeRuntime>>,
) -> Result<Value, String> {
    format_native_apps(&load_native_apps(runtime).await?)
}
