//! Pane selectors are issued by a particular server generation. Never resolve
//! them through the current/focused pane, and never fall back to another pane.
use super::{Session, rpc::Server};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

const SCREEN_LIMIT: usize = 256 * 1024;

#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) pane_id: String,
    pub(super) workspace_id: String,
    pub(super) tab_id: String,
    // Older SockAPI revisions have only the fully qualified pane identity.
    terminal_id: Option<String>,
}

impl Key {
    pub(super) fn validate(&self) -> Result<()> {
        for id in [&self.pane_id, &self.tab_id, &self.workspace_id]
            .into_iter()
            .chain(&self.terminal_id)
        {
            ensure!(
                !matches!(id.as_str(), "" | "current" | "focused")
                    && id.len() <= 256
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-:.".contains(&b)),
                "Invalid Herdr pane identity"
            );
        }
        Ok(())
    }

    // send_text/send_input only accept pane_id, not terminal_id. Validate the
    // binding immediately before sending, even if the visible text is unchanged.
    pub(super) async fn verify(&self, server: &Server) -> Result<()> {
        let result = server
            .call("pane.get", json!({"pane_id":self.pane_id}))
            .await?;
        let pane = result.get("pane").unwrap_or(&result);
        ensure!(
            Self::deserialize(pane)? == *self,
            "Herdr pane changed; refresh the pane list"
        );
        Ok(())
    }

    pub(super) async fn visible(&self, server: &Server) -> Result<String> {
        let mut result = server
            .call(
                "pane.read",
                json!({
                    "pane_id":self.pane_id,"source":"visible","format":"ansi","strip_ansi":false
                }),
            )
            .await?;
        let read = result.get_mut("read").map(Value::take).unwrap_or(result);
        let read: Read = serde_json::from_value(read).context("Invalid Herdr screen response")?;
        ensure!(
            read.key.pane_id == self.pane_id
                && read.key.workspace_id == self.workspace_id
                && read.key.tab_id == self.tab_id
                && (read.key.terminal_id.is_none() || read.key.terminal_id == self.terminal_id),
            "Herdr returned a screen for another pane"
        );
        ensure!(
            read.source == "visible"
                && read.format == "ansi"
                && !read.truncated
                && read.text.len() <= SCREEN_LIMIT,
            "Herdr did not return a complete visible ANSI screen"
        );
        Ok(read.text)
    }

    fn layout(&self, layout: &Value) -> Result<(u16, u16)> {
        ensure!(
            layout["tab_id"] == self.tab_id && layout["workspace_id"] == self.workspace_id,
            "Herdr pane layout changed"
        );
        let pane = layout["panes"]
            .as_array()
            .and_then(|panes| panes.iter().find(|p| p["pane_id"] == self.pane_id))
            .context("Herdr pane missing from layout")?;
        let rect = &pane["rect"];
        grid(rect["width"].as_u64(), rect["height"].as_u64())
    }

    pub(super) async fn refresh_layout(&self, server: &Server) -> Result<(u16, u16)> {
        let result = server
            .call("pane.layout", json!({"pane_id":self.pane_id}))
            .await?;
        self.layout(result.get("layout").unwrap_or(&result))
    }
}

#[derive(Deserialize)]
struct Read {
    #[serde(flatten)]
    key: Key,
    source: String,
    format: String,
    truncated: bool,
    text: String,
}

fn grid(cols: Option<u64>, rows: Option<u64>) -> Result<(u16, u16)> {
    match (cols, rows) {
        (Some(cols @ 1..=500), Some(rows @ 1..=200)) => Ok((cols as u16, rows as u16)),
        _ => anyhow::bail!("Herdr returned invalid or unsupported pane dimensions"),
    }
}

#[derive(Deserialize)]
struct Workspace {
    workspace_id: String,
    label: Option<String>,
}

#[derive(Deserialize)]
struct Tab {
    workspace_id: String,
    tab_id: String,
    label: Option<String>,
}

#[derive(Deserialize)]
struct Scroll {
    viewport_rows: u64,
}

#[derive(Deserialize)]
struct Info {
    #[serde(flatten)]
    key: Key,
    label: Option<String>,
    title: Option<String>,
    terminal_title_stripped: Option<String>,
    scroll: Option<Scroll>,
}

fn display(id: &str, name: Option<&str>) -> String {
    let name: String = name
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(64)
        .collect();
    match name.trim() {
        "" => id.to_owned(),
        name => format!("{id} · {name}"),
    }
}

#[derive(Deserialize)]
pub(super) struct Snapshot {
    panes: Vec<Info>,
    #[serde(default)]
    workspaces: Vec<Workspace>,
    #[serde(default)]
    tabs: Vec<Tab>,
    #[serde(default)]
    layouts: Vec<Value>,
}

impl Snapshot {
    pub(super) async fn load(server: &Server) -> Result<Self> {
        // Like WebShell, use the legacy list for protocols 14 and 15.
        let method = if server.protocol >= 16 {
            "session.snapshot"
        } else {
            "pane.list"
        };
        let mut data = server.call(method, json!({})).await?;
        let data = data.get_mut("snapshot").map(Value::take).unwrap_or(data);
        let snapshot: Self =
            serde_json::from_value(data).context("Herdr did not return a valid pane list")?;
        let mut seen = HashSet::new();
        for pane in &snapshot.panes {
            pane.key.validate()?;
            ensure!(
                seen.insert(&pane.key.pane_id),
                "Ambiguous Herdr pane identity"
            );
        }
        Ok(snapshot)
    }

    pub(super) fn sessions(&self, server: &Server, root: &Path) -> Result<Vec<Session>> {
        let workspaces: HashMap<_, _> = self
            .workspaces
            .iter()
            .map(|w| {
                (
                    &w.workspace_id,
                    display(&w.workspace_id, w.label.as_deref()),
                )
            })
            .collect();
        let tabs: HashMap<_, _> = self
            .tabs
            .iter()
            .map(|t| {
                (
                    (&t.workspace_id, &t.tab_id),
                    display(&t.tab_id, t.label.as_deref()),
                )
            })
            .collect();
        ensure!(
            workspaces.len() == self.workspaces.len() && tabs.len() == self.tabs.len(),
            "Ambiguous Herdr groups"
        );
        // A label change or any change to this workspace's membership invalidates
        // pending confirmations, without breaking independent live attachments.
        let mut groups = HashMap::new();
        for p in &self.panes {
            let k = &p.key;
            groups
                .entry(&k.workspace_id)
                .or_insert_with(Vec::new)
                .push((
                    k,
                    &p.label,
                    workspaces.get(&k.workspace_id),
                    tabs.get(&(&k.workspace_id, &k.tab_id)),
                ));
        }
        let mut guards = HashMap::new();
        for (id, mut members) in groups {
            if server.protocol >= 16 && members.iter().all(|(key, ..)| key.terminal_id.is_some()) {
                members.sort_by_key(|(k, ..)| &k.pane_id);
                guards.insert(id, server.session_id(root, &members)?);
            }
        }
        self.panes
            .iter()
            .map(|p| {
                let k = &p.key;
                let title = p
                    .label
                    .as_deref()
                    .or(p.title.as_deref())
                    .or(p.terminal_title_stripped.as_deref());
                Ok(Session {
                    id: server.session_id(root, k)?,
                    label: display(&k.pane_id, title),
                    workspace: workspaces
                        .get(&k.workspace_id)
                        .unwrap_or(&k.workspace_id)
                        .clone(),
                    tab: tabs
                        .get(&(&k.workspace_id, &k.tab_id))
                        .unwrap_or(&k.tab_id)
                        .clone(),
                    revision: guards.get(&k.workspace_id).cloned().unwrap_or_default(),
                })
            })
            .collect()
    }

    pub(super) fn guarded_key(
        &self,
        server: &Server,
        root: &Path,
        id: &str,
        revision: &str,
    ) -> Result<&Key> {
        ensure!(!revision.is_empty(), "Refresh the Herdr workspace");
        self.sessions(server, root)?
            .iter()
            .zip(&self.panes)
            .find(|(row, _)| row.id == id && row.revision == revision)
            .map(|(_, info)| &info.key)
            .context("Herdr workspace changed")
    }

    pub(super) fn select(
        self,
        server: &Server,
        root: &Path,
        id: &str,
        (cols, rows): (u16, u16),
    ) -> Result<Pane> {
        for info in self.panes {
            let key = info.key;
            if server.session_id(root, &key)? != id {
                continue;
            }
            let has_layout = !self.layouts.is_empty();
            let size = if has_layout {
                let layout = self
                    .layouts
                    .iter()
                    .find(|l| l["tab_id"] == key.tab_id && l["workspace_id"] == key.workspace_id)
                    .context("Herdr pane layout unavailable")?;
                key.layout(layout)?
            } else {
                // Legacy pane.list has no layout. The local hint is only a
                // renderer fallback, never a request to change the server.
                let rows = info.scroll.map_or(rows.into(), |s| s.viewport_rows);
                grid(Some(cols.into()), Some(rows))?
            };
            return Ok(Pane {
                key,
                size,
                has_layout,
            });
        }
        anyhow::bail!("Herdr pane is gone or its identity changed; refresh the pane list")
    }
}

pub(super) struct Pane {
    pub(super) key: Key,
    pub(super) size: (u16, u16),
    pub(super) has_layout: bool,
}

pub(super) async fn create(server: &Server, root: &Path) -> Result<String> {
    let result = server
        .call("workspace.create", json!({"focus":false,"label":"Neko"}))
        .await
        .context(
            "Herdr workspace creation unconfirmed; check the pane list before creating another",
        )?;
    let key = Key::deserialize(&result["root_pane"])
        .context("Herdr created a workspace without a usable root pane")?;
    key.validate()?;
    ensure!(
        result["workspace"]["workspace_id"] == key.workspace_id
            && result["tab"]["tab_id"] == key.tab_id,
        "Herdr created a workspace but its root pane identity is inconsistent"
    );
    server.session_id(root, &key)
}
