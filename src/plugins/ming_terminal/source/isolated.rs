//! Private test-only Agent. No `LightOS` CLI, platform identity or service socket.
use super::{Source, Target, select, socket_path};
use crate::{
    agent_protocol::{
        AGENT_PROTOCOL_VERSION, read_agent_message_async, snapshot_request, state_request,
        write_agent_message_async,
    },
    config::{DEFAULT_OUTPUT_FRAME_LIMIT, ENV_TTY_INIT_MODE},
    proto::lazycat::webshell::v1::{AgentRequest, AgentResponse, AgentWorkspaceState},
    terminal_control::TerminalControlHub,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Child, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::{
    net::UnixStream,
    process::Command,
    time::{sleep, timeout},
};

// The Agent's "root" bootstrap uses the caller's current UID without trying
// to switch users. This also works inside an unprivileged user namespace.
const LOGIN: &str = "root";
const OWNER: &str = "fixture-owner";
const PANE: &str = "pane-1";

#[derive(Clone)]
pub(super) struct Agent {
    binary: PathBuf,
    home: PathBuf,
    pub(super) socket: String,
}

impl Agent {
    pub(super) fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env(ENV_TTY_INIT_MODE, "generic")
            .env("SHELL", "/bin/sh")
            .env("HISTFILE", "/dev/null")
            .env("HOME", &self.home)
            .env("ZDOTDIR", &self.home)
            .env("XDG_CONFIG_HOME", &self.home)
            .env("XDG_CACHE_HOME", &self.home)
            .env("XDG_RUNTIME_DIR", &self.home)
            .current_dir(&self.home);
        cmd
    }

    async fn request(&self, request: AgentRequest) -> Result<AgentWorkspaceState> {
        timeout(Duration::from_secs(10), async {
            let mut stream = UnixStream::connect(&self.socket).await?;
            write_agent_message_async(&mut stream, &request).await?;
            let response: AgentResponse = read_agent_message_async(&mut stream).await?;
            ensure!(
                response.version.as_deref() == Some(AGENT_PROTOCOL_VERSION)
                    && response.ok == Some(true),
                "isolated Agent rejected request: {:?}",
                response.error
            );
            response
                .state
                .into_option()
                .context("missing isolated Agent workspace")
        })
        .await?
    }

    pub(super) async fn snapshot(&self, selector: &str) -> Result<AgentWorkspaceState> {
        self.request(snapshot_request(selector, LOGIN)).await
    }
}

pub(in crate::plugins::ming_terminal) struct Fixture {
    daemon: Option<Child>,
    home: PathBuf,
    recovery: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(daemon) = &mut self.daemon {
            let _ = daemon.kill();
            let _ = daemon.wait();
            let _ = fs::remove_file(
                self.recovery
                    .with_extension(format!("workspace.tmp-{}", daemon.id())),
            );
        }
        let _ = fs::remove_file(&self.recovery);
        let _ = fs::remove_dir_all(&self.home);
    }
}

pub(super) async fn start() -> Result<(Source, Fixture)> {
    let binary = fs::canonicalize(
        std::env::var_os("NEKO_TEST_AGENT")
            .context("set NEKO_TEST_AGENT to the test Agent binary")?,
    )?;
    let id = uuid::Uuid::new_v4();
    let selector = format!("fixture@{id}");
    let home = PathBuf::from(format!("/tmp/neko-share-{id}"));
    // The daemon keeps its tab count in /tmp independently of --socket.
    let recovery = PathBuf::from(socket_path(&selector)).with_extension("workspace");
    ensure!(
        fs::symlink_metadata(&recovery).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    );
    fs::DirBuilder::new().mode(0o700).create(&home)?;
    let mut fixture = Fixture {
        daemon: None,
        home: home.clone(),
        recovery,
    };
    let agent = Agent {
        binary,
        socket: format!("{}/agent.sock", home.display()),
        home,
    };
    let daemon = agent
        .command()
        .as_std_mut()
        .args([
            "agent",
            "daemon",
            "--socket",
            &agent.socket,
            "--selector",
            &selector,
            "--username",
            LOGIN,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    fixture.daemon = Some(daemon);
    timeout(Duration::from_secs(5), async {
        while !std::path::Path::new(&agent.socket).exists() {
            ensure!(
                fixture
                    .daemon
                    .as_mut()
                    .context("missing daemon")?
                    .try_wait()?
                    .is_none(),
                "isolated Agent exited early"
            );
            sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    // Only the test fixture creates a shell. All adapter operations use SNAPSHOT.
    let workspace = agent
        .request(state_request(
            &selector,
            LOGIN,
            96,
            30,
            DEFAULT_OUTPUT_FRAME_LIMIT,
        ))
        .await?;
    let (session, size) = select(&workspace, &selector, PANE)?;
    ensure!(size == (96, 30));
    let source = Source {
        control: Arc::new(TerminalControlHub::new()),
        viewports: Arc::default(),
        target: Target::lightos(OWNER, "fixture-provider", &selector, LOGIN)
            .context("invalid fixture identity")?,
        pane: PANE.into(),
        session,
        local: Some(agent),
    };
    Ok((source, fixture))
}
