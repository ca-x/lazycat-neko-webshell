//! A SockAPI connection carries exactly one request. Pin both the socket
//! generation and its peer across connections, including before every write.
use super::transport;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::LazyLock,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::timeout,
};

const TIMEOUT: Duration = Duration::from_secs(3);
const STATUS_LIMIT: usize = 32 * 1024;
pub(super) const REQUEST_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 512 * 1024;
const MIN_PROTOCOL: u64 = 14;

#[derive(Deserialize)]
struct Contract {
    methods: Vec<String>,
    stream_methods: Vec<String>,
}

static CONTRACT: LazyLock<Contract> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../../../../src/herdr_socket_contract.json"
    ))
    .expect("bundled Herdr SockAPI contract")
});

// The contract is an allowlist, not an upper bound on the protocol. This
// backend needs only a subset; in particular never focus, resize or hand off.
fn allowed(method: &str) -> bool {
    matches!(
        method,
        "ping"
            | "session.snapshot"
            | "workspace.create"
            | "workspace.rename"
            | "workspace.close"
            | "tab.create"
            | "tab.rename"
            | "tab.close"
            | "pane.split"
            | "pane.rename"
            | "pane.close"
            | "pane.list"
            | "pane.get"
            | "pane.layout"
            | "pane.read"
            | "pane.send_text"
            | "pane.send_input"
    ) && CONTRACT.methods.iter().any(|m| m == method)
        && !CONTRACT.stream_methods.iter().any(|m| m == method)
}

#[cfg(unix)]
type Stream = tokio::net::UnixStream;
#[cfg(windows)]
type Stream = tokio::net::windows::named_pipe::NamedPipeClient;

#[cfg(unix)]
fn peer(stream: &Stream) -> Result<u32> {
    let pid = stream
        .peer_cred()?
        .pid()
        .context("Herdr peer PID unavailable")?;
    Ok(u32::try_from(pid)?)
}

#[cfg(windows)]
fn peer(stream: &Stream) -> Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
    let mut pid = 0;
    // SAFETY: the current-user pipe verified by transport owns this handle.
    let ok = unsafe { GetNamedPipeServerProcessId(stream.as_raw_handle(), &mut pid) };
    ensure!(ok != 0, "Herdr pipe server PID unavailable");
    Ok(pid)
}

fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(), Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
    }
    path.is_absolute()
}

fn binary() -> Result<PathBuf> {
    let path = env::var_os("PATH").context("Herdr requires an absolute installation on PATH")?;
    let name = if cfg!(windows) { "herdr.exe" } else { "herdr" };
    let binary = env::split_paths(&path)
        .take(64)
        .filter(|p| local(p))
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
        .context("Herdr is not installed on PATH")?
        .canonicalize()?;
    ensure!(local(&binary), "Herdr executable is not local");
    transport::validate_binary(&binary)?;
    #[cfg(unix)]
    {
        use rustix::process::{getegid, geteuid, getgid, getuid};
        use std::os::unix::fs::MetadataExt;
        ensure!(
            getuid() == geteuid()
                && getgid() == getegid()
                && binary.metadata()?.mode() & 0o6000 == 0,
            "Herdr must run as the current login user"
        );
    }
    Ok(binary)
}

#[derive(Deserialize)]
struct Status {
    running: bool,
    socket: PathBuf,
}

// Only the installed CLI selects the current user's local endpoint. In
// particular don't inherit HERDR_* redirects, shell hooks, loader flags or
// credentials. NSH's data directory isn't a replacement HOME/session store.
async fn status(binary: &Path) -> Result<Status> {
    #[cfg(unix)]
    const DIRS: &[&str] = &[
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_RUNTIME_DIR",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "TMPDIR",
    ];
    #[cfg(windows)]
    const DIRS: &[&str] = &[
        "USERPROFILE",
        "SystemRoot",
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
    ];
    let mut command = Command::new(binary);
    command.env_clear();
    for &key in DIRS {
        if let Some(dir) = env::var_os(key) {
            ensure!(
                local(Path::new(&dir)),
                "Herdr requires local absolute {key}"
            );
            command.env(key, dir);
        }
    }
    #[cfg(unix)]
    command.env("PATH", "/usr/bin:/bin");
    #[cfg(windows)]
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    let mut child = command
        .current_dir(env::var_os(DIRS[0]).context("Herdr requires a user home directory")?)
        .args(["status", "server", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("Could not run Herdr status")?;
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .context("Herdr status stdout unavailable")?
        .take((STATUS_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .await?;
    ensure!(bytes.len() <= STATUS_LIMIT, "Herdr status exceeds limit");
    ensure!(
        child.wait().await?.success(),
        "Herdr status server --json failed or is unsupported"
    );
    serde_json::from_slice(&bytes).context("Herdr did not return a local server status")
}

async fn connect(socket: &Path, signature: &str) -> Result<(Stream, u32)> {
    ensure!(
        transport::identity(socket)? == signature,
        "Herdr endpoint changed; refresh the pane list"
    );
    let stream = transport::connect(socket)
        .await
        .context("Cannot open a current-user Herdr SockAPI endpoint")?;
    let pid = peer(&stream)?;
    ensure!(
        pid != 0 && transport::identity(socket)? == signature,
        "Herdr endpoint changed during connect"
    );
    Ok((stream, pid))
}

pub(super) struct Server {
    socket: PathBuf,
    signature: String,
    pid: u32,
    pub(super) protocol: u64,
}

impl Server {
    pub(super) async fn discover() -> Result<Self> {
        let binary = binary()?;
        let status = timeout(TIMEOUT, status(&binary))
            .await
            .context("Herdr status timed out")??;
        ensure!(
            status.running,
            "Herdr is not running; start Herdr locally and try again"
        );
        Self::open(status.socket).await
    }

    pub(super) async fn open(socket: PathBuf) -> Result<Self> {
        ensure!(local(&socket), "Herdr status did not return a local socket");
        #[cfg(windows)]
        ensure!(
            socket.symlink_metadata()?.is_file(),
            "Herdr pipe marker is not a local file"
        );
        let signature = transport::identity(&socket).context("Herdr endpoint unavailable")?;
        let (protocol, pid) = timeout(TIMEOUT, async {
            let (stream, pid) = connect(&socket, &signature).await?;
            let pong = exchange(stream, "ping", json!({})).await?;
            let protocol = pong["protocol"]
                .as_u64()
                .context("Missing Herdr protocol")?;
            ensure!(
                protocol >= MIN_PROTOCOL,
                "Herdr requires protocol {MIN_PROTOCOL} or newer"
            );
            Ok::<_, anyhow::Error>((protocol, pid))
        })
        .await
        .context("Herdr handshake timed out")??;
        Ok(Self {
            socket,
            signature,
            pid,
            protocol,
        })
    }

    // Opaque, stable only for this app directory, live endpoint and exact
    // pane identity. Never parse a caller-provided socket, path or pane name.
    pub(super) fn session_id(&self, root: &Path, key: &impl serde::Serialize) -> Result<String> {
        let bytes = serde_json::to_vec(&(&self.socket, &self.signature, self.pid, key))?;
        let id = Sha256::new()
            .chain_update(root.as_os_str().as_encoded_bytes())
            .chain_update([0])
            .chain_update(bytes)
            .finalize();
        Ok(format!("{id:x}"))
    }

    pub(super) async fn call(&self, method: &'static str, params: Value) -> Result<Value> {
        timeout(TIMEOUT, async {
            let (stream, pid) = connect(&self.socket, &self.signature).await?;
            ensure!(
                pid == self.pid,
                "Herdr server changed; refresh the pane list"
            );
            exchange(stream, method, params).await
        })
        .await
        .with_context(|| format!("Herdr {method} timed out"))?
    }
}

#[test]
fn only_the_desktop_subset_of_the_contract_is_callable() {
    assert!(allowed("pane.read") && allowed("pane.send_input"));
    for name in [
        "server.live_handoff",
        "server.stop",
        "events.subscribe",
        "pane.resize",
        "pane.focus",
        "pane.current",
        "pane.unknown",
        "workspace.move",
        "pane.swap",
    ] {
        assert!(!allowed(name), "{name}");
    }
}

async fn exchange(mut stream: Stream, method: &str, params: Value) -> Result<Value> {
    ensure!(allowed(method), "Herdr method not allowed");
    let id = uuid::Uuid::new_v4().to_string();
    let mut request = serde_json::to_vec(&json!({"id":id,"method":method,"params":params}))?;
    ensure!(
        request.len() <= REQUEST_LIMIT,
        "Herdr request exceeds limit"
    );
    request.push(b'\n');
    stream.write_all(&request).await?;
    let mut bytes = Vec::new();
    BufReader::new(stream)
        .take((RESPONSE_LIMIT + 1) as u64)
        .read_until(b'\n', &mut bytes)
        .await?;
    ensure!(
        bytes.len() <= RESPONSE_LIMIT && bytes.ends_with(b"\n"),
        "Incomplete or oversized Herdr {method} response"
    );
    let mut response: Value = serde_json::from_slice(&bytes)?;
    ensure!(response["id"] == id, "Herdr response ID mismatch");
    if let Some(err) = response.get("error") {
        let code = err["code"]
            .as_str()
            .filter(|c| c.len() <= 64 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or("unknown_error");
        bail!("Herdr {method} failed: {code}");
    }
    ensure!(
        response["result"].is_object(),
        "Missing Herdr {method} result"
    );
    Ok(response["result"].take())
}
