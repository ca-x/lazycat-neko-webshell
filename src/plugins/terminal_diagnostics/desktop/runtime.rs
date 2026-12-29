use std::sync::Arc;

use neko_plugin::{
    BoxFuture, InvokeReply, InvokeRequest, PluginError, Resources, RuntimePlugin, now_ms,
};
use serde_json::json;

use super::{LocalDiagnostics, arguments};

pub(super) fn build(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Diagnostics(resources.require("diagnostics")?)))
}

// Native counterpart of the browser-only manifest. No session or user data.
struct Diagnostics(Arc<LocalDiagnostics>);

impl RuntimePlugin for Diagnostics {
    fn id(&self) -> &'static str {
        "terminal-diagnostics"
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            if request.operation != "state" {
                return Err(PluginError::invalid_argument("unknown diagnostics action"));
            }
            arguments(&request, &[])?;
            let parallelism = self.0.available_parallelism();
            InvokeReply::json(
                "complete",
                &json!({
                    "version": 1,
                    "trace": {"sampledAtMs": now_ms()},
                    "performance": {"availableParallelism": parallelism},
                }),
            )
        })
    }
}
