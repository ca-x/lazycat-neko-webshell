//! One verified terminal channel. Core sends the first paint and subsequent
//! deltas in order; neither is input to a second reply or detection engine.
use super::{Event, Input, store};
use anyhow::{Context, Result, bail, ensure};
use async_channel::{Receiver, Sender};
use neko_hc_client::{CLOSE, CREDIT, Client, DATA, FOCUS, Frame, RESIZE};
use serde_json::{Value, json};
use std::time::Duration;

pub(super) fn check_size(cols: u16, rows: u16) -> Result<()> {
    // Match the native observer's accepted layout before issuing a run/resize.
    ensure!(
        (1..=500).contains(&cols) && (1..=200).contains(&rows),
        "unsupported hc grid"
    );
    Ok(())
}

pub(super) fn grid(terminal: &Value, (cols, rows): (u16, u16)) -> Result<(u16, u16)> {
    let dimension = |key: &str, fallback| match terminal.get(key) {
        None => Ok(fallback),
        Some(value) => value
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .context("bad hc grid"),
    };
    let cols = dimension("cols", cols)?;
    let rows = dimension("rows", rows)?;
    check_size(cols, rows)?;
    Ok((cols, rows))
}

pub(super) fn exit(value: &Value) -> Result<Event> {
    ensure!(
        matches!(
            value["reason"].as_str(),
            Some("exited" | "killed" | "finished")
        ),
        "hc channel lost; reattach the saved terminal, it may still be running"
    );
    let code = value["exit_code"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .context("hc terminal ended without an exit code")?;
    // hc serializes an i32. Windows process status is a DWORD and can have
    // the high bit set. A negative Unix sentinel is not an exit status.
    #[cfg(windows)]
    let code = code.cast_unsigned();
    #[cfg(unix)]
    let code = u32::try_from(code).context("negative hc exit code")?;
    Ok(Event::Exit(code))
}

pub(super) async fn serve(
    client: &mut Client,
    terminal: &Value,
    (cols, rows): (u16, u16),
    resumed: bool,
    rx: &Receiver<Input>,
    tx: &Sender<Event>,
) -> Result<()> {
    if terminal["state"] == "finished" {
        let screen = client
            .call(
                "terminal.read",
                json!({"terminal": terminal["address"], "lines": 1000}),
            )
            .await?;
        let text = screen["text"].as_str().context("hc omitted final screen")?;
        tx.send(Event::Grid(cols, rows)).await?;
        tx.send(Event::Snapshot(text.replace('\n', "\r\n").into_bytes()))
            .await?;
        tx.send(exit(terminal)?).await?;
        return Ok(());
    }
    let attach = client
        .call(
            "terminal.attach",
            json!({
                "terminal": terminal["address"], "cols": cols, "rows": rows, "history": 1000,
                "observe": false, "resumed": resumed, "display": {}
            }),
        )
        .await?;
    let channel = attach["channel"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n != 0)
        .context("hc omitted a nonzero terminal channel")?;
    let attached = &attach["terminal"];
    ensure!(
        attached["address"] == terminal["address"]
            && attached["name"] == terminal["name"]
            && attached["created_ms"] == terminal["created_ms"]
            && store::same_labels(&attached["labels"], &terminal["labels"]),
        "hc attachment identity changed"
    );
    let size = grid(attached, (cols, rows))?;

    // Early paints (including DATA preceding the attach reply) come out of the
    // client's queue first. There is no end-of-snapshot marker on the wire.
    let first = tokio::time::timeout(Duration::from_secs(10), next(client, channel))
        .await
        .context("hc first paint timed out")??;
    if !output(client, tx, first, Some(size)).await? {
        return Ok(());
    }
    if !rx.is_closed() && !tx.is_closed() {
        client.send(channel, FOCUS, &[1]).await?;
    }
    while !rx.is_closed() && !tx.is_closed() {
        tokio::select! {
            frame = next(client, channel) => {
                if !output(client, tx, frame?, None).await? {
                    return Ok(());
                }
            }
            input = rx.recv() => {
                let Ok(input) = input else { break; };
                // A closed receiver can still yield buffered input. Never send
                // it on behalf of a retired mount, or retry a failed write.
                if rx.is_closed() || tx.is_closed() {
                    break;
                }
                match input {
                    Input::Data(bytes) => {
                        if bytes.is_empty() { continue; }
                        ensure!(bytes.len() <= 64 * 1024, "hc input exceeds limit");
                        client.send(channel, DATA, &bytes).await?;
                    }
                    Input::Resize(cols, rows) => {
                        check_size(cols, rows)?;
                        let [a, b] = cols.to_le_bytes();
                        let [c, d] = rows.to_le_bytes();
                        client.send(channel, RESIZE, &[a, b, c, d]).await?;
                        tx.send(Event::Grid(cols, rows)).await?;
                    }
                }
            }
        }
    }
    // Graceful local retirement only detaches this viewer. On cancellation
    // dropping the connection has the same effect, even during a blocked send.
    client.send(channel, CLOSE, &[]).await
}

async fn next(client: &mut Client, channel: u32) -> Result<Frame> {
    loop {
        let frame = client.next_frame().await?.context("hc connection lost")?;
        if frame.channel == 0 {
            continue; // JSON-RPC notifications, never PTY output
        }
        ensure!(frame.channel == channel, "hc sent an unowned channel");
        return Ok(frame);
    }
}

async fn output(
    client: &mut Client,
    tx: &Sender<Event>,
    frame: Frame,
    first: Option<(u16, u16)>,
) -> Result<bool> {
    match frame.kind {
        DATA => {
            let size = u32::try_from(frame.payload.len())?;
            let event = if let Some((cols, rows)) = first {
                // The driver takes Grid as readiness. Don't announce it on a
                // failed attach, foreign channel or disconnect before paint.
                tx.send(Event::Grid(cols, rows)).await?;
                Event::Snapshot(frame.payload)
            } else {
                Event::Bytes(frame.payload)
            };
            // Credit only after delivery into the mount's bounded queue.
            tx.send(event).await?;
            client
                .send(frame.channel, CREDIT, &size.to_le_bytes())
                .await?;
            Ok(true)
        }
        CLOSE => {
            let reason = serde_json::from_slice(&frame.payload)
                .context("hc channel closed without a reason")?;
            tx.send(exit(&reason)?).await?;
            Ok(false)
        }
        _ => bail!("unexpected hc terminal frame"),
    }
}
