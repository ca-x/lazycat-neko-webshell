//! The UI supplies a listed opaque ID and a workspace revision, never a
//! SockAPI method, an environment, an executable, or a server-side selector.
use super::{
    panes::{Key, Snapshot},
    rpc::Server,
};
use anyhow::{Result, bail, ensure};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

pub(super) async fn edit(
    server: &Server,
    root: &Path,
    id: &str,
    revision: &str,
    action: &str,
    value: &str,
) -> Result<String> {
    let snapshot = Snapshot::load(server).await?;
    let key = snapshot.guarded_key(server, root, id, revision)?;
    let label = value.trim();
    if matches!(action, "nameWorkspace" | "nameTab" | "namePane" | "newTab") {
        ensure!(
            !label.is_empty()
                && value.chars().count() <= 64
                && !value.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                }),
            "Invalid name"
        );
    } else {
        ensure!(value.is_empty(), "Unexpected Herdr argument");
    }
    let (method, args) = match action {
        "nameWorkspace" => (
            "workspace.rename",
            json!({"workspace_id":key.workspace_id,"label":label}),
        ),
        "nameTab" => ("tab.rename", json!({"tab_id":key.tab_id,"label":label})),
        "namePane" => ("pane.rename", json!({"pane_id":key.pane_id,"label":label})),
        "newTab" => (
            "tab.create",
            json!({"workspace_id":key.workspace_id,"label":label,"focus":false}),
        ),
        "right" | "down" => (
            "pane.split",
            json!({"target_pane_id":key.pane_id,"direction":action,"focus":false}),
        ),
        "closePane" => ("pane.close", json!({"pane_id":key.pane_id})),
        "closeTab" => ("tab.close", json!({"tab_id":key.tab_id})),
        "closeWorkspace" => ("workspace.close", json!({"workspace_id":key.workspace_id})),
        _ => bail!("Unsupported Herdr edit"),
    };
    key.verify(server).await?;
    let result = server.call(method, args).await?;
    let confirmed = match action {
        "newTab" | "right" | "down" => {
            let tab = action == "newTab";
            let created = Key::deserialize(&result[if tab { "root_pane" } else { "pane" }])?;
            created.validate()?;
            ensure!(
                created.workspace_id == key.workspace_id
                    && created.pane_id != key.pane_id
                    && if tab {
                        created.tab_id != key.tab_id && result["tab"]["tab_id"] == created.tab_id
                    } else {
                        created.tab_id == key.tab_id
                    },
                "Unexpected new Herdr pane"
            );
            return server.session_id(root, &created);
        }
        "nameWorkspace" => {
            result["workspace"]["workspace_id"] == key.workspace_id
                && result["workspace"]["label"] == label
        }
        "nameTab" => {
            result["tab"]["tab_id"] == key.tab_id
                && result["tab"]["workspace_id"] == key.workspace_id
                && result["tab"]["label"] == label
        }
        "namePane" => {
            Key::deserialize(&result["pane"])? == *key && result["pane"]["label"] == label
        }
        _ => {
            ensure!(result["type"] == "ok", "Unconfirmed Herdr close");
            return Ok(String::new());
        }
    };
    ensure!(confirmed, "Unconfirmed Herdr change");
    Ok(id.to_owned())
}
