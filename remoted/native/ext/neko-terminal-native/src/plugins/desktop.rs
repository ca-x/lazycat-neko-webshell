//! One queue per NSH surface, using NSH's Tokio runtime. It orders the
//! configuration gates with calls even when JS does not await its promises.
use crate::files::Gate;
use std::{cell::RefCell, sync::Arc};

use neko_plugin::{InvokeRequest, PluginError, Runtime, TargetRequest};
use nsh_core::prelude::global;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

mod builtins;
mod storage;
#[cfg(test)]
mod tests;

const MAX_PAYLOAD: usize = 1024;
const MAX_CHAT_PAYLOAD: usize = 96 * 1024;
type Reply<T> = oneshot::Sender<Result<T, PluginError>>;

enum Call {
    Configure(Vec<String>, Reply<()>),
    Invoke(String, InvokeRequest, Reply<String>),
}

struct Worker {
    files: Gate,
    zellij: Arc<watch::Sender<bool>>,
    calls: mpsc::Sender<Call>,
    done: JoinHandle<Result<(), PluginError>>,
}

impl Worker {
    fn start() -> Self {
        let (calls, mut queue) = mpsc::channel(16);
        let dir = nsh_core::data_dir();
        let files = Gate::new();
        let gate = files.clone();
        let zellij = Arc::new(watch::Sender::default());
        let access = Arc::downgrade(&zellij);
        let done = tokio::spawn(async move {
            let runtime = Runtime::start(builtins::registrations(dir.as_deref(), &gate)?).await?;
            while let Some(call) = queue.recv().await {
                match call {
                    Call::Configure(enabled, reply) => {
                        let mut result = Ok(());
                        for id in builtins::ids() {
                            // Still close the other gates if a plugin rejects configuration.
                            let active = enabled.iter().any(|name| name == id);
                            result = result.and(runtime.configure(id, active).await);
                        }
                        if let Some(gate) = access.upgrade() {
                            let enabled = result.is_ok() && enabled.iter().any(|id| id == "zellij");
                            gate.send_if_modified(|old| std::mem::replace(old, enabled) != enabled);
                        }
                        let _ = reply.send(result);
                    }
                    Call::Invoke(plugin, request, reply) => {
                        let result = runtime.invoke(&plugin, request).await.and_then(|state| {
                            String::from_utf8(state.payload).map_err(|_| {
                                PluginError::internal("plugin returned non-UTF-8 data")
                            })
                        });
                        let _ = reply.send(result);
                    }
                }
            }
            // Dropping the surface releases its sender, not this task. Always
            // finish accepted work and run the Rutis disposers, even on reload.
            runtime.shutdown().await
        });
        Self {
            files,
            calls,
            done,
            zellij,
        }
    }
}

fn unavailable() -> PluginError {
    PluginError::unavailable("desktop plugin runtime unavailable")
}

pub(super) async fn configure(enabled: Vec<String>) -> Result<(), PluginError> {
    if enabled.len() > builtins::ids().len()
        || enabled.iter().enumerate().any(|(index, id)| {
            !builtins::ids().any(|known| known == id) || enabled[..index].contains(id)
        })
    {
        return Err(PluginError::invalid_argument(
            "unknown or duplicate desktop plugin",
        ));
    }
    let surface = global::<RefCell<Option<Worker>>>();
    if enabled.is_empty() {
        let Some(Worker {
            calls,
            done,
            zellij,
            ..
        }) = surface.with_untracked(RefCell::take)
        else {
            return Ok(());
        };
        drop(zellij);
        drop(calls);
        return done.await.map_err(|_| unavailable())?;
    }

    let calls = surface.with_untracked(|slot| {
        let mut worker = slot.borrow_mut();
        worker.take_if(|w| w.calls.is_closed());
        worker.get_or_insert_with(Worker::start).calls.clone()
    });
    let (reply, result) = oneshot::channel();
    calls
        .send(Call::Configure(enabled, reply))
        .await
        .map_err(|_| unavailable())?;
    drop(calls);
    result.await.map_err(|_| unavailable())?
}

pub(super) async fn invoke(
    plugin: String,
    action: String,
    payload: String,
) -> Result<String, PluginError> {
    let limit = if plugin == "ai-chat" {
        MAX_CHAT_PAYLOAD
    } else {
        MAX_PAYLOAD
    };
    if plugin.len() > 64 || action.len() > 32 || payload.len() > limit {
        return Err(PluginError::resource_exhausted("plugin request too large"));
    }
    let request = InvokeRequest {
        target: TargetRequest::default(),
        operation: action,
        content_type: "application/json".into(),
        payload: payload.into_bytes(),
    };
    if plugin == "tinyasr" && request.operation == "import" {
        let ticket = dispatch(plugin.clone(), request).await?;
        let file = builtins::pick_model(ticket).await;
        return dispatch(plugin, file).await;
    }
    dispatch(plugin, request).await
}

async fn dispatch(plugin: String, request: InvokeRequest) -> Result<String, PluginError> {
    let (reply, result) = oneshot::channel();
    global::<RefCell<Option<Worker>>>().with_untracked(|slot| {
        let worker = slot.borrow();
        let worker = worker
            .as_ref()
            .ok_or_else(|| PluginError::failed_precondition("desktop plugins are disabled"))?;
        worker
            .calls
            .try_send(Call::Invoke(plugin, request, reply))
            .map_err(|err| match err {
                mpsc::error::TrySendError::Closed(_) => unavailable(),
                mpsc::error::TrySendError::Full(_) => {
                    PluginError::resource_exhausted("plugin queue full")
                }
            })
    })?;
    result.await.map_err(|_| unavailable())?
}

pub(crate) fn file_gate() -> Option<Gate> {
    global::<RefCell<Option<Worker>>>().with_untracked(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|w| !w.calls.is_closed())
            .map(|w| w.files.clone())
    })
}

/// Validate the local session off the UI thread. Disable/unmount must not
/// turn a pending lookup into a late launch or a plain system shell.
pub(crate) async fn zellij_command(
    name: String,
    create: bool,
) -> std::io::Result<portable_pty::CommandBuilder> {
    use std::io::{Error, ErrorKind};
    let gate = global::<RefCell<Option<Worker>>>()
        .with_untracked(|slot| {
            slot.borrow()
                .as_ref()
                .filter(|w| !w.calls.is_closed())
                .map(|w| w.zellij.subscribe())
                .filter(|permit| *permit.borrow())
        })
        .ok_or(ErrorKind::PermissionDenied)?;
    let command = tokio::task::spawn_blocking(move || builtins::zellij_command(&name, create))
        .await
        .map_err(Error::other)??;
    // A disable followed by a re-enable is a new authorization, not this one.
    if gate.has_changed().unwrap_or(true) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(command)
}
