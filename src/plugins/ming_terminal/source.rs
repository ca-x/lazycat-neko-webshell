//! A share pins one running Agent PTY. Neither discovery nor revalidation may
//! install an Agent, recover a workspace, or fall back to the active pane.
use super::publication::Target;
use crate::{
    agent_client::existing_agent_snapshot,
    agent_protocol::{detach_frame, input_frame},
    config::{LIGHTOSCTL, MAX_OUTPUT_FRAME_LIMIT},
    proto::lazycat::webshell::v1::AgentWorkspaceState,
    remoted::authority,
    state::AppState,
    terminal_agent_stream::{
        AGENT_ATTACH_CLEANUP_TIMEOUT, AgentFrameReader, write_agent_frame_bounded,
    },
    terminal_control::TerminalControlHub,
    terminal_viewport::{Layout, TerminalKey, Viewport, ViewportHub},
    validation::{validate_selector, validate_size},
};
use anyhow::{Context, Result, ensure};
use futures::future::BoxFuture;
use neko_remoted_protocol::screen::Event;
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, process::Stdio, sync::Arc, time::Duration};
use tokio::{
    process::{Child, Command},
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

mod inbox;
pub(super) use inbox::{Inbox, Root};
#[cfg(test)]
mod isolated;
mod screen;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use isolated::Fixture;
#[cfg(test)]
pub(in crate::plugins::ming_terminal) async fn fixture() -> Result<(Source, Fixture)> {
    isolated::start().await
}

const RECHECK: Duration = Duration::from_secs(5);
type Grid = (u16, u16);

#[derive(Clone)]
pub(super) struct Source {
    control: Arc<TerminalControlHub>,
    viewports: Arc<ViewportHub>,
    target: Target,
    pane: String,
    session: String,
    #[cfg(test)]
    local: Option<isolated::Agent>,
}

fn check_request(selector: &str, pane: &str) -> Result<()> {
    validate_selector(selector).map_err(|_| anyhow::anyhow!("需要完整的 LightOS 目标标识"))?;
    let (name, deploy) = selector.split_once('@').context("缺少目标部署")?;
    ensure!(
        name == name.trim()
            && deploy == deploy.trim()
            && !name.starts_with('-')
            && !selector.contains(':')
            && deploy != "ssh",
        "只能共享 LightOS 实例"
    );
    // This is workspacePaneId, not the scoped UI id or the PTY session UUID.
    ensure!(
        pane.strip_prefix("pane-")
            .is_some_and(|id| !id.starts_with('0')
                && id.bytes().all(|b| b.is_ascii_digit())
                && id.parse::<u64>().is_ok()),
        "请选择明确的 WebShell 窗格"
    );
    Ok(())
}

fn select(workspace: &AgentWorkspaceState, selector: &str, pane: &str) -> Result<(String, Grid)> {
    ensure!(
        workspace.selector.as_deref() == Some(selector),
        "Agent 目标已变化"
    );
    let panes = workspace.tabs.iter().flat_map(|tab| &tab.panes);
    let mut matches = panes.clone().filter(|p| p.id.as_deref() == Some(pane));
    let selected = matches.next().context("共享窗格不存在")?;
    let session = selected.session_id.as_deref().context("缺少终端会话标识")?;
    ensure!(
        matches.next().is_none()
            && uuid::Uuid::try_parse(session)
                .is_ok_and(|uuid| !uuid.is_nil() && uuid.to_string() == session)
            && panes
                .filter(|p| p.session_id.as_deref() == Some(session))
                .count()
                == 1,
        "无法唯一确认终端会话"
    );
    ensure!(
        selected.session_backend.as_deref() == Some("webshell")
            && selected.status.as_deref() == Some("running")
            && selected.terminal_reply_authority.as_deref() == Some("server"),
        "只能共享运行中的服务端应答 WebShell 窗格"
    );
    let cols = u16::try_from(selected.cols.context("缺少终端列数")?)?;
    let rows = u16::try_from(selected.rows.context("缺少终端行数")?)?;
    validate_size(cols, rows)?;
    Ok((session.to_owned(), (cols, rows)))
}

// The public AgentClient constructor is ensure_agent, which may replace or
// restart a target. Address the existing socket only, using its scope contract.
fn socket_path(selector: &str) -> String {
    let mut path = String::from("/tmp/lazycat-neko-webshell-agent-");
    for byte in &Sha256::digest(selector.as_bytes())[..12] {
        write!(&mut path, "{byte:02x}").expect("writing to String");
    }
    path.push_str(".sock");
    path
}

async fn snapshot(selector: &str, login: &str) -> Result<AgentWorkspaceState> {
    existing_agent_snapshot(selector, login)
        .await?
        .context("Agent 不支持只读快照")
}

impl Source {
    pub(super) async fn resolve(
        state: Arc<AppState>,
        owner: &str,
        selector: &str,
        pane: &str,
    ) -> Result<Self> {
        check_request(selector, pane)?;
        let (provider, login) = authority::lightos_target(owner, selector).await?;
        let target =
            Target::lightos(owner, &provider, selector, &login).context("无法确认共享目标")?;
        let (session, _) = select(&snapshot(selector, &login).await?, selector, pane)?;
        Ok(Self {
            control: state.terminal_control.clone(),
            viewports: state.viewports.clone(),
            target,
            pane: pane.into(),
            session,
            #[cfg(test)]
            local: None,
        })
    }

    pub(super) fn target(&self) -> Target {
        self.target.clone()
    }

    pub(super) async fn validate(&self) -> Result<()> {
        self.current().await.map(|_| ())
    }

    pub(super) fn controlled_by(&self, controller: &str) -> bool {
        self.control.is_controller(&self.session, controller)
    }

    async fn current(&self) -> Result<Grid> {
        #[cfg(test)]
        if self.local.is_some() {
            return self.grid().await;
        }
        let target = &self.target;
        let (provider, login) = authority::lightos_target(&target.owner, &target.selector).await?;
        ensure!(
            provider == target.provider && login == target.login,
            "共享部署或登录用户已变化"
        );
        self.grid().await
    }

    async fn workspace(&self) -> Result<AgentWorkspaceState> {
        #[cfg(test)]
        if let Some(agent) = &self.local {
            return agent.snapshot(&self.target.selector).await;
        }
        snapshot(&self.target.selector, &self.target.login).await
    }

    async fn grid(&self) -> Result<Grid> {
        let (session, grid) = select(&self.workspace().await?, &self.target.selector, &self.pane)?;
        ensure!(self.session == session, "共享终端已经被替换");
        Ok(grid)
    }

    fn viewport(&self, (cols, rows): Grid) -> Result<Viewport> {
        self.viewports.join(
            TerminalKey::Agent {
                selector: self.target.selector.clone(),
                session: self.session.clone(),
            },
            cols,
            rows,
        )
    }

    fn bridge_command(&self) -> (Command, String) {
        #[cfg(test)]
        if let Some(agent) = &self.local {
            return (agent.command(), agent.socket.clone());
        }
        let mut command = Command::new(LIGHTOSCTL);
        command.args([
            "exec",
            "-i",
            &self.target.selector,
            "/usr/local/bin/lazycat-neko-webshell-agent",
        ]);
        (command, socket_path(&self.target.selector))
    }

    fn command(&self, (cols, rows): Grid) -> Command {
        let (mut command, socket) = self.bridge_command();
        command
            .args([
                "agent",
                "attach",
                "--socket",
                &socket,
                "--selector",
                &self.target.selector,
                "--username",
                &self.target.login,
                "--pane",
                &self.pane,
            ])
            .arg("--cols")
            .arg(cols.to_string())
            .arg("--rows")
            .arg(rows.to_string())
            // ATTACH unconditionally sets this for all panes. A smaller limit
            // can irreversibly prune an owner's existing scrollback.
            .arg("--output-limit")
            .arg(MAX_OUTPUT_FRAME_LIMIT.to_string())
            .args(["--replay-after", "0"]);
        command
    }

    pub(super) async fn attach(&self) -> Result<Attached> {
        let viewport = self.viewport(self.current().await?)?;
        // ATTACH always applies its dimensions. Serialize with browser resizes
        // through REPLAY_START and refuse stale dimensions, never resize later.
        let (_guard, layout) = viewport.attach().await;
        let grid = self.grid().await?;
        ensure!((layout.cols, layout.rows) == grid, "终端尺寸已变化，请重试");
        let mut child = self
            .command(grid)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let frames = AgentFrameReader::spawn(child.stdout.take().context("Agent 输出不可用")?);
        let mut attached = Attached {
            source: self.clone(),
            bridge: Some(Bridge { child, frames }),
            controller: None,
            screen: screen::Screen::new(grid),
            layout: viewport.subscribe(),
            recheck_at: Instant::now() + RECHECK,
            checking: None,
        };
        let first = timeout(Duration::from_secs(10), attached.frame()).await??;
        self.verify_replay(&first, false)?;
        // Do not keep a Viewport alive: the next local browser must still be
        // able to own the grid when it is the first/only local attachment.
        Ok(attached)
    }
}

struct Bridge {
    child: Child,
    frames: AgentFrameReader,
}

pub(super) struct Attached {
    source: Source,
    bridge: Option<Bridge>,
    controller: Option<String>,
    screen: screen::Screen,
    layout: watch::Receiver<Layout>,
    recheck_at: Instant,
    checking: Option<BoxFuture<'static, Result<Grid>>>,
}

impl Attached {
    async fn frame(&mut self) -> Result<crate::proto::lazycat::webshell::v1::AgentFrame> {
        Ok(self
            .bridge
            .as_mut()
            .context("共享已断开")?
            .frames
            .recv()
            .await
            .context("Agent 已断开")??)
    }

    pub(super) async fn next(&mut self) -> Result<Event> {
        let result = self.read_event().await;
        if matches!(result, Err(_) | Ok(Event::Exit { .. })) {
            self.disconnect();
        }
        result
    }

    async fn read_event(&mut self) -> Result<Event> {
        loop {
            let bridge = self.bridge.as_mut().context("共享已断开")?;
            // The peer's tick and incoming requests frequently cancel next().
            // Keep even the in-flight authorization check across those calls.
            if Instant::now() >= self.recheck_at {
                let check = self.checking.get_or_insert_with(|| {
                    let source = self.source.clone();
                    Box::pin(async move { source.current().await })
                });
                let grid = check.await?;
                self.checking = None;
                self.recheck_at = Instant::now() + RECHECK;
                if self.layout.has_changed().is_err() {
                    self.layout = self.source.viewport(grid)?.subscribe();
                }
                let layout = *self.layout.borrow_and_update();
                self.screen.layout((layout.cols, layout.rows));
            }
            if let Some(event) = self.screen.pending() {
                return Ok(event);
            }
            tokio::select! {
                biased;
                () = sleep_until(self.recheck_at) => (),
                changed = self.layout.changed(), if self.layout.has_changed().is_ok() => {
                    if changed.is_ok() {
                        let layout = *self.layout.borrow_and_update();
                        self.screen.layout((layout.cols, layout.rows));
                    }
                }
                frame = bridge.frames.recv() => {
                    let frame = frame.context("Agent 已断开")??;
                    if let Some(event) = self.screen.consume(&self.source, frame)? {
                        return Ok(event);
                    }
                }
            }
        }
    }

    pub(super) fn control(&mut self, take: bool) -> Result<bool> {
        let hub = &self.source.control;
        let session = &self.source.session;
        if take {
            ensure!(
                self.bridge.is_some() && self.screen.live(),
                "尚未进入实时终端"
            );
            if self.controller.is_none() {
                self.controller = Some(hub.connect_manual(session)?.connection_id);
            }
            hub.take_control(session, self.controller.as_deref().context("缺少控制连接")?)?;
        } else if let Some(id) = self.controller.take() {
            // Do not keep an idle peer registered as a browser observer.
            hub.disconnect(session, &id)?;
        }
        Ok(self.controls())
    }

    pub(super) fn controls(&self) -> bool {
        self.controller
            .as_ref()
            .is_some_and(|id| self.source.controlled_by(id))
    }

    pub(super) fn controller(&self) -> Option<(Source, String)> {
        Some((self.source.clone(), self.controller.clone()?))
    }

    pub(super) async fn input(&mut self, data: Vec<u8>) -> Result<()> {
        // The peer checks the grant and awaits source.validate() for every
        // request. Do the final lease check here with no queued writer.
        ensure!(self.controls(), "终端控制权已变化");
        let bridge = self.bridge.as_mut().context("共享已断开")?;
        // Never append to a partial protobuf frame after cancellation.
        let mut stdin = bridge.child.stdin.take().context("Agent 输入不可用")?;
        write_agent_frame_bounded(&mut stdin, &input_frame(data)).await?;
        bridge.child.stdin = Some(stdin);
        Ok(())
    }

    fn disconnect(&mut self) {
        let _ = self.control(false);
        if let Some(Bridge { mut child, frames }) = self.bridge.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            // Only this attach bridge is ours. Never issue CLOSE_SESSION or
            // signal the Agent daemon or its shell, even on cancellation.
            runtime.spawn(async move {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = write_agent_frame_bounded(&mut stdin, &detach_frame()).await;
                }
                frames.shutdown().await;
                let _ = timeout(AGENT_ATTACH_CLEANUP_TIMEOUT, child.wait()).await;
            });
        }
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.disconnect();
    }
}
