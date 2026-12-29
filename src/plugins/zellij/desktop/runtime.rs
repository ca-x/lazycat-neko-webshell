use std::{io, sync::Arc};

use neko_plugin::{BoxFuture, InvokeReply, InvokeRequest, PluginError, Resources, RuntimePlugin};
use serde_json::json;

use super::arguments;
mod sessions {
    include!("sessions.rs");
}
mod launch {
    include!("launch.rs");
}
pub(crate) use launch::command;

pub(super) fn build(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Zellij))
}

struct Zellij;

// Rutis can only read a local snapshot. The PTY host owns both launch intents.
impl RuntimePlugin for Zellij {
    fn id(&self) -> &'static str {
        "zellij"
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            if request.operation != "list"
                || !request.target.session_id.is_empty()
                || !request.target.metadata.is_empty()
            {
                return Err(PluginError::invalid_argument("expected local Zellij list"));
            }
            arguments(&request, &[])?;
            let result = tokio::task::spawn_blocking(sessions::snapshot)
                .await
                .map_err(|_| PluginError::unavailable("Zellij list unavailable"))?;
            let value = match result {
                Ok((_, listing)) => {
                    json!({"status": "ready", "sessions": listing.sessions, "skipped": listing.skipped})
                }
                Err(error) => json!({"status": match error.kind() {
                    io::ErrorKind::Unsupported => "unsupported",
                    io::ErrorKind::NotFound => "missing",
                    io::ErrorKind::TimedOut => "timeout",
                    _ => "failed",
                }}),
            };
            InvokeReply::json("complete", &value)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_reserves_exited_names_and_never_truncates_unsafe_names() {
        let text = b"dev-1 [Created 1h 4m ago] \nold [Created 3days ago] (EXITED - attach to resurrect)\nwith spaces [Created 1m ago] \n--create [Created 3s ago] \n";
        let listing = sessions::parse(Some(0), text, b"").unwrap();
        assert_eq!(
            serde_json::to_value(listing).unwrap(),
            json!({
                "sessions": [{"name":"dev-1","running":true}, {"name":"old","running":false}], "skipped":2
            })
        );
    }

    #[test]
    fn only_the_documented_empty_result_allows_creating_the_first_session() {
        let empty = b"No active zellij sessions found.\n";
        assert!(
            sessions::parse(Some(1), b"", empty)
                .unwrap()
                .sessions
                .is_empty()
        );
        assert!(sessions::parse(None, b"", empty).is_err());
        assert!(sessions::parse(Some(1), b"", b"permission denied").is_err());
        for text in [
            "",
            "dev\n",
            "dev [Created 1h ago] (unknown)",
            "dev [Created 1s ago]\ndev [Created 2s ago]",
            &"x [Created 0s ago]\n".repeat(257),
        ] {
            assert!(sessions::parse(Some(0), text.as_bytes(), b"").is_err());
        }
    }

    #[tokio::test]
    async fn rutis_rejects_launch_actions_arguments_and_foreign_targets_without_probing() {
        let plugin = build(&Resources::default()).unwrap();
        for (op, payload, target) in [
            ("create", "{}", ""),
            ("attach", "{}", ""),
            ("list", r#"{"name":"dev"}"#, ""),
            ("list", "{}", "other"),
        ] {
            let request = InvokeRequest {
                target: neko_plugin::TargetRequest {
                    session_id: target.to_owned(),
                    ..Default::default()
                },
                operation: op.into(),
                content_type: "application/json".into(),
                payload: payload.as_bytes().to_vec(),
            };
            assert!(plugin.invoke(request).await.is_err());
        }
    }
}
