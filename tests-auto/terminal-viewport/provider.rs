//! Loopback-only adapter for `npm run test:browser -- terminal-viewport`.
//! Replace `LightOS` launch, not the Provider's attach/resize or the Agent PTY.
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use axum::{Router, routing::get};

use super::*;
use crate::agent_protocol::{read_agent_response, snapshot_request, write_agent_request};

#[tokio::test]
#[ignore = "started and stopped by tests-auto/terminal-viewport/run.mjs"]
async fn provider() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var("NEKO_VIEWPORT_TEST_DIR")?);
    let binary = std::env::var("NEKO_VIEWPORT_TEST_AGENT")?;
    let selector = std::env::var("NEKO_VIEWPORT_TEST_SELECTOR")?;
    let path = dir.join("agent.sock");
    let stream = UnixStream::connect(&path)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write_agent_request(&stream, &snapshot_request(&selector, ""))?;
    let workspace = read_agent_response(stream)?
        .state
        .into_option()
        .context("workspace")?;
    let pane = &workspace.tabs[0].panes[0];
    let session = pane.session_id.clone().context("session")?;
    let pane_id = pane.id.clone();
    let state = Arc::new(AppState::new_for_test(dir.join("test.db")));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let route = format!("/{}", Uuid::new_v4());
    let url = format!("ws://{}{route}", listener.local_addr()?);
    let app = Router::new().route(
        &route,
        get(
            move |Query(query): Query<TerminalQuery>, ws: WebSocketUpgrade| async move {
                ws.on_upgrade(move |socket| async move {
                    let (sender, receiver) = socket.split();
                    let control = terminal_control_guard(&state, &query, &session).unwrap();
                    let _lease = TerminalControlLease::new(state.clone(), control.clone());
                    let target = AgentTerminalAttachTarget {
                        selector: selector.clone(),
                        username: String::new(),
                        pane_id,
                        cols: query.cols.unwrap(),
                        rows: query.rows.unwrap(),
                        replay_after: 0,
                        output_limit: 1024,
                        control,
                        client_reply_authority: ClientReplyAuthority::Server,
                    };
                    let result = serve_agent_attach(
                        sender,
                        receiver,
                        state,
                        target,
                        &workspace,
                        |pane, cols, rows, _, _| {
                            let mut command = Command::new(binary);
                            command.arg("attach").arg("--socket").arg(path).args([
                                "--selector",
                                &selector,
                                "--pane",
                                pane,
                                "--cols",
                                &cols.to_string(),
                                "--rows",
                                &rows.to_string(),
                            ]);
                            command
                        },
                    )
                    .await;
                    if let Err(error) = result {
                        eprintln!("test attach: {error:#}");
                    }
                })
            },
        ),
    );
    std::fs::write(dir.join("url"), url)?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            for _ in 0..1200 {
                if dir.join("stop").exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await?;
    Ok(())
}
