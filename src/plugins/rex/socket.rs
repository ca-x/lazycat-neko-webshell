use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::{Context, Result};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::time::{Instant, timeout};

use super::control::{Client, Rejected};
use crate::hc::{Control, control_changed, target::target_command};
use crate::state::{AppState, METADATA_LOGIN_USER};
use crate::validation::validate_size;

const CHECK: &str = r#"set -eu
[ "$(id -u)" = "$1" ] && [ "$(id -g)" = "$2" ] || exit 126
cd "$HOME"
runtime="/tmp/neko-hc-$1-@scope@"
if [ -L "$runtime" ] || [ "$(stat -c '%u:%a' "$runtime" 2>/dev/null || :)" != "$1:700" ]; then
  runtime="/run/user/$1"
fi
for path in "/run/user/$1/rex/server.sock" "$runtime/rex/server.sock" /run/rex/server.sock /var/run/rex/server.sock; do
  if [ -S "$path" ] && [ -w "$path" ]; then break; fi
done
[ -S "$path" ] && [ -w "$path" ] || exit 1
"#;
const RELAY: &str = r#"if command -v socat >/dev/null; then exec socat STDIO "UNIX-CONNECT:$path"; fi
exec python3 -I -S -c '
import os, select, socket, sys
peer = socket.socket(socket.AF_UNIX)
peer.connect(sys.argv[1])
while True:
    for source in select.select([0, peer], [], [])[0]:
        data = os.read(0, 65536) if source == 0 else peer.recv(65536)
        if not data: sys.exit(0)
        if source == 0: peer.sendall(data)
        else:
            sys.stdout.buffer.write(data)
            sys.stdout.buffer.flush()
' "$path""#;
static CONNECTIONS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(32)));

fn relay_command(state: &AppState, selector: &str, login: &str) -> Result<tokio::process::Command> {
    let scope = crate::hc::runtime_scope(state, selector, login)?;
    target_command(
        selector,
        login,
        &format!("{CHECK}{RELAY}").replace("@scope@", &scope),
    )
}

pub async fn available(state: &AppState, selector: &str, login: &str) -> bool {
    let Ok(mut command) = relay_command(state, selector, login) else {
        return false;
    };
    matches!(
        timeout(Duration::from_secs(4), connect(&mut command)).await,
        Ok(Ok(_))
    )
}

struct Viewer {
    state: Arc<AppState>,
    id: String,
    pane: String,
    cols: u16,
    rows: u16,
    single: bool,
}

pub async fn upgrade(
    state: Arc<AppState>,
    ws: WebSocketUpgrade,
    id: String,
    pane: String,
    cols: u16,
    rows: u16,
    single: bool,
) -> Response {
    if let Err(error) = validate_size(cols, rows) {
        return (StatusCode::BAD_REQUEST, error.to_string()).into_response();
    }
    let record = state
        .sessions
        .read()
        .ok()
        .and_then(|records| records.get(&id).cloned());
    let Some(record) = record else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let selector = &record.selector;
    if !crate::tty_init::lightos_features_enabled()
        || crate::lightos_admin::is_client_selector(selector)
        || crate::ssh_backend::is_ssh_selector(selector)
        || record.status == "closed"
        || record
            .metadata
            .get("sessionBackend")
            .is_none_or(|backend| backend != "rex")
        || !state.workspaces.read().is_ok_and(|workspaces| {
            workspaces.get(selector).is_some_and(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .flat_map(|tab| &tab.panes)
                    .any(|item| item.id == pane && item.session_id == id)
            })
        })
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(login) = crate::lightos::login_user_for_selector(selector, true).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if record.metadata.get(METADATA_LOGIN_USER) != Some(&login) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(permit) = CONNECTIONS.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let viewer = Viewer {
        state,
        id,
        pane,
        cols,
        rows,
        single,
    };
    ws.on_upgrade(move |mut socket| async move {
        let _permit = permit;
        if let Err(error) = viewer.serve(&mut socket, &record.selector, &login).await {
            let _ = send(
                &mut socket,
                json!({"type":"error","message":format!("Rex: {error}"),"retryable":true}),
            )
            .await;
        }
    })
}

async fn send(socket: &mut WebSocket, value: Value) -> Result<()> {
    timeout(
        Duration::from_secs(8),
        socket.send(Message::Text(value.to_string().into())),
    )
    .await??;
    Ok(())
}

type Relay = tokio::io::Join<tokio::process::ChildStdout, tokio::process::ChildStdin>;

async fn connect(
    command: &mut tokio::process::Command,
) -> Result<(tokio::process::Child, Client<Relay>)> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start Rex relay")?;
    let stream = tokio::io::join(
        child.stdout.take().context("missing relay output")?,
        child.stdin.take().context("missing relay input")?,
    );
    let client = Client::connect(stream)
        .await
        .context("cannot connect to Rex (control API 31–37)")?;
    Ok((child, client))
}

#[derive(Default)]
struct Monitor {
    catalog: Value,
    records: Value,
    ticks: u8,
}

impl Monitor {
    async fn status(
        &mut self,
        socket: &mut WebSocket,
        client: &mut Client<Relay>,
        replace: bool,
    ) -> Result<()> {
        let records = match client.status().await {
            Ok(records) => records,
            Err(err) if err.is::<Rejected>() => json!([]),
            Err(err) => return Err(err),
        };
        if replace || records != self.records {
            send(socket, json!({"type":"program-status","records":records})).await?;
            self.records = records;
        }
        Ok(())
    }

    async fn refresh(&mut self, socket: &mut WebSocket, client: &mut Client<Relay>) -> Result<()> {
        self.ticks = (self.ticks + 1) % 6;
        if client.dirty || self.ticks == 0 {
            let mut state = client.refresh().await?;
            if state != self.catalog {
                self.catalog = state.clone();
                state["passive"] = json!(true);
                send(socket, state).await?;
            }
        }
        self.status(socket, client, false).await
    }

    async fn inspect(
        &self,
        socket: &mut WebSocket,
        client: &mut Client<Relay>,
        history: bool,
    ) -> Result<()> {
        let mut state = self.catalog.clone();
        state["passive"] = json!(true);
        let result = if history {
            client.history().await.map(Value::String)
        } else {
            client.details().await
        };
        match result {
            Ok(value) => state[if history { "history" } else { "details" }] = value,
            Err(err) if err.is::<Rejected>() => state["notice"] = json!(err.to_string()),
            Err(err) => return Err(err),
        }
        send(socket, state).await
    }
}

impl Viewer {
    async fn perform(
        &self,
        socket: &mut WebSocket,
        client: &mut Client<Relay>,
        monitor: &mut Monitor,
        control: &Control,
        value: &Value,
    ) -> Result<Option<String>> {
        let kind = value["type"].as_str().unwrap_or_default();
        let result = match kind {
            "rex-select" => {
                client
                    .select(
                        value["session"].as_str().unwrap_or_default(),
                        value["block"].as_str().unwrap_or_default(),
                    )
                    .await
            }
            "rex-action" => client.manage(value).await,
            _ => client.create(kind).await,
        };
        let (mut state, notice) = match result {
            Ok(state) => (state, None),
            Err(err) if err.is::<Rejected>() => (client.refresh().await?, Some(err.to_string())),
            Err(err) => return Err(err),
        };
        monitor.catalog = state.clone();
        if let Some(notice) = notice {
            state["notice"] = json!(notice);
        }
        if !client.block.is_empty() && control.allows_input() {
            client.resize(self.cols, self.rows).await?;
        }
        send(socket,json!({"type":"replay-start","pane_id":self.pane,"session_id":self.id,"replay_mode":"snapshot","replay_after":0})).await?;
        send(socket, state).await?;
        let last = if client.block.is_empty() {
            None
        } else {
            let screen = client.screen().await?;
            paint_screen(socket, &screen).await?;
            Some(screen)
        };
        send(socket,json!({"type":"replay-complete","pane_id":self.pane,"session_id":self.id,"last_sequence":0})).await?;
        monitor.status(socket, client, true).await?;
        Ok(last)
    }

    async fn serve(mut self, socket: &mut WebSocket, selector: &str, login: &str) -> Result<()> {
        let control = Control::new(&self.state, &self.id, self.single)?;
        let mut updates = self.state.terminal_control.subscribe(&self.id);
        let (_child, mut client) =
            connect(&mut relay_command(&self.state, selector, login)?).await?;
        control.report(socket).await?;
        let ready = json!({"type":"ready","session_id":self.id,"cols":self.cols,"rows":self.rows});
        send(socket, ready).await?;
        let mut monitor = Monitor::default();
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last = None;
        let mut paint = Instant::now();
        let mut fast_until = paint;
        loop {
            tokio::select! {
                _ = tick.tick(), if !monitor.catalog.is_null() => monitor.refresh(socket, &mut client).await?,
                () = control_changed(&mut updates) => control.report(socket).await?,
                () = tokio::time::sleep_until(paint), if !client.block.is_empty() => {
                    let screen = match client.screen().await {
                        Ok(screen) => screen,
                        Err(err) if err.is::<Rejected>() => {
                            client.dirty = true;
                            monitor.refresh(socket, &mut client).await?;
                            if !client.block.is_empty() { return Err(err); }
                            last = None;
                            continue;
                        }
                        Err(err) => return Err(err),
                    };
                    if last.as_ref() != Some(&screen) {
                        paint_screen(socket, &screen).await?;
                        last = Some(screen);
                        fast_until = Instant::now() + Duration::from_secs(1);
                    }
                    paint = Instant::now() + Duration::from_millis(if Instant::now() < fast_until { 65 } else { 500 });
                }
                incoming = socket.recv() => {
                    let Some(message) = incoming else { break };
                    let value: Value = match message? {
                        Message::Close(_) => break,
                        Message::Text(text) => serde_json::from_str(&text)?,
                        _ => continue,
                    };
                    let kind = value["type"].as_str().unwrap_or_default();
                    let writable = control.allows_input();
                    match kind {
                        "rex-details" | "rex-history" if !client.block.is_empty() && value["block"] == client.block && value["session"] == client.session => {
                            monitor.inspect(socket, &mut client, kind == "rex-history").await?;
                        }
                        "rex-action" | "rex-select" | "rex-new-session" | "rex-new-window" | "rex-split-right" | "rex-split-down" => {
                            let stale_split = kind.starts_with("rex-split-") && (client.block.is_empty()
                                || value["session"] != client.session || value["block"] != client.block);
                            if kind != "rex-select" && (!writable || stale_split) {
                                control.report(socket).await?;
                                send(socket, json!({"type":"rex-denied"})).await?;
                                continue;
                            }
                            last = self.perform(socket, &mut client, &mut monitor, &control, &value).await?;
                            paint = Instant::now() + Duration::from_millis(65);
                        }
                        "rex-input" if writable && !client.block.is_empty() && value["block"] == client.block => {
                            client.input(value["data"].as_str().context("missing Rex input")?).await?;
                            paint = Instant::now();
                            fast_until = paint + Duration::from_secs(1);
                        }
                        "resize" if writable => {
                            let cols = serde_json::from_value(value["cols"].clone())?;
                            let rows = serde_json::from_value(value["rows"].clone())?;
                            validate_size(cols, rows)?;
                            (self.cols, self.rows) = (cols, rows);
                            if !client.block.is_empty() {
                                client.resize(cols, rows).await?;
                                paint = Instant::now();
                            }
                        }
                        "take-control" | "release-control" => {
                            if let Some(id) = &control.connection {
                                if kind == "take-control" {
                                    self.state.terminal_control.take_control(&self.id, id)?;
                                } else {
                                    self.state.terminal_control.release_control(&self.id, id)?;
                                }
                                control.report(socket).await?;
                            }
                        }
                        "ping" => send(socket,json!({"type":"pong"})).await?,
                        "close" => break,
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
}

async fn paint_screen(socket: &mut WebSocket, screen: &str) -> Result<()> {
    let data = format!("\x1bc{screen}").into_bytes();
    timeout(
        Duration::from_secs(8),
        socket.send(Message::Binary(data.into())),
    )
    .await??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    use std::process::Command;

    #[test]
    fn selects_only_the_matching_private_hc_runtime() {
        let scope = uuid::Uuid::new_v4().simple().to_string();
        let root = std::env::temp_dir().join(format!("rex-{scope}"));
        let runtime = root.join("hc");
        fs::create_dir_all(runtime.join("rex")).unwrap();
        let _listener = UnixListener::bind(runtime.join("rex/server.sock")).unwrap();
        let probe = |candidate: &str| {
            let script = super::CHECK
                .replace("/tmp/neko-hc-$1-@scope@", "$HOME/@scope@")
                .replace("@scope@", candidate)
                .replace("/run/", "$HOME/run/");
            Command::new("/bin/sh")
                .env("HOME", &root)
                .args(["-c", &format!("set -- \"$(id -u)\" \"$(id -g)\"\n{script}")])
                .status()
                .unwrap()
                .success()
        };
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(probe("hc"));
        assert!(!probe("other"));
        std::os::unix::fs::symlink(&runtime, root.join("link")).unwrap();
        assert!(!probe("link"));
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!probe("hc"));
        fs::remove_dir_all(root).unwrap();
    }
}
