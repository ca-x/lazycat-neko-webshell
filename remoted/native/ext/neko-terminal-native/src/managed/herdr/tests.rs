//! In-process SockAPI fixtures only: never discover or start the user's Herdr.
use super::*;
use async_channel::bounded;
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    time::timeout,
};

struct Fixture {
    root: tempfile::TempDir,
    listener: UnixListener,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let socket = root.path().join("test.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        fs::set_permissions(socket, fs::Permissions::from_mode(0o600)).unwrap();
        Self { root, listener }
    }

    async fn request(&self, method: &str) -> (UnixStream, Value) {
        let (mut stream, _) = timeout(Duration::from_secs(2), self.listener.accept())
            .await
            .expect("expected RPC")
            .unwrap();
        let mut line = String::new();
        BufReader::new(&mut stream)
            .read_line(&mut line)
            .await
            .unwrap();
        let request: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(request["method"], method);
        (stream, request)
    }

    async fn reply(&self, method: &str, result: Value) -> Value {
        let (mut stream, request) = self.request(method).await;
        let response = json!({"id": request["id"], "result":result});
        stream
            .write_all(format!("{response}\n").as_bytes())
            .await
            .unwrap();
        request["params"].clone()
    }

    async fn open(&self, protocol: u64) -> Result<Server> {
        let (server, _) = tokio::join!(
            Server::open(self.root.path().join("test.sock")),
            self.reply(
                "ping",
                json!({"protocol":protocol,"capabilities":{"live_handoff":true}})
            )
        );
        server
    }

    async fn read(&self, text: &str) {
        let params = self.reply("pane.read", screen(text)).await;
        assert_eq!(
            params,
            json!({"pane_id":"w2:p1","source":"visible","format":"ansi","strip_ansi":false})
        );
    }

    async fn verify(&self) {
        let params = self.reply("pane.get", json!({"pane":key()})).await;
        assert_eq!(params, json!({"pane_id":"w2:p1"}));
    }

    async fn listed_id(&self, server: &Server) -> String {
        let (snapshot, _) = tokio::join!(
            Snapshot::load(server),
            self.reply("session.snapshot", snapshot()),
        );
        snapshot
            .unwrap()
            .sessions(server, self.root.path())
            .unwrap()
            .remove(0)
            .id
    }
}

fn key() -> Value {
    json!({"pane_id":"w2:p1","workspace_id":"w2","tab_id":"w2:t1","terminal_id":"term_2"})
}

fn snapshot() -> Value {
    json!({"snapshot":{
        "focused_pane_id":"w1:p1", "panes":[key()],
        "workspaces":[{"workspace_id":"w2","label":"hello\nworld"}],
        "layouts":[{"workspace_id":"w2","tab_id":"w2:t1","panes":[
            {"pane_id":"w2:p1","rect":{"width":111,"height":32}}
        ]}]
    }})
}

fn screen(text: &str) -> Value {
    json!({"read":{"pane_id":"w2:p1","workspace_id":"w2","tab_id":"w2:t1",
        "source":"visible","format":"ansi","text":text,"truncated":false}})
}

#[tokio::test]
async fn minimum_protocol_and_legacy_list_are_not_a_maximum() {
    let f = Fixture::new();
    assert!(f.open(13).await.is_err());
    for protocol in [14, 15, 16, 999] {
        let server = f.open(protocol).await.unwrap();
        let mut legacy = key();
        legacy.as_object_mut().unwrap().remove("terminal_id");
        legacy["scroll"] = json!({"viewport_rows":30});
        let (method, result, size) = if protocol < 16 {
            ("pane.list", json!({"panes":[legacy]}), (80, 30))
        } else {
            ("session.snapshot", snapshot(), (111, 32))
        };
        let (list, _) = tokio::join!(Snapshot::load(&server), f.reply(method, result));
        let list = list.unwrap();
        let root = f.root.path();
        let sessions = list.sessions(&server, root).unwrap();
        let row = &sessions[0];
        assert!(!row.label.contains('\n'));
        assert_ne!(
            row.id,
            list.sessions(&server, &root.join("other")).unwrap()[0].id
        );
        assert_eq!(
            list.select(&server, root, &row.id, (80, 24)).unwrap().size,
            size
        );
    }
}

#[tokio::test]
async fn stale_selection_and_rebound_socket_are_not_followed() {
    let f = Fixture::new();
    let server = f.open(22).await.unwrap();
    let root = f.root.path();
    let id = f.listed_id(&server).await;
    let mut moved = snapshot();
    moved["snapshot"]["panes"][0]["terminal_id"] = json!("term_reused");
    let (_input, rx) = bounded(1);
    let (tx, events) = bounded(2);
    let (result, _) = tokio::join!(
        attach(&server, root, Some(&id), (80, 24), &rx, &tx),
        f.reply("session.snapshot", moved),
    );
    assert!(result.is_err());
    assert!(events.is_empty());

    let socket = root.join("test.sock");
    fs::remove_file(&socket).unwrap();
    let _replacement = UnixListener::bind(socket).unwrap();
    let err = Snapshot::load(&server).await.err().unwrap();
    assert!(err.to_string().contains("endpoint changed"));
}

#[tokio::test]
async fn creation_is_unfocused_and_input_waits_for_screen_and_checks_identity() {
    let f = Fixture::new();
    let server = f.open(999).await.unwrap();
    let (input, rx) = bounded(4);
    let (tx, events) = bounded(3);
    input.send(Input::Resize(50, 10)).await.unwrap();
    input.send(Input::Data(b"hi".to_vec())).await.unwrap();
    input
        .send(Input::Data(b"do not send".to_vec()))
        .await
        .unwrap();
    let mock = async {
        let created = json!({
            "workspace":{"workspace_id":"w2"},
            "tab":{"tab_id":"w2:t1"},
            "root_pane":key()
        });
        let params = f.reply("workspace.create", created).await;
        assert_eq!(params, json!({"label":"Neko","focus":false}));
        f.reply("session.snapshot", snapshot()).await;
        f.read("first").await;
        f.verify().await;
        f.verify().await;
        assert!(matches!(events.try_recv(), Ok(Event::Created(id)) if id.len() == 64));
        assert!(matches!(events.try_recv(), Ok(Event::Grid(111, 32))));
        assert!(matches!(events.try_recv(), Ok(Event::Snapshot(data)) if data == b"first"));
        let sent = f.reply("pane.send_text", json!({"type":"ok"})).await;
        assert_eq!(sent, json!({"pane_id":"w2:p1","text":"hi"}));
        let mut replacement = key();
        replacement["terminal_id"] = json!("other");
        f.reply("pane.get", json!({"pane":replacement})).await;
    };
    let (result, _) = tokio::join!(
        attach(&server, f.root.path(), None, (80, 24), &rx, &tx),
        mock
    );
    assert!(result.unwrap_err().to_string().contains("pane changed"));
}

#[tokio::test]
async fn observe_replacements_not_duplicates_history_or_truncated_content() {
    let f = Fixture::new();
    // A legacy list has no separate layout timer to race the sequence below.
    let server = f.open(14).await.unwrap();
    let root = f.root.path();
    let panes = json!({"panes":[key()]});
    let (list, _) = tokio::join!(Snapshot::load(&server), f.reply("pane.list", panes.clone()));
    let id = &list.unwrap().sessions(&server, root).unwrap()[0].id;
    let (_input, rx) = bounded(1);
    let (tx, events) = bounded(8);
    let mock = async {
        f.reply("pane.list", panes).await;
        f.read("\x1b[31mx").await;
        f.verify().await;
        f.read("\x1b[31mx").await;
        f.read("\x1b[32mx").await;
        f.verify().await;
        f.read("").await;
        f.verify().await;
        let mut partial = screen("partial");
        partial["read"]["truncated"] = json!(true);
        f.reply("pane.read", partial).await;
    };
    let (result, _) = tokio::join!(attach(&server, root, Some(id), (80, 24), &rx, &tx), mock);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("complete visible ANSI")
    );
    assert!(matches!(events.try_recv(), Ok(Event::Grid(80, 24))));
    for expected in ["\x1b[31mx", "\x1b[32mx", ""] {
        assert!(
            matches!(events.try_recv(), Ok(Event::Snapshot(data)) if data == expected.as_bytes())
        );
    }
    assert!(events.is_empty());
}

#[tokio::test]
async fn wrong_pane_history_or_oversized_screen_never_publish_or_unlock_input() {
    let f = Fixture::new();
    let server = f.open(22).await.unwrap();
    let id = f.listed_id(&server).await;
    for (field, value) in [
        ("pane_id", json!("w1:p1")),
        ("terminal_id", json!("different")),
        ("source", json!("recent")),
        ("format", json!("plain")),
        ("text", json!("x".repeat(256 * 1024 + 1))),
    ] {
        let (input, rx) = bounded(1);
        input
            .send(Input::Data(b"must stay queued".to_vec()))
            .await
            .unwrap();
        let (tx, events) = bounded(2);
        let mut bad = screen("not ours");
        bad["read"][field] = value;
        let mock = async {
            f.reply("session.snapshot", snapshot()).await;
            f.reply("pane.read", bad).await;
        };
        let (result, _) = tokio::join!(
            attach(&server, f.root.path(), Some(&id), (80, 24), &rx, &tx),
            mock
        );
        assert!(result.is_err() && events.is_empty() && rx.len() == 1);
    }
}

#[tokio::test]
async fn dropping_attachment_mid_input_check_closes_the_only_in_flight_socket() {
    let f = Fixture::new();
    let server = f.open(22).await.unwrap();
    let id = f.listed_id(&server).await;
    let (input, rx) = bounded(1);
    input.send(Input::Data(b"cancel".to_vec())).await.unwrap();
    let (tx, _events) = bounded(2);
    let mut pending = tokio::select! {
        result = attach(&server, f.root.path(), Some(&id), (80, 24), &rx, &tx) => panic!("{result:?}"),
        stream = async {
            f.reply("session.snapshot", snapshot()).await;
            f.read("first").await;
            f.verify().await;
            f.request("pane.get").await.0
        } => stream,
    };
    let n = timeout(Duration::from_secs(1), pending.read(&mut [0]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn missing_or_unmatched_create_reply_never_retries() {
    let f = Fixture::new();
    let server = f.open(22).await.unwrap();
    for response in ["", "{\"id\":\"other\",\"result\":{}}\n"] {
        let mock = async {
            let (mut stream, _) = f.request("workspace.create").await;
            stream.write_all(response.as_bytes()).await.unwrap();
        };
        let (result, _) = tokio::join!(panes::create(&server, f.root.path()), mock);
        assert!(result.unwrap_err().to_string().contains("unconfirmed"));
    }
}

#[tokio::test]
async fn group_operations_pin_membership_and_never_accept_raw_methods_or_targets() {
    let f = Fixture::new();
    let server = f.open(222).await.unwrap();
    let root = f.root.path();
    let mut initial = snapshot();
    initial["snapshot"]["tabs"] = json!([{"workspace_id":"w2","tab_id":"w2:t1","label":"Edit"}]);
    let (list, _) = tokio::join!(
        Snapshot::load(&server),
        f.reply("session.snapshot", initial.clone())
    );
    let row = list.unwrap().sessions(&server, root).unwrap().remove(0);
    assert_eq!(
        (row.workspace.as_str(), row.tab.as_str()),
        ("w2 · helloworld", "w2:t1 · Edit")
    );
    let edit =
        |action, value| management::edit(&server, root, &row.id, &row.revision, action, value);
    let mut changed = initial.clone();
    changed["snapshot"]["panes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"workspace_id":"w2","tab_id":"w2:t1","pane_id":"w2:p2","terminal_id":"new"}));
    for (action, value, listing) in [
        ("closeWorkspace", "", changed),
        ("pane.close", "", initial.clone()),
        ("namePane", "x\n", initial.clone()),
        ("right", "w4:p1", initial.clone()),
    ] {
        let (result, _) = tokio::join!(edit(action, value), f.reply("session.snapshot", listing));
        assert!(result.is_err());
    }
    let mut other = key();
    other["terminal_id"] = json!("other");
    let (result, _) = tokio::join!(edit("closeTab", ""), async {
        f.reply("session.snapshot", initial.clone()).await;
        f.reply("pane.get", other).await;
    });
    assert!(result.is_err());
    let (result, params) = tokio::join!(edit("right", ""), async {
        f.reply("session.snapshot", initial.clone()).await;
        f.verify().await;
        f.reply("pane.split", json!({"pane":{"workspace_id":"w2","tab_id":"w2:t1","pane_id":"w2:p2","terminal_id":"new"}})).await
    });
    assert_ne!(result.unwrap(), row.id);
    assert_eq!(
        params,
        json!({"target_pane_id":"w2:p1","direction":"right","focus":false})
    );
    let (result, _) = tokio::join!(edit("closePane", ""), async {
        f.reply("session.snapshot", initial).await;
        f.verify().await;
        f.reply("pane.close", json!({})).await;
    });
    assert!(result.is_err());
}
