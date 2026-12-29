//! Owner-only control plane. The slot serializes start/stop/forget, not enrollment,
//! platform lookups, or lease renewal. Those belong to a cancellable worker.
use super::{
    ID, device,
    peer::{Access, Permission},
    sharing,
};
use crate::state::AppState;
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header::CACHE_CONTROL},
    response::{IntoResponse, Response},
};
use neko_plugin::{BoxFuture, PluginConfiguration, PluginError, RuntimePlugin};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::{
    sync::Mutex,
    task::{JoinHandle, JoinSet},
    time::{Instant, timeout},
};
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Action {
    Status {},
    Start {
        hub: Option<String>,
        selector: String,
        pane: String,
    },
    Stop {},
    Invite {},
    Approve {
        request: String,
        #[serde(default)]
        operate: bool,
        #[serde(default)]
        files: bool,
    },
    Reject {
        request: String,
    },
    Revoke {},
    Forget {},
}

#[derive(Default)]
pub(crate) struct Manager(Mutex<Slot>);

#[derive(Default)]
struct Slot {
    enabled: bool,
    share: Option<Share>,
}

struct Share {
    job: Arc<Job>,
    task: JoinHandle<()>,
}

pub(super) struct Job {
    pub owner: String,
    pub selector: String,
    pub pane: String,
    pub cancel: CancellationToken,
    live: std::sync::Mutex<Live>,
}

pub(super) struct Live {
    pub phase: Phase,
    access: Access,
    peers: JoinSet<()>,
}

pub(super) enum Phase {
    Starting,
    Enrolling { uri: String, code: String },
    Ready(Instant),
    Error(&'static str),
}

impl Live {
    pub fn admit<F>(&mut self, peer: impl FnOnce(Access) -> F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        while self.peers.try_join_next().is_some() {}
        // The handshake limit is distinct from Access's one approved viewer.
        if self.ready() && self.peers.len() < 4 {
            self.peers.spawn(peer(self.access.clone()));
        }
    }

    pub fn revoke(&mut self) {
        self.access.revoke();
        self.peers.abort_all();
    }

    fn ready(&self) -> bool {
        matches!(self.phase, Phase::Ready(deadline) if deadline > Instant::now())
    }
}

impl Job {
    fn new(owner: String, selector: String, pane: String) -> Result<Self, &'static str> {
        Ok(Self {
            owner,
            selector,
            pane,
            cancel: CancellationToken::new(),
            live: std::sync::Mutex::new(Live {
                phase: Phase::Starting,
                access: Access::new().map_err(|_| "无法创建本次共享身份")?,
                peers: JoinSet::new(),
            }),
        })
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn view(&self, action: Action) -> Result<Value, &'static str> {
        let mut live = self.lock();
        if matches!(live.phase, Phase::Ready(_)) && !live.ready() {
            live.revoke();
            live.phase = Phase::Error("终端发布租约已过期");
        }
        if matches!(action, Action::Revoke {}) {
            live.revoke();
        } else if !matches!(action, Action::Status {}) && !live.ready() {
            return Err("共享尚未就绪");
        }
        let mut status = match &live.phase {
            Phase::Starting => json!({"state":"starting"}),
            Phase::Enrolling { uri, code } => {
                json!({"state":"enrolling", "verificationUri":uri, "code":code})
            }
            Phase::Error(message) => json!({"state":"error", "message":message}),
            Phase::Ready(_) => {
                let invitation = match action {
                    Action::Invite {} => Some(
                        live.access
                            .invite()
                            .map_err(|_| "请先处理请求或撤销当前配对")?,
                    ),
                    Action::Approve {
                        request,
                        operate,
                        files,
                    } => {
                        let permission = match (operate, files) {
                            (false, false) => Permission::View,
                            (true, false) => Permission::Operate,
                            (true, true) => Permission::Upload,
                            (false, true) => return Err("上传文件需要同时授权终端控制"),
                        };
                        live.access
                            .decide(&request, Some(permission))
                            .map_err(|_| "配对请求已变化或失效")?;
                        None
                    }
                    Action::Reject { request } => {
                        live.access
                            .decide(&request, None)
                            .map_err(|_| "配对请求已变化或失效")?;
                        None
                    }
                    _ => None,
                };
                let mut status = live.access.snapshot();
                status["state"] = json!("ready");
                if let Some(code) = invitation {
                    status["invitation"] = json!(code);
                }
                status
            }
        };
        status["selector"] = json!(self.selector);
        status["pane"] = json!(self.pane);
        Ok(status)
    }
}

impl Slot {
    async fn stop(&mut self) {
        if let Some(share) = &mut self.share {
            share.job.cancel.cancel();
            share.job.lock().revoke();
            // Keep the handle in the slot until the worker exits, even if the
            // HTTP request goes away while withdrawing discovery.
            if timeout(Duration::from_secs(5), &mut share.task)
                .await
                .is_err()
            {
                share.task.abort();
                let _ = (&mut share.task).await;
            }
            self.share = None;
        }
    }

    async fn apply(
        &mut self,
        state: &Arc<AppState>,
        owner: String,
        action: Action,
    ) -> Result<Value, &'static str> {
        if self
            .share
            .as_ref()
            .is_some_and(|s| s.job.owner != owner || s.job.cancel.is_cancelled())
        {
            self.stop().await;
        }
        match action {
            Action::Stop {} | Action::Forget {} => {
                self.stop().await;
                if matches!(action, Action::Forget {}) {
                    device::forget(&state.database())?;
                }
                Ok(json!({"state":"off"}))
            }
            Action::Start {
                hub,
                selector,
                pane,
            } => {
                if self.share.as_ref().is_some_and(|s| !s.task.is_finished()) {
                    return Err("请先停止当前共享");
                }
                let hub = hub
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(device::https)
                    .transpose()?;
                if [&selector, &pane].iter().any(|s| {
                    s.is_empty()
                        || s.len() > 512
                        || s.trim() != **s
                        || s.chars().any(char::is_control)
                }) {
                    return Err("请选择有效的 LightOS 实例和终端");
                }
                let job = Arc::new(Job::new(owner, selector, pane)?);
                let task = tokio::spawn(sharing::run(Arc::clone(state), Arc::clone(&job), hub));
                let status = job.view(Action::Status {});
                self.share = Some(Share { job, task });
                status
            }
            _ => match &self.share {
                Some(share) => share.job.view(action),
                None if matches!(action, Action::Status {} | Action::Revoke {}) => {
                    Ok(json!({"state":"off"}))
                }
                None => Err("请先开启共享"),
            },
        }
    }
}

impl RuntimePlugin for Manager {
    fn id(&self) -> &'static str {
        ID
    }

    // Neither an executable nor a secret can be supplied as plugin metadata.
    fn prepare_configuration(
        &self,
        _: HashMap<String, String>,
    ) -> Result<HashMap<String, String>, PluginError> {
        Ok(HashMap::new())
    }

    fn configure(
        &self,
        configuration: PluginConfiguration,
    ) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            let mut slot = self.0.lock().await;
            slot.enabled = configuration.enabled;
            if !slot.enabled {
                slot.stop().await;
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        self.configure(false.into())
    }
}

fn reply(status: StatusCode, data: Value) -> Response {
    (status, [(CACHE_CONTROL, "no-store")], Json(data)).into_response()
}

fn error(status: StatusCode, message: &'static str) -> Response {
    reply(status, json!({"state":"error","message":message}))
}

pub(crate) async fn post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<Action>, JsonRejection>,
) -> Response {
    if state.plugin.require_enabled(ID).is_err() {
        return error(StatusCode::FORBIDDEN, "请先启用鸣台会话共享插件");
    }
    let Ok(owner) = crate::remoted::authority::management(&headers).await else {
        return error(StatusCode::FORBIDDEN, "只有平台部署所有者可以管理共享");
    };
    let Ok(Json(action)) = body else {
        return error(StatusCode::BAD_REQUEST, "共享请求格式不正确");
    };
    let mut slot = state.ming_terminal.0.lock().await;
    if !slot.enabled || state.plugin.require_enabled(ID).is_err() {
        return error(StatusCode::FORBIDDEN, "共享插件已停用");
    }
    match slot.apply(&state, owner, action).await {
        Ok(status) => reply(StatusCode::OK, status),
        Err(message) => error(StatusCode::BAD_REQUEST, message),
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
