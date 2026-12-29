use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use neko_plugin::{
    AsrModelDirectory, BoxFuture, InvokeReply, InvokeRequest, PluginConfiguration, PluginError,
    Resources, RuntimePlugin,
};
use serde_json::json;
use tokio::task::JoinHandle;

use super::arguments;
#[path = "../../../plugin/asr/model.rs"]
mod transport;
use transport::{download, verify};
#[path = "../model.rs"]
mod model;
#[path = "../recognizer.rs"]
mod recognizer;
mod capture {
    include!("capture.rs");
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
const MAX_FILE: u64 = 64 * 1024 * 1024;

// Called on the NSH surface, never on the Rutis worker. Neither a path nor
// model bytes cross the JS bridge. A stale picker cannot install after disable.
pub(in crate::plugins::desktop) async fn pick_model(ticket: String) -> InvokeRequest {
    use nsh_core::{file_dialog::FileFilter, picker::FilePickRequest, prelude::pick_files};
    let picker = FilePickRequest::default()
        .max_size(MAX_FILE)
        .filter(FileFilter::new("TinyASR (.tzf.gz / .tzf)", ["gz", "tzf"]));
    let (operation, payload) = match pick_files(picker).await.pop() {
        Some(file) => {
            // Copying a full language pack must not block surface input. An
            // empty or oversized pick fails verification like any invalid pack.
            let payload = tokio::task::spawn_blocking(move || file.data.bytes().to_vec())
                .await
                .unwrap_or_default();
            ("install", payload)
        }
        None => ("dismiss", Vec::new()),
    };
    let mut target = neko_plugin::TargetRequest::default();
    target.metadata.insert("ticket".into(), ticket);
    InvokeRequest {
        target,
        operation: operation.into(),
        content_type: "application/octet-stream".into(),
        payload,
    }
}

pub(super) fn build(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(TinyAsr {
        directory: resources.require::<Option<AsrModelDirectory>>("asr-models")?,
        jobs: Mutex::default(),
    }))
}

struct TinyAsr {
    directory: Arc<Option<AsrModelDirectory>>,
    jobs: Mutex<Jobs>,
}

#[derive(Default)]
struct Jobs {
    picker: Option<u64>,
    current: Option<Job>,
}

struct Job {
    id: u64,
    stop: Option<mpsc::Sender<()>>,
    phase: Arc<Mutex<&'static str>>,
    task: JoinHandle<Result<String, &'static str>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn invalid() -> PluginError {
    PluginError::invalid_argument("Invalid TinyASR operation or expired request")
}

fn failed(_: impl std::fmt::Display) -> PluginError {
    PluginError::unavailable("TinyASR unavailable")
}

impl TinyAsr {
    fn start(&self, dir: PathBuf, request: InvokeRequest) -> Result<InvokeReply, PluginError> {
        let mut jobs = self.jobs.lock().unwrap();
        if jobs.current.is_some() {
            return Err(PluginError::failed_precondition("TinyASR busy"));
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let phase = Arc::new(Mutex::new("installing"));
        let mut stop = None;
        let task = match request.operation.as_str() {
            "import" => {
                arguments(&request, &[])?;
                jobs.picker = Some(id);
                return InvokeReply::json("ok", &json!(id));
            }
            "install" | "dismiss" => {
                let ticket = request
                    .target
                    .metadata
                    .get("ticket")
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or_else(invalid)?;
                if request.content_type != "application/octet-stream" || jobs.picker != Some(ticket)
                {
                    return Err(invalid());
                }
                jobs.picker = None;
                if request.operation == "dismiss" {
                    return InvokeReply::json("ok", &json!({"status":"idle"}));
                }
                tokio::spawn(async move {
                    model::install(&dir, request.payload, None)
                        .await
                        .map_err(|_| "invalidPack")?;
                    Ok(String::new())
                })
            }
            "download" => {
                let args = arguments(&request, &["modelId"])?;
                let pack = model::pack(args["modelId"].as_str().ok_or_else(invalid)?)?;
                *phase.lock().unwrap() = "downloading";
                let progress = phase.clone();
                tokio::spawn(async move {
                    let bytes = pack.fetch().await.map_err(|_| "download")?;
                    *progress.lock().unwrap() = "installing";
                    model::install(&dir, bytes, Some(pack))
                        .await
                        .map_err(|_| "invalidPack")?;
                    Ok(String::new())
                })
            }
            "language" => {
                let args = arguments(&request, &["modelId", "language"])?;
                model::required(&dir)?.select(
                    &dir,
                    args["modelId"].as_str().ok_or_else(invalid)?,
                    args["language"].as_str().ok_or_else(invalid)?,
                )?;
                return InvokeReply::json("ok", &json!({"status":"complete"}));
            }
            "remove" => {
                arguments(&request, &[])?;
                *phase.lock().unwrap() = "removing";
                tokio::spawn(async move {
                    match tokio::fs::remove_dir_all(dir).await {
                        Ok(()) => Ok(String::new()),
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
                        Err(_) => Err("remove"),
                    }
                })
            }
            "record" => {
                arguments(&request, &[])?;
                let active = model::required(&dir)?;
                *phase.lock().unwrap() = "opening";
                let (tx, rx) = mpsc::channel();
                stop = Some(tx);
                let progress = phase.clone();
                tokio::spawn(async move {
                    let started = progress.clone();
                    let samples = tokio::task::spawn_blocking(move || {
                        capture::record(rx, || *started.lock().unwrap() = "recording")
                    })
                    .await
                    .map_err(|_| "microphone")??;
                    *progress.lock().unwrap() = "decoding";
                    let text = active
                        .transcribe(&dir, samples)
                        .await
                        .map_err(|_| "recognition")?;
                    if text.is_empty() {
                        return Err("silent");
                    }
                    Ok(text)
                })
            }
            _ => return Err(invalid()),
        };
        jobs.picker = None;
        let status = *phase.lock().unwrap();
        jobs.current = Some(Job {
            id,
            stop,
            phase,
            task,
        });
        InvokeReply::json("ok", &json!({"id":id, "status":status}))
    }

    async fn control(&self, action: &str, id: Option<u64>) -> Result<InvokeReply, PluginError> {
        let mut job = {
            let mut jobs = self.jobs.lock().unwrap();
            if id.is_none() {
                jobs.picker = None;
                if jobs.current.is_none() {
                    return InvokeReply::json("ok", &json!({"status":"idle"}));
                }
            }
            let job = jobs
                .current
                .as_mut()
                .filter(|j| id.is_none_or(|i| i == j.id))
                .ok_or_else(invalid)?;
            if action == "finish" {
                // The 60 s limit may have fired between the last poll and
                // Finish. In that case return the existing decode/result.
                let mut phase = job.phase.lock().unwrap();
                match *phase {
                    "recording" => {
                        let _ = job.stop.take().ok_or_else(invalid)?.send(());
                        *phase = "decoding";
                    }
                    "decoding" => (),
                    _ => return Err(invalid()),
                }
            }
            if action != "cancel" && !job.task.is_finished() {
                return InvokeReply::json(
                    "ok",
                    &json!({"id":job.id, "status": *job.phase.lock().unwrap()}),
                );
            }
            jobs.current.take().unwrap()
        };
        if action == "cancel" {
            job.stop.take(); // disconnect the capture worker even when the async task is aborted
            job.task.abort();
            let _ = (&mut job.task).await;
            return InvokeReply::json("ok", &json!({"status":"idle"}));
        }
        // Consume a transcript exactly once. No microphone bytes or accumulated
        // history are held in the plugin after delivery.
        match (&mut job.task).await.map_err(failed)? {
            Ok(text) => {
                InvokeReply::json("ok", &json!({"id":id, "status":"complete", "text":text}))
            }
            Err(error) => {
                InvokeReply::json("ok", &json!({"id":id, "status":"failed", "error":error}))
            }
        }
    }
}

impl RuntimePlugin for TinyAsr {
    fn id(&self) -> &'static str {
        "tinyasr"
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            let dir = &self
                .directory
                .as_ref()
                .as_ref()
                .ok_or_else(|| failed("no data directory"))?
                .path;
            match request.operation.as_str() {
                "status" => {
                    arguments(&request, &[])?;
                    InvokeReply::json(
                        "ok",
                        &json!({"models": *model::PACKS, "active":model::current(dir)}),
                    )
                }
                action @ ("state" | "finish" | "cancel") => {
                    let args = arguments(&request, &["id"])?;
                    self.control(action, Some(args["id"].as_u64().ok_or_else(invalid)?))
                        .await
                }
                _ => self.start(dir.clone(), request),
            }
        })
    }

    fn configure(&self, config: PluginConfiguration) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            if !config.enabled {
                self.control("cancel", None).await?;
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move { self.control("cancel", None).await.map(|_| ()) })
    }
}

#[cfg(test)]
mod tests {
    include!("tests.rs");
}
