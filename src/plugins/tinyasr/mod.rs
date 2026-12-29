//! A server-side, offline ASR provider. Only an explicit `download` uses the network.
mod model;
mod recognizer;
#[cfg(test)]
mod tests;
mod upload;

use std::path::Path;
use std::sync::Arc;

use neko_plugin::{
    AsrModelDirectory, BoxFuture, InvokeReply, InvokeRequest, PluginConfiguration, PluginError,
    Resources, RuntimePlugin,
};
use serde_json::json;
use tokio::sync::Mutex;

use crate::plugin::asr::{
    audio,
    model::{download, verify},
};
pub(crate) use upload::upload;

const ID: &str = "tinyasr";

pub fn register(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(TinyAsr {
        directory: resources.require::<AsrModelDirectory>("asr-models")?,
        operation: Mutex::new(()),
    }))
}

struct TinyAsr {
    directory: Arc<AsrModelDirectory>,
    operation: Mutex<()>,
}

fn failed(error: impl std::fmt::Display) -> PluginError {
    PluginError::unavailable(error.to_string())
}

fn status(dir: &Path) -> Result<InvokeReply, PluginError> {
    let active = model::current(dir);
    InvokeReply::json(
        "ok",
        &json!({
            "ready": active.is_some(), "active": active,
            "models": *model::PACKS, "source": model::SOURCE,
            "maxSeconds": audio::MAX_SECONDS, "offline": true,
        }),
    )
}

impl RuntimePlugin for TinyAsr {
    fn id(&self) -> &'static str {
        ID
    }

    fn invoke(
        &self,
        mut request: InvokeRequest,
    ) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            let dir = self.directory.path.clone();
            if request.operation == "status" {
                return status(&dir);
            }
            let _guard = self.operation.try_lock().map_err(|_| {
                PluginError::resource_exhausted(
                    "TinyASR is busy; wait for the current operation to finish",
                )
            })?;
            let requested = if request.operation == "download" {
                let pack = model::pack(
                    request
                        .target
                        .metadata
                        .get("modelId")
                        .map_or("", String::as_str),
                )?;
                request.payload = pack.fetch().await.map_err(failed)?;
                Some(pack)
            } else {
                None
            };
            match request.operation.as_str() {
                "download" | "upload" => model::install(&dir, request.payload, requested).await?,
                "language" => {
                    let fields = &request.target.metadata;
                    model::required(&dir)?.select(
                        &dir,
                        fields.get("modelId").map_or("", String::as_str),
                        fields.get("language").map_or("", String::as_str),
                    )?;
                }
                "remove" => match tokio::fs::remove_dir_all(&dir).await {
                    Ok(()) => (),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                    Err(error) => return Err(failed(error)),
                },
                "transcribe" => {
                    audio::require_wav(&request.content_type)?;
                    let pcm = tokio::task::spawn_blocking(move || audio::pcm(&request.payload))
                        .await
                        .map_err(failed)??;
                    let text = model::required(&dir)?.transcribe(&dir, pcm).await?;
                    return InvokeReply::json("ok", &json!({"text": text}));
                }
                _ => return Err(PluginError::invalid_argument("unknown TinyASR operation")),
            }
            status(&dir)
        })
    }

    fn configure(
        &self,
        configuration: PluginConfiguration,
    ) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            if !configuration.enabled {
                drop(self.operation.lock().await);
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        self.configure(false.into())
    }
}
