use crate::files::Gate;
use neko_plugin::{BoxFuture, PluginConfiguration, PluginError, Resources, RuntimePlugin};
use std::sync::Arc;

// The only resource the desktop plugin receives is the window's enable gate.
// Files are selected on a particular native terminal, never by path from JS.
pub(super) fn build(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(resources.require::<Gate>("files")?)
}

impl RuntimePlugin for Gate {
    fn id(&self) -> &'static str {
        "file-transfer"
    }

    fn configure(&self, config: PluginConfiguration) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            self.set(config.enabled);
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            self.set(false);
            Ok(())
        })
    }
}
