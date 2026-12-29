//! Current-user Herdr SockAPI, not hc and not a PTY running the TUI. The
//! running server owns the screen, VT replies, focus, layout and lifetime.
mod management;
#[path = "../../../../../../src/herdr/native_input.rs"]
mod native_input;
#[path = "herdr/panes.rs"]
mod panes;
#[path = "herdr/rpc.rs"]
mod rpc;
#[cfg(all(test, unix))]
#[path = "herdr/tests.rs"]
mod tests;
#[cfg_attr(
    windows,
    expect(
        dead_code,
        reason = "The shared host transport also exports an hc-only pipe check"
    )
)]
#[path = "../../../../../host/src/herdr/transport.rs"]
mod transport;

use super::{Event, Input, Session};
use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use panes::Snapshot;
use rpc::Server;
use std::{path::Path, time::Duration};
use tokio::time::{Instant, sleep_until};

const POLL: Duration = Duration::from_millis(200);
const LAYOUT_POLL: Duration = Duration::from_secs(1);

pub(super) async fn edit(
    root: &Path,
    id: &str,
    revision: &str,
    action: &str,
    value: &str,
) -> Result<String> {
    let server = Server::discover().await?;
    management::edit(&server, root, id, revision, action, value).await
}

pub(super) async fn list(root: &Path) -> Result<Vec<Session>> {
    let server = Server::discover().await?;
    Snapshot::load(&server).await?.sessions(&server, root)
}

pub(super) async fn run(
    root: &Path,
    id: Option<&str>,
    cols: u16,
    rows: u16,
    rx: Receiver<Input>,
    tx: Sender<Event>,
) -> Result<()> {
    if rx.is_closed() || tx.is_closed() {
        return Ok(());
    }
    ensure!(
        id.is_none_or(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())),
        "Select a Herdr pane from the current pane list"
    );
    // No spawned reader/writer or detached process. Dropping the mount drops
    // the in-flight RPC, status child (kill_on_drop) and all queued input.
    tokio::select! {
        biased;
        () = tx.closed() => Ok(()),
        result = async {
            let server = Server::discover().await?;
            attach(&server, root, id, (cols, rows), &rx, &tx).await
        } => result,
    }
}

async fn attach(
    server: &Server,
    root: &Path,
    id: Option<&str>,
    size: (u16, u16),
    rx: &Receiver<Input>,
    tx: &Sender<Event>,
) -> Result<()> {
    if rx.is_closed() || tx.is_closed() {
        return Ok(());
    }
    let creating = id.is_none();
    let id = match id {
        Some(id) => id.to_owned(),
        None => panes::create(server, root).await?,
    };
    let mut pane = Snapshot::load(server)
        .await?
        .select(server, root, &id, size)?;
    if creating {
        tx.send(Event::Created(id)).await?;
    }

    let mut previous = None;
    let mut poll = Instant::now();
    let mut layout_due = poll + LAYOUT_POLL;
    while !rx.is_closed() {
        tokio::select! {
            () = sleep_until(poll) => {
                let mut size = pane.size;
                if pane.has_layout && Instant::now() >= layout_due {
                    size = pane.key.refresh_layout(server).await?;
                    layout_due = Instant::now() + LAYOUT_POLL;
                }
                let text = pane.key.visible(server).await?;
                let grid_changed = previous.is_none() || size != pane.size;
                if grid_changed || previous.as_ref() != Some(&text) {
                    // pane.read can omit terminal_id. Verify changed content
                    // before publishing it, not just when the user types.
                    pane.key.verify(server).await?;
                    if grid_changed {
                        tx.send(Event::Grid(size.0, size.1)).await?;
                        pane.size = size;
                    }
                    tx.send(Event::Snapshot(text.as_bytes().to_vec())).await?;
                    previous = Some(text);
                }
                poll = Instant::now() + POLL;
            }
            input = rx.recv(), if previous.is_some() => match input {
                Err(_) => break,
                Ok(Input::Resize(..)) => {} // Even newly created panes belong to Herdr's layout.
                Ok(Input::Data(data)) => {
                    if data.is_empty() { continue; }
                    ensure!(data.len() <= rpc::REQUEST_LIMIT, "Herdr input exceeds limit");
                    let (method, params) = native_input::request(&pane.key.pane_id, &data)
                        .map_err(anyhow::Error::msg)?;
                    pane.key.verify(server).await?;
                    if rx.is_closed() || tx.is_closed() { break; }
                    let ack = server.call(method, params).await
                        .context("Herdr input unconfirmed; not retried")?;
                    ensure!(ack["type"] == "ok", "Herdr input not acknowledged; not retried");
                }
            }
        }
    }
    Ok(())
}

// Adapter for the shared WebShell/host native_input test vectors only.
#[cfg(test)]
fn terminal_mcp_input_request(
    pane: &str,
    data: &str,
) -> Result<(&'static str, serde_json::Value), String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let bytes = STANDARD.decode(data).map_err(|e| e.to_string())?;
    native_input::request(pane, &bytes)
}
