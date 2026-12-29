use std::path::Path;
use std::sync::Arc;

pub(super) use plugin_tinyasr::pick_model;
pub(super) use plugin_zellij::command as zellij_command;

use neko_plugin::{InvokeRequest, Manifest, PluginError, Registration, Resources, RuntimePlugin};
use serde_json::Value;

use super::storage::{Reminder, TimerRecord};

struct LocalDiagnostics;
impl LocalDiagnostics {
    fn available_parallelism(&self) -> usize {
        std::thread::available_parallelism().map_or(0, |n| n.get())
    }
}

struct Entry {
    id: &'static str,
    manifest: &'static str,
    build: fn(&Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError>,
}

include!("entries.generated.rs");

pub(super) fn ids() -> impl ExactSizeIterator<Item = &'static str> {
    BUILTINS.iter().map(|entry| entry.id)
}

pub(super) fn registrations(
    dir: Option<&Path>,
    gate: &crate::files::Gate,
) -> Result<Vec<Registration>, PluginError> {
    BUILTINS
        .iter()
        .map(|entry| registration(entry, dir, gate))
        .collect()
}

fn registration(
    entry: &Entry,
    dir: Option<&Path>,
    gate: &crate::files::Gate,
) -> Result<Registration, PluginError> {
    let manifest: Manifest = serde_json::from_str(entry.manifest)
        .map_err(|err| PluginError::internal(err.to_string()))?;
    if manifest.id != entry.id {
        return Err(PluginError::internal("stale desktop plugin registry"));
    }
    // A fresh resource scope per plugin, intersected with its manifest. No
    // provider, terminal, filesystem or generic network bridge. The opt-in
    // AI plugin owns its constrained model client, not an HTTP proxy for JS.
    let mut host = Resources::default();
    host.provide("storage", TimerRecord::default());
    host.provide("notifications", Reminder::default());
    host.provide("diagnostics", LocalDiagnostics);
    if entry.id == "file-transfer" {
        host.provide("files", gate.clone());
    }
    if entry.id == "tinyasr" {
        host.provide(
            "asr-models",
            dir.map(|base| neko_plugin::AsrModelDirectory {
                path: base.join("asr").join(entry.id),
            }),
        );
    }
    let resources = host.scoped(&manifest.resources);
    Ok(Registration {
        manifest,
        plugin: (entry.build)(&resources),
        resources,
        configuration: false.into(),
    })
}

fn arguments(request: &InvokeRequest, allowed: &[&str]) -> Result<Value, PluginError> {
    let Ok(Value::Object(fields)) = serde_json::from_slice(&request.payload) else {
        return Err(PluginError::invalid_argument(
            "expected a plugin JSON object",
        ));
    };
    if fields.keys().any(|name| !allowed.contains(&name.as_str())) {
        return Err(PluginError::invalid_argument("unknown plugin argument"));
    }
    Ok(Value::Object(fields))
}
