use neko_plugin::{PluginError, Resources, RuntimePlugin};
use std::sync::Arc;

mod control;
pub(crate) mod socket;

struct Rex;

impl RuntimePlugin for Rex {
    fn id(&self) -> &'static str {
        "rex"
    }
    fn terminal_backend(&self) -> Option<&'static str> {
        Some("Rex")
    }
}

#[allow(clippy::unnecessary_wraps)]
pub fn register(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Rex))
}
