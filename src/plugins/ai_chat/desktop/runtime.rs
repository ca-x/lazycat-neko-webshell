use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use neko_plugin::{
    BoxFuture, InvokeReply, InvokeRequest, PluginConfiguration, PluginError, Resources,
    RuntimePlugin,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::task::JoinHandle;

mod wire {
    include!("../wire.rs");
}
mod client {
    include!("client.rs");
}

pub(super) fn build(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Chat::default()))
}

// Identifiers survive a rapid disable/re-enable (including a new Rutis root).
static NEXT_JOB: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Chat(Mutex<Option<Job>>);

struct Job {
    id: u64,
    state: Arc<Mutex<Snapshot>>,
    task: JoinHandle<()>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Serialize)]
struct Snapshot {
    id: u64,
    status: &'static str,
    text: String,
    models: Vec<String>,
    error: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handle {
    id: u64,
}

fn invalid() -> PluginError {
    PluginError::invalid_argument("AI 请求参数不正确")
}

impl Chat {
    fn start(&self, request: InvokeRequest) -> Result<InvokeReply, PluginError> {
        let input = client::prepare(&request.operation, &request.payload).ok_or_else(invalid)?;
        let mut slot = self.0.lock().unwrap();
        if slot
            .as_ref()
            .is_some_and(|job| job.state.lock().unwrap().status == "running")
        {
            return Err(PluginError::failed_precondition("AI request in progress"));
        }
        let id = NEXT_JOB.fetch_add(1, Ordering::Relaxed);
        let state = Arc::new(Mutex::new(Snapshot {
            id,
            status: "running",
            text: String::new(),
            models: vec![],
            error: "",
        }));
        // The surface's single queue must remain available for cancellation,
        // other plugins and settings. A retired job never shares its snapshot.
        let output = state.clone();
        let task = tokio::spawn(async move {
            let result = client::send(input, &output).await;
            let mut state = output.lock().unwrap();
            match result {
                Ok(()) => state.status = "complete",
                Err(message) => {
                    state.status = "failed";
                    state.error = message;
                }
            }
        });
        *slot = Some(Job { id, state, task });
        InvokeReply::json("complete", &json!({"id": id, "status": "running"}))
    }

    async fn cancel(&self, id: Option<u64>) -> Result<(), PluginError> {
        let job = {
            let mut slot = self.0.lock().unwrap();
            if id.is_some() && slot.as_ref().map(|job| job.id) != id {
                return Err(invalid());
            }
            slot.take()
        };
        if let Some(mut job) = job {
            job.task.abort();
            let _ = (&mut job.task).await;
        }
        Ok(())
    }
}

impl RuntimePlugin for Chat {
    fn id(&self) -> &'static str {
        "ai-chat"
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            match request.operation.as_str() {
                "models" | "test" | "chat" => self.start(request),
                "state" | "cancel" => {
                    let Handle { id } =
                        serde_json::from_slice(&request.payload).map_err(|_| invalid())?;
                    if request.operation == "cancel" {
                        self.cancel(Some(id)).await?;
                        return InvokeReply::json("complete", &json!({"status":"idle"}));
                    }
                    let slot = self.0.lock().unwrap();
                    let job = slot
                        .as_ref()
                        .filter(|job| job.id == id)
                        .ok_or_else(invalid)?;
                    let state = job.state.lock().unwrap();
                    InvokeReply::json("complete", &json!(*state))
                }
                _ => Err(invalid()),
            }
        })
    }

    fn configure(&self, config: PluginConfiguration) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            if !config.enabled {
                self.cancel(None).await?;
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(self.cancel(None))
    }
}

#[cfg(test)]
mod tests {
    include!("tests.rs");
}
