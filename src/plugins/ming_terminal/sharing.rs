//! The worker owns the SDK child, listener and lease. No active share is ever
//! restored on app startup; only the approved network device can be reused.
use super::{
    ID, device, linux,
    publication::Publication,
    runtime::{Job, Phase},
    source::Source,
};
use crate::state::AppState;
use minghub_sdk::{Approval, Connection, Tunnel};
use neko_remoted_protocol::crypto::TerminalBinding;
use std::{io::ErrorKind, sync::Arc, time::Duration};
use tokio::time::{self, Instant, timeout, timeout_at};

const TARGET: &str = "无法确认共享目标，请检查当前所有者和运行中的 LightOS 终端";
const LEASE: &str = "终端发布租约已失效或无法续期";
const NETWORK: &str = "鸣枢设备或隧道不可用，请检查授权和网络状态";

type Result<T> = std::result::Result<T, &'static str>;

// The HTTP manager retains the job to serve status. Never let that reference
// keep peers alive on an early return, task abort, or panic in the worker.
struct Worker(Arc<Job>);

impl Drop for Worker {
    fn drop(&mut self) {
        let mut live = self.0.lock();
        live.revoke();
        if !matches!(live.phase, Phase::Error(_)) {
            live.phase = Phase::Error("终端共享已停止");
        }
    }
}

pub(super) async fn run(state: Arc<AppState>, job: Arc<Job>, hub: Option<String>) {
    let worker = Worker(job);
    let job = &worker.0;
    let result = tokio::select! {
        biased;
        () = job.cancel.cancelled() => return,
        prepared = prepare(&state, job, hub.as_deref()) => prepared,
    };
    let (source, device, mut connection) = match result {
        Ok(parts) => parts,
        Err(reason) => {
            job.lock().phase = Phase::Error(reason);
            return;
        }
    };
    let published = tokio::select! {
        biased;
        () = job.cancel.cancelled() => return,
        result = timeout(Duration::from_secs(60), publish(&state, &source, &device, &mut connection)) => result.unwrap_or(Err(NETWORK)),
    };
    let (mut publication, tun) = match published {
        Ok(parts) => parts,
        Err(reason) => {
            job.lock().phase = Phase::Error(reason);
            return;
        }
    };
    let reason = tokio::select! {
        biased;
        () = job.cancel.cancelled() => "终端共享已停止",
        () = invalidated(&state, &tun) => NETWORK,
        result = serve(&state, job, &source, &device, &mut connection, &mut publication) => result.err().unwrap_or(LEASE),
    };
    job.lock().phase = Phase::Error(reason);
    drop(worker);
    // Stop peers and close the listener locally before awaiting withdrawal.
    // A stale advertisement can only survive until the short Hub TTL.
    if !matches!(
        timeout(Duration::from_secs(2), publication.stop()).await,
        Ok(Ok(()))
    ) {
        tracing::warn!("Ming terminal lease withdrawal unconfirmed");
    }
    let _ = timeout(Duration::from_secs(2), connection.disconnect()).await;
}

async fn prepare(
    state: &Arc<AppState>,
    job: &Job,
    hub: Option<&str>,
) -> Result<(Source, Tunnel, Connection)> {
    let source = Source::resolve(Arc::clone(state), &job.owner, &job.selector, &job.pane)
        .await
        .map_err(|_| TARGET)?;
    let cli = linux::cli()?;
    let device = device::acquire(&state.database(), job, &source.target(), hub).await?;
    check(state, &source).await?;
    if device.status().await.map_err(|_| NETWORK)?.status != Approval::Approved {
        return Err(NETWORK);
    }
    if linux::cli()? != cli {
        return Err("服务端 ming-cli 已变化");
    }
    let connection = device
        .connect(cli)
        .await
        .map_err(|_| "无法启动鸣枢隧道，请检查 ming-cli 和 TUN 权限")?;
    Ok((source, device, connection))
}

async fn check(state: &AppState, source: &Source) -> Result<()> {
    state
        .plugin
        .require_enabled(ID)
        .map_err(|_| "共享插件已停用")?;
    source.validate().await.map_err(|_| TARGET)
}

// Independent of slow platform/Hub checks. Also reject a same-name replacement
// interface, not just a change to the address or netmask.
async fn invalidated(state: &AppState, tun: &linux::Tun) {
    while state.plugin.require_enabled(ID).is_ok() && tun.valid() {
        time::sleep(Duration::from_millis(250)).await;
    }
}

async fn publish<'a>(
    state: &AppState,
    source: &Source,
    device: &'a Tunnel,
    connection: &mut Connection,
) -> Result<(Publication<'a>, linux::Tun)> {
    let ip = connection
        .wait_for_ip(Duration::from_secs(30))
        .await
        .map_err(|_| NETWORK)?;
    let (listener, tun) = linux::listen(ip).await?;
    check(state, source).await?;
    let publication = Publication::start(
        device,
        connection,
        source.target(),
        listener,
        linux::unique_tun,
    )
    .await
    .map_err(|_| "无法发布终端，请检查专用授权和 TUN 绑定")?;
    Ok((publication, tun))
}

async fn serve(
    state: &AppState,
    job: &Job,
    source: &Source,
    device: &Tunnel,
    connection: &mut Connection,
    publication: &mut Publication<'_>,
) -> Result<()> {
    let binding = TerminalBinding {
        device: device.id().into_bytes(),
        lease: uuid::Uuid::parse_str(&publication.id())
            .map_err(|_| LEASE)?
            .into_bytes(),
    };
    let target = source.target();
    let mut tick = time::interval(Duration::from_millis(40));
    tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    loop {
        let now = Instant::now();
        let remaining = publication.expires_in();
        if remaining.is_zero() {
            return Err(LEASE);
        }
        let expiry = now + remaining;
        let renew = now + (remaining / 3).min(Duration::from_secs(6));
        job.lock().phase = Phase::Ready(expiry);
        // Include platform checks, CLI I/O and the Hub in the old lease's
        // deadline. A stalled or belated renewal cannot extend access.
        timeout_at(expiry, async {
            while Instant::now() < renew {
                tick.tick().await;
                match publication.try_accept(&target) {
                    Ok((socket, _)) => {
                        if job.cancel.is_cancelled() || state.plugin.require_enabled(ID).is_err() {
                            return Err(NETWORK);
                        }
                        job.lock().admit(|access| {
                            let source = source.clone();
                            async move {
                                let _ = access.serve(socket, binding, source).await;
                            }
                        });
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            ErrorKind::WouldBlock
                                | ErrorKind::PermissionDenied
                                | ErrorKind::Interrupted
                                | ErrorKind::ConnectionAborted
                        ) => {}
                    Err(_) => return Err(NETWORK),
                }
            }
            check(state, source).await?;
            publication
                .refresh(connection, &source.target(), linux::unique_tun)
                .await
                .map_err(|_| LEASE)
        })
        .await
        .map_err(|_| LEASE)??;
        if Instant::now() >= expiry {
            return Err(LEASE);
        }
    }
}
