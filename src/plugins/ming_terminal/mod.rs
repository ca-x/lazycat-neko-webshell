//! A single explicitly started, owner-managed share. Enabling the plugin never starts a tunnel.
use neko_plugin::{PluginError, Resources, RuntimePlugin};
use std::sync::Arc;

#[cfg(target_os = "linux")]
mod device;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod peer;
#[cfg(target_os = "linux")]
mod publication;
#[cfg(target_os = "linux")]
mod runtime;
#[cfg(target_os = "linux")]
mod sharing;
#[cfg(target_os = "linux")]
mod source;

#[cfg(target_os = "linux")]
pub(crate) use runtime::{Manager, post};

const ID: &str = "ming-terminal";

pub fn register(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    let manager = resources.require::<Arc<Manager>>(ID)?;
    Ok(manager.as_ref().clone())
}

#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub(crate) struct Manager;

#[cfg(not(target_os = "linux"))]
impl RuntimePlugin for Manager {
    fn id(&self) -> &'static str {
        ID
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) async fn post() -> axum::http::StatusCode {
    axum::http::StatusCode::NOT_IMPLEMENTED
}
