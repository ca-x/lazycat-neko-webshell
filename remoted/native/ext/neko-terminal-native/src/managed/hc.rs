//! NSH owns only the journal and the `hc connect` viewer. Core owns the PTYs,
//! their screens and VT replies. No endpoint, address or command comes from UI.
#[path = "hc/connect.rs"]
mod connect;
#[path = "hc/store.rs"]
mod store;
#[path = "hc/stream.rs"]
mod stream;
#[cfg(test)]
#[path = "hc/tests.rs"]
mod tests;

use super::{Event, Input, Session};
use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use neko_hc_client::Client;
use serde_json::{Value, json};
use std::path::Path;
use store::{Journal, Record};

/// Discovery is deliberately offline. Even `hc connect` may start a core.
/// A lost run reply leaves a selectable UUID, not a reason to issue another run.
pub(super) async fn list(root: &Path) -> Result<Vec<Session>> {
    let Some(saved) = Journal::read(&root.join("hc"))? else {
        return Ok(Vec::new());
    };
    Ok(saved
        .terminals
        .into_iter()
        .rev()
        .map(|record| Session {
            id: record.id.to_string(),
            workspace: String::new(),
            tab: String::new(),
            revision: String::new(),
            label: match record.address {
                Some(address) => format!("hc · {address}"),
                None => format!("hc · {} (待确认)", &record.id.simple().to_string()[..8]),
            },
        })
        .collect())
}

pub(super) async fn run(
    root: &Path,
    id: Option<&str>,
    cols: u16,
    rows: u16,
    rx: Receiver<Input>,
    tx: Sender<Event>,
) -> Result<()> {
    stream::check_size(cols, rows)?;
    if rx.is_closed() || tx.is_closed() {
        return Ok(());
    }
    // No detached session task: cancellation drops the client, its connection
    // child, the decoder/writer and this mount's pending input together.
    tokio::select! {
        biased;
        () = tx.closed() => Ok(()),
        result = async {
            let (mut client, terminal, identity) = open(root, id, cols, rows).await?;
            if id.is_none() {
                tx.send(Event::Created(identity)).await?;
            }
            let size = if id.is_some() {
                // A returning viewer adopts the existing PTY's grid, not the
                // newly mounted window's dimensions.
                stream::grid(&terminal, (cols, rows))?
            } else {
                (cols, rows)
            };
            let result = stream::serve(&mut client, &terminal, size, id.is_some(), &rx, &tx).await;
            let closed = client.close().await;
            result.and(closed)
        } => result,
    }
}

async fn open(
    root: &Path,
    id: Option<&str>,
    cols: u16,
    rows: u16,
) -> Result<(Client, Value, String)> {
    let dir = root.join("hc");
    let id = id
        .map(|value| {
            uuid::Uuid::try_parse(value)
                .ok()
                .filter(|id| id.to_string() == value)
                .context("hc session is not owned by this app")
        })
        .transpose()?;
    // Serialize the read-modify-write cycle across windows/processes. Release
    // before streaming; another attachment never waits for this PTY to exit.
    let _lock = store::lock(&dir).await?;
    let mut saved = match Journal::read(&dir)? {
        Some(saved) => saved,
        None => {
            ensure!(id.is_none(), "hc session is not owned by this app");
            let saved = Journal::new();
            saved.write(&dir).await?;
            saved
        }
    };
    let index = match id {
        Some(id) => saved
            .terminals
            .iter()
            .position(|r| r.id == id)
            .context("hc session is not owned by this app")?,
        None => saved.terminals.len(),
    };
    let mut client = connect::start(&dir, &saved, id.is_none()).await?;
    saved.bind_core(client.hello())?;
    let terminal = if id.is_none() {
        let record = Record::new();
        let params = json!({
            "name": record.name(), "labels": record.labels(saved.namespace),
            "no_parent": true, "no_notify": true, "outlive_parent": true, "keep": true,
            "size": {"cols": cols, "rows": rows},
            "env": {"TERM": "xterm-256color", "TERM_PROGRAM": "neko-terminal", "COLORTERM": "truecolor"}
        });
        saved.terminals.push(record);
        // The only non-idempotent RPC. Commit both the pinned core and UUID
        // first, including if the future is dropped while waiting for a reply.
        saved.write(&dir).await?;
        client
            .call("terminal.run", params)
            .await
            .context("hc creation outcome unknown; reconnect the saved session to check it")?
    } else {
        let record = &saved.terminals[index];
        let list = client
            .call(
                "terminal.list",
                json!({"all": true, "labels": record.labels(saved.namespace)}),
            )
            .await?;
        record.resolve(saved.namespace, list)?
    };
    let record = &mut saved.terminals[index];
    let address = record.verify(saved.namespace, &terminal)?;
    if record.address.is_none() {
        record.address = Some(address.to_owned());
        saved.write(&dir).await?;
    }
    Ok((client, terminal, saved.terminals[index].id.to_string()))
}
