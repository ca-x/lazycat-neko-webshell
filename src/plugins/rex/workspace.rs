use super::{AsyncRead, AsyncWrite, Client, Rejected, Result, Value, json};

pub(super) fn rectangles(layout: &Value) -> std::collections::HashMap<&str, &Value> {
    let mut rects = std::collections::HashMap::new();
    let mut nodes = vec![layout];
    while let Some(node) = nodes.pop() {
        if let Some(id) = node["block_id"].as_str() {
            rects.insert(id, &node["rect"]);
        } else if let Some(split) = node.get("split") {
            nodes.extend([&split["before"], &split["after"]]);
        }
    }
    rects
}

impl<Stream: AsyncRead + AsyncWrite + Unpin> Client<Stream> {
    /// Passive updates must never route input to a different shell.
    pub async fn refresh(&mut self) -> Result<Value> {
        let session = if self.session.is_empty() {
            "missing".to_owned()
        } else {
            self.session.clone()
        };
        let block = if self.block.is_empty() {
            "missing".to_owned()
        } else {
            self.block.clone()
        };
        self.select(&session, &block).await
    }

    pub async fn manage(&mut self, request: &Value) -> Result<Value> {
        let action = request["action"].as_str().unwrap_or_default();
        let invalid = || Rejected("workspace", "invalid target or action".into());
        if self.session.is_empty()
            || request["session"] != self.session
            || request["block"] != self.block
        {
            return Err(invalid().into());
        }
        let mut payload = json!({"session_id":self.session});
        if action.starts_with("rename-") {
            let label = request["label"].as_str().ok_or_else(invalid)?;
            if label.chars().count() > 128 || label.chars().any(char::is_control) {
                return Err(invalid().into());
            }
            payload["label"] = json!(label);
        }
        if action.starts_with("close-") && request["confirmed"] != true {
            return Err(invalid().into());
        }
        let method =
            match action {
                "rename-session" => "session.set_label",
                "close-session" => "session.destroy",
                "rename-window" | "close-window"
                    if !self.window.is_empty() && request["window"] == self.window =>
                {
                    payload["window_id"] = json!(self.window);
                    if action == "rename-window" {
                        "session.set_window_label"
                    } else {
                        "session.close_window"
                    }
                }
                _ if self.block.is_empty() => return Err(invalid().into()),
                "clear" if request["confirmed"] == true => {
                    self.terminal("com.superlogical.terminal.clear", json!({}))
                        .await?;
                    return self.refresh().await;
                }
                _ => {
                    payload["block_id"] = json!(self.block);
                    match action {
                        "swap" => {
                            let peer = request["other"].as_str().ok_or_else(invalid)?;
                            let state = self.refresh().await?;
                            if self.block != request["block"]
                                || peer == self.block
                                || !state["panes"].as_array().into_iter().flatten().any(|item| {
                                    item["id"] == peer && item["windowId"] == self.window
                                })
                            {
                                return Err(invalid().into());
                            }
                            payload["other_block_id"] = json!(peer);
                            "session.swap_blocks"
                        }
                        "focus" => "session.focus_block",
                        "zoom" => "session.zoom_block",
                        "rename-pane" => "session.set_block_label",
                        "close-pane" => "block.close",
                        _ => return Err(invalid().into()),
                    }
                }
            };
        self.call(method, payload).await?;
        self.refresh().await
    }

    pub async fn details(&mut self) -> Result<Value> {
        let process = self
            .terminal("com.superlogical.terminal.process", json!({}))
            .await?;
        let pwd = self
            .terminal("com.superlogical.terminal.pwd", json!({}))
            .await?;
        let title = self
            .terminal("com.superlogical.terminal.title", json!({}))
            .await?;
        let size = self
            .terminal("com.superlogical.terminal.size", json!({}))
            .await?;
        let clients = self
            .call("session.list_clients", json!({"session_id":self.session}))
            .await?;
        let current = if process["foreground"].is_object() {
            &process["foreground"]
        } else {
            &process["child"]
        };
        Ok(
            json!({"title":title["title"], "cwd":current["cwd"].as_str().or_else(||pwd["pwd"].as_str()),
            "process":current["name"],"pid":current["pid"],"exit":process["last_exit"]["exit_code"],
            "columns":size["columns"], "rows":size["rows"], "clients":clients["clients"].as_array().map(Vec::len)}),
        )
    }

    pub async fn status(&mut self) -> Result<Value> {
        if self.block.is_empty() {
            return Ok(json!([]));
        }
        let status = self
            .terminal("com.superlogical.terminal.program_status", json!({}))
            .await?;
        Ok(status_records(&status))
    }
}

fn status_records(status: &Value) -> Value {
    let records = status["records"]
        .as_array()
        .into_iter()
        .flatten()
        .take(64)
        .map(|item| {
            let mut record =
                json!({"id":item["id"].as_str().unwrap_or_default(),"state":item["state"]});
            for field in ["app", "kind", "msg", "title", "progress"] {
                if !item[field].is_null() {
                    record[field] = item[field].clone();
                }
            }
            if record["app"].is_null() && item["effective_app"].is_string() {
                record["app"] = item["effective_app"].clone();
            }
            record
        })
        .collect();
    Value::Array(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_only_program_fields_including_the_root_record() {
        let status = json!({"records":[{"state":"working","effective_app":"codex","progress":0,"owner":{"pid":1},"title":null}]});
        assert_eq!(
            status_records(&status),
            json!([{"id":"","state":"working","app":"codex","progress":0}])
        );
    }
}
