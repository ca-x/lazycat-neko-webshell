use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::timeout;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

#[path = "workspace.rs"]
mod workspace;

#[derive(Debug, thiserror::Error)]
#[error("Rex {0}: {1}")]
pub(super) struct Rejected(&'static str, String);

const PROTOCOL: &str = "rex.control.v1";
const DEADLINE: Duration = Duration::from_secs(8);
const TERMINAL: &str = "com.superlogical.terminal";

pub struct Client<Stream> {
    socket: WebSocketStream<Stream>,
    sequence: u64,
    limit: usize,
    pub dirty: bool,
    window: String,
    pub session: String,
    pub block: String,
}

impl<Stream: AsyncRead + AsyncWrite + Unpin> Client<Stream> {
    pub async fn connect(stream: Stream) -> Result<Self> {
        timeout(DEADLINE, async {
            let mut request = "ws://localhost/api/control".into_client_request()?;
            request.headers_mut().insert("Sec-WebSocket-Protocol", PROTOCOL.parse()?);
            let config = WebSocketConfig::default().max_message_size(Some(2 << 20)).max_frame_size(Some(2 << 20));
            let (socket, _) = tokio_tungstenite::client_async_with_config(request, stream, Some(config)).await?;
            let mut client = Self {socket, dirty: false, window: String::new(), sequence: 0, limit: 1 << 20, session: String::new(), block: String::new()};
            let hello = json!({"type":"hello","api_revision":37,"api_min_revision":31,"client":{"name":"Neko WebShell"}});
            client.socket.send(Message::Text(hello.to_string().into())).await?;
            let welcome = client.read().await?;
            ensure!(welcome["type"] == "welcome" && welcome["protocol"] == PROTOCOL && matches!(welcome["api_revision"].as_u64(), Some(31..=37)), "Rex requires a compatible control API (31–37)");
            client.limit = usize::try_from(welcome["limits"]["max_message_bytes"].as_u64().context("missing Rex message limit")?)?.min(1 << 20);
            Ok(client)
        }).await.context("Rex handshake timed out")?
    }

    async fn read(&mut self) -> Result<Value> {
        loop {
            match self.socket.next().await.context("Rex disconnected")?? {
                Message::Text(text) => return Ok(serde_json::from_str(&text)?),
                Message::Ping(_) | Message::Pong(_) => self.socket.flush().await?,
                _ => bail!("Rex control connection ended"),
            }
        }
    }

    async fn call(&mut self, method: &'static str, payload: Value) -> Result<Value> {
        self.sequence += 1;
        let id = self.sequence.to_string();
        let request =
            json!({"type":"request", "id":id, "method":method,"payload":payload}).to_string();
        ensure!(
            request.len() <= self.limit,
            "Rex request exceeds negotiated limit"
        );
        timeout(DEADLINE, async {
            self.socket.send(Message::Text(request.into())).await?;
            loop {
                let reply = self.read().await?;
                if reply["type"] == "event" {
                    let event = &reply["payload"];
                    self.dirty |= event["type"] == "session_destroyed"
                        || event["payload"]["event"]["type"] == "session_view_changed";
                    continue;
                }
                ensure!(
                    reply["type"] == "response" && reply["id"] == id,
                    "unexpected Rex response"
                );
                if !reply["error"].is_null() {
                    return Err(Rejected(
                        method,
                        reply["error"]["code"]
                            .as_str()
                            .unwrap_or("request failed")
                            .to_owned(),
                    )
                    .into());
                }
                return Ok(reply["payload"].clone());
            }
        })
        .await
        .context("Rex request timed out")?
    }

    pub async fn select(&mut self, session: &str, block: &str) -> Result<Value> {
        self.dirty = false;
        let list = self.call("session.list", json!({})).await?;
        let sessions = list["sessions"]
            .as_array()
            .context("invalid Rex session list")?;
        let selected = sessions
            .iter()
            .find(|entry| session.is_empty() || entry["session_id"] == session);
        let next = selected
            .and_then(|entry| entry["session_id"].as_str())
            .unwrap_or_default();
        let mut panes = Vec::new();
        let mut active = None;
        if next != self.session
            && sessions
                .iter()
                .any(|item| item["session_id"] == self.session)
        {
            self.call("session.detach", json!({"session_id":self.session}))
                .await?;
        }
        if !next.is_empty() {
            // A fresh control stream must attach before it can operate on blocks.
            let view = if next == self.session {
                self.call("session.view", json!({"session_id":next}))
                    .await?
            } else {
                self.call("session.attach", json!({"session_id":next}))
                    .await?["view"]
                    .take()
            };
            for window in view["windows"]
                .as_array()
                .context("invalid Rex window list")?
            {
                if window["window_id"] == view["active_window_id"] {
                    active = window["focused_block_id"].as_str().map(str::to_owned);
                }
                for layer in window["layers"].as_array().into_iter().flatten() {
                    let rects = workspace::rectangles(&layer["layout"]);
                    for item in layer["blocks"].as_array().into_iter().flatten() {
                        if item["creator_name"] == TERMINAL && item["block_id"].is_string() {
                            panes.push(json!({"id":item["block_id"],"layer":layer["layer_id"],
                                "rect":rects.get(item["block_id"].as_str().unwrap_or_default()),"window":window["label"],"windowId":window["window_id"],
                                "focused":window["window_id"] == view["active_window_id"] && item["block_id"] == window["focused_block_id"],
                                "zoomed":window["zoomed_block_id"] == item["block_id"],"label":item["label"]}));
                        }
                    }
                }
            }
        }
        next.clone_into(&mut self.session);
        let desired = if block.is_empty() {
            active.as_deref().unwrap_or_default()
        } else {
            block
        };
        panes
            .iter()
            .find(|item| item["id"] == desired)
            .or_else(|| {
                if block.is_empty() {
                    panes.first()
                } else {
                    None
                }
            })
            .and_then(|item| item["id"].as_str())
            .unwrap_or_default()
            .clone_into(&mut self.block);
        panes
            .iter()
            .find(|item| item["id"] == self.block)
            .and_then(|item| item["windowId"].as_str())
            .unwrap_or_default()
            .clone_into(&mut self.window);
        let choices: Vec<_> = sessions
            .iter()
            .map(|entry| json!({"id":entry["session_id"],"label":entry["label"]}))
            .collect();
        Ok(
            json!({"type":"rex-state","sessions":choices,"panes":panes,"session":self.session,"block":self.block}),
        )
    }

    pub async fn create(&mut self, action: &str) -> Result<Value> {
        let layout = json!({"block":{"flavor":"com.superlogical.terminal.shell"}});
        if action == "rex-new-session" {
            let reply = self
                .call(
                    "session.create",
                    json!({"initial_windows":[{"layout":layout}]}),
                )
                .await?;
            self.select(
                reply["session_id"]
                    .as_str()
                    .context("missing new Rex session")?,
                "",
            )
            .await
        } else {
            ensure!(!self.session.is_empty(), "select a Rex session first");
            let mut payload = json!({"session_id":self.session,"layout":layout,"focus":true});
            let method = match action {
                "rex-new-window" => "session.new_window",
                "rex-split-right" | "rex-split-down" => {
                    ensure!(!self.block.is_empty(), "select a Rex terminal first");
                    payload["anchor_id"] = json!(self.block);
                    payload["side"] = json!("after");
                    payload["direction"] = json!(if action == "rex-split-right" {
                        "horizontal"
                    } else {
                        "vertical"
                    });
                    "session.new_split"
                }
                _ => bail!("unknown Rex action"),
            };
            let reply = self.call(method, payload).await?;
            let block = reply["block_ids"][0]
                .as_str()
                .context("missing new Rex terminal")?;
            self.select(&self.session.clone(), block).await
        }
    }

    async fn terminal(&mut self, method: &'static str, args: Value) -> Result<Value> {
        ensure!(!self.block.is_empty(), "no Rex terminal selected");
        self.call(
            method,
            json!({"session_id":self.session,"block_id":self.block,"args":args}),
        )
        .await
    }

    pub async fn resize(&mut self, cols: u16, rows: u16) -> Result<()> {
        self.terminal(
            "com.superlogical.terminal.resize",
            json!({"columns":cols,"rows":rows}),
        )
        .await?;
        Ok(())
    }

    pub async fn input(&mut self, text: &str) -> Result<()> {
        ensure!(text.len() <= 65536, "Rex input exceeds 64 KiB");
        let reply = self
            .terminal("com.superlogical.terminal.write", json!({"data":text}))
            .await?;
        ensure!(reply["bytes_written"] == text.len(), "incomplete Rex write");
        Ok(())
    }

    pub async fn screen(&mut self) -> Result<String> {
        timeout(DEADLINE, self.read_screen(self.limit / 2))
            .await
            .context("Rex screen timed out")?
    }

    async fn read_screen(&mut self, max_bytes: usize) -> Result<String> {
        let reply = self
            .terminal(
                "com.superlogical.terminal.format",
                json!({
                    "format":"vt", "area":{"from":{"tag":"active","x":0,"y":0}},
                    "extra_cursor":true,"extra_modes":true,"extra_keyboard":true,"extra_style":true,
                    "extra_scrolling_region":true,"max_bytes":max_bytes
                }),
            )
            .await?;
        self.read_blob(&reply, max_bytes).await
    }

    pub async fn history(&mut self) -> Result<String> {
        timeout(DEADLINE, async {
            let max_bytes = self.limit / 2;
            let reply = self
                .terminal(
                    "com.superlogical.terminal.format",
                    json!({"format":"text","trim":true,"unwrap":true,"max_bytes":max_bytes}),
                )
                .await?;
            if reply["total"].as_u64().is_some_and(|total| total > 4 << 20) {
                return Err(Rejected("history", "too_large".to_owned()).into());
            }
            self.read_blob(&reply, max_bytes).await
        })
        .await
        .context("Rex history timed out")?
    }

    async fn read_blob(&mut self, reply: &Value, max_bytes: usize) -> Result<String> {
        let mut screen = reply["content"]
            .as_str()
            .context("invalid Rex VT screen")?
            .to_owned();
        if reply["id"].is_null() {
            return Ok(screen);
        }
        // Zero selects the newest blob, which could belong to a different operation.
        let id = reply["id"]
            .as_u64()
            .filter(|id| *id != 0)
            .context("invalid Rex blob ID")?;
        let total = usize::try_from(reply["total"].as_u64().context("missing Rex screen size")?)?;
        ensure!(
            total <= 4 << 20 && screen.len() < total,
            "invalid Rex screen size"
        );
        for _ in 0..64 {
            let part = self
                .terminal(
                    "com.superlogical.terminal.blob_read",
                    json!({"id":id, "offset":screen.len(), "max_bytes":max_bytes}),
                )
                .await?;
            let data = part["data"].as_str().context("invalid Rex screen chunk")?;
            ensure!(
                part["id"] == id
                    && part["total"] == total
                    && !data.is_empty()
                    && data.len() <= total - screen.len(),
                "inconsistent Rex screen chunk"
            );
            screen.push_str(data);
            ensure!(
                part["eof"] == (screen.len() == total),
                "inconsistent Rex screen end"
            );
            if screen.len() == total {
                return Ok(screen);
            }
        }
        bail!("too many Rex screen chunks")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires a disposable Rex server"]
    async fn live_round_trip() -> Result<()> {
        let path = std::env::var("NEKO_TEST_REX_SOCKET")?;
        let mut client = Client::connect(tokio::net::UnixStream::connect(&path).await?).await?;
        let state = client.create("rex-new-session").await?;
        assert_eq!(state["panes"].as_array().unwrap().len(), 1);
        let state = client.create("rex-new-window").await?;
        assert_eq!(state["panes"].as_array().unwrap().len(), 2);
        for (action, count) in [("rex-split-right", 3), ("rex-split-down", 4)] {
            let previous = client.block.clone();
            let state = client.create(action).await?;
            assert_eq!(state["panes"].as_array().unwrap().len(), count);
            assert_ne!(client.block, previous);
        }
        let layout = client.refresh().await?;
        let selected = layout["panes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == client.block)
            .unwrap();
        assert!(selected["rect"].is_array());
        let peer = &layout["panes"][2]["id"];
        for _ in 0..2 {
            client.manage(&json!({"action":"swap","session":client.session,"block":client.block,"other":peer})).await?;
        }
        for action in [
            "rename-session",
            "rename-window",
            "rename-pane",
            "focus",
            "zoom",
            "zoom",
            "clear",
        ] {
            let state = client
                .manage(
                    &json!({"action":action,"session":client.session,"block":client.block,
                "window":client.window,"label":"Neko QA","confirmed":true}),
                )
                .await?;
            assert!(!state["block"].as_str().unwrap().is_empty());
        }
        assert!(
            client
                .manage(
                    &json!({"action":"close-pane","session":client.session,"block":client.block})
                )
                .await
                .is_err()
        );
        assert!(client.manage(&json!({"action":"close-pane","session":client.session,"block":"old","confirmed":true})).await.is_err());
        client.resize(90, 28).await?;
        assert_eq!(client.details().await?["columns"], 90);
        assert!(client.status().await?.is_array());
        client.input("printf 'neko%s\\n' rex\r").await?;
        let session = client.session.clone();
        let block = client.block.clone();
        drop(client);
        let mut client = Client::connect(tokio::net::UnixStream::connect(path).await?).await?;
        client.select(&session, &block).await?;
        for _ in 0..30 {
            if client.screen().await?.contains("nekorex") {
                assert!(client.history().await?.contains("nekorex"));
                assert!(client.read_screen(64).await?.contains("nekorex"));
                client.select(&session, "missing").await?;
                assert!(client.block.is_empty());
                client.select(&session, &block).await?;
                let mut other = Client::connect(
                    tokio::net::UnixStream::connect(std::env::var("NEKO_TEST_REX_SOCKET")?).await?,
                )
                .await?;
                other.select(&session, &block).await?;
                other.manage(&json!({"action":"close-pane","session":session,"block":block,"confirmed":true})).await?;
                assert_eq!(client.refresh().await?["block"], "");
                client.select(&session, "").await?;
                client.manage(&json!({"action":"close-window","session":session,"window":client.window,"block":client.block,"confirmed":true})).await?;
                client.manage(&json!({"action":"close-session","session":session,"block":client.block,"confirmed":true})).await?;
                assert!(client.session.is_empty());
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        bail!("Rex output not restored")
    }
}
