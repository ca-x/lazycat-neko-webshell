use std::time::Duration;

use crate::plugins::DesktopPlugins;
use nsh_core::element::Runtime as Surface;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(5);
const STREAM: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

async fn invoke(action: &str, args: Value) -> Result<Value, String> {
    let result = DesktopPlugins::invoke("ai-chat".into(), action.into(), args.to_string()).await?;
    Ok(serde_json::from_str(&result).unwrap())
}

async fn enable() {
    DesktopPlugins::configure(vec!["ai-chat".into(), "pomodoro".into()])
        .await
        .unwrap();
}

async fn poll(id: u64, done: bool) -> Value {
    timeout(WAIT, async {
        loop {
            let state = invoke("state", json!({"id":id})).await.unwrap();
            assert_eq!(state["id"], id);
            if state["status"] != "running" || (!done && state["text"] != "") {
                return state;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

// The production Rutis bridge and HTTP client run against an isolated local
// listener. Keep the socket open while checking partial updates and aborts.
async fn connect(action: &str, provider: &str, key: &str) -> (u64, TcpStream, String, Value) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut args = json!({
        "baseUrl":format!("http://{}/v1", listener.local_addr().unwrap()),
        "provider":provider, "apiKey":key, "model":if action=="models" {""} else {"demo"}
    });
    if action == "chat" {
        args["history"] = json!([{"user":"第一问", "assistant":"第一答"}]);
        args["input"] = json!(format!("{} token=hidden", "问题".repeat(200)));
    }
    let result = invoke(action, args).await.unwrap();
    let id = result["id"].as_u64().unwrap();
    assert_eq!(result["status"], "running");
    let (socket, headers, body) = timeout(WAIT, async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut data = vec![];
        while !data.ends_with(b"\r\n\r\n") {
            data.push(socket.read_u8().await.unwrap());
            assert!(data.len() < 8192);
        }
        let headers = String::from_utf8(data).unwrap().to_ascii_lowercase();
        let length = headers
            .lines()
            .find_map(|h| h.strip_prefix("content-length: "))
            .unwrap_or("0")
            .parse()
            .unwrap();
        let mut body = vec![0; length];
        socket.read_exact(&mut body).await.unwrap();
        (
            socket,
            headers,
            if length == 0 {
                Value::Null
            } else {
                serde_json::from_slice(&body).unwrap()
            },
        )
    })
    .await
    .unwrap();
    (id, socket, headers, body)
}

async fn reply(mut socket: TcpStream, status: &str, data: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",
        data.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
}

#[tokio::test]
async fn native_chat_streams_all_protocols_and_excludes_terminal_data() {
    let surface = Surface::default();
    let _entered = surface.enter();
    enable().await;
    for (provider, suffix, event, finish) in [
        (
            "openai",
            "chat/completions",
            r#"data: {"choices":[{"delta":{"content":"你好"}}]}"#,
            "data: [DONE]",
        ),
        (
            "openai-responses",
            "responses",
            r#"data: {"type":"response.output_text.delta","delta":"你好"}"#,
            r#"data: {"type":"response.completed"}"#,
        ),
        (
            "anthropic",
            "messages",
            "event: content_block_delta\ndata: {\"delta\":{\"type\":\"text_delta\",\"text\":\"你好\"}}",
            "event: message_stop\ndata: {}",
        ),
    ] {
        let (id, mut socket, headers, body) = connect("chat", provider, "window-only").await;
        assert!(headers.starts_with(&format!("post /v1/{suffix} http")));
        if provider == "anthropic" {
            assert!(headers.contains("x-api-key: window-only"));
            assert!(headers.contains("anthropic-version: 2023-06-01"));
            assert!(!headers.contains("authorization:"));
        } else {
            assert!(headers.contains("authorization: bearer window-only"));
            assert!(!headers.contains("x-api-key"));
        }
        assert_eq!(body["stream"], true);
        let messages = body[if provider == "openai-responses" {
            "input"
        } else {
            "messages"
        }]
        .as_array()
        .unwrap();
        assert_eq!(messages.len(), if provider == "openai" { 4 } else { 3 });
        assert_eq!(
            messages[messages.len() - 2],
            json!({"role":"assistant", "content":"第一答"})
        );
        assert!(
            messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .ends_with("[REDACTED]")
        );
        assert!(!body.to_string().contains("window-only"));
        assert!(body.get("tools").is_none());
        let data = format!("{STREAM}: keepalive\r\n\r\n{event}\r\n\r\n");
        let split = data.find('你').unwrap() + 1;
        socket.write_all(&data.as_bytes()[..split]).await.unwrap();
        sleep(Duration::from_millis(10)).await;
        socket.write_all(&data.as_bytes()[split..]).await.unwrap();
        let partial = poll(id, false).await;
        assert_eq!(partial["text"], "你好");
        assert_eq!(partial["status"], "running");
        socket
            .write_all(format!("{event}\n\n{finish}\n\n").as_bytes())
            .await
            .unwrap();
        let result = poll(id, true).await;
        assert_eq!(result["status"], "complete");
        assert_eq!(result["text"], "你好你好");
    }
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn models_test_json_fallback_and_errors_are_bounded_and_private() {
    let surface = Surface::default();
    let _entered = surface.enter();
    enable().await;
    let (id, socket, headers, _) = connect("models", "openai", "").await;
    assert!(headers.starts_with("get /v1/models http"));
    assert!(!headers.contains("authorization"));
    reply(
        socket,
        "200 OK",
        r#"{"data":[{"id":"example"},{"id":"example"},{"id":"b"}]}"#,
    )
    .await;
    assert_eq!(poll(id, true).await["models"], json!(["example", "b"]));
    let (id, socket, _, body) = connect("test", "anthropic", "").await;
    assert_eq!(body["stream"], false);
    assert_eq!(
        body["messages"],
        json!([{"role":"user", "content":"Reply with OK."}])
    );
    reply(
        socket,
        "200 OK",
        r#"{"content":[{"type":"text","text":"OK"}]}"#,
    )
    .await;
    assert_eq!(poll(id, true).await["status"], "complete");
    let (id, socket, _, _) = connect("chat", "openai-responses", "").await;
    reply(socket, "200 OK", r#"{"output_text":"JSON fallback"}"#).await;
    assert_eq!(poll(id, true).await["text"], "JSON fallback");
    for (status, data) in [
        ("401 Denied", "private"),
        (
            "302 Moved\r\nLocation: http://127.0.0.1:1/private",
            "private",
        ),
        ("200 OK", "{}"),
        (
            "200 OK",
            r#"{"error":"private","choices":[{"message":{"content":"private"}}]}"#,
        ),
    ] {
        let (id, socket, _, _) = connect("test", "openai", "private").await;
        reply(socket, status, data).await;
        let result = poll(id, true).await;
        assert_eq!(result["status"], "failed");
        assert!(!result.to_string().contains("private"));
        if status.starts_with("302") {
            assert!(result["error"].as_str().unwrap().contains("重定向"));
        }
    }
    let (id, mut socket, _, _) = connect("chat", "openai", "").await;
    socket
        .write_all(
            format!("{STREAM}data: {{\"choices\":[{{\"delta\":{{\"content\":\"part\"}}}}]}}\n\n")
                .as_bytes(),
        )
        .await
        .unwrap();
    drop(socket);
    let result = poll(id, true).await;
    assert_eq!(result["status"], "failed");
    assert_eq!(result["text"], "part");
    let (id, mut socket, _, _) = connect("chat", "openai", "").await;
    let _ = socket
        .write_all(format!("{STREAM}data: {}", "a".repeat(256 * 1024)).as_bytes())
        .await;
    assert_eq!(poll(id, true).await["status"], "failed");
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn jobs_are_nonblocking_retired_on_cancel_disable_or_shutdown_and_never_reused() {
    let surface = Surface::default();
    let _entered = surface.enter();
    let mut last = 0;
    for mode in ["cancel", "disable", "shutdown"] {
        enable().await;
        let (id, mut socket, _, _) = connect("chat", "openai", "").await;
        assert_ne!(id, last);
        assert!(invoke("cancel", json!({"id":last})).await.is_err());
        last = id;
        enable().await;
        let timer = DesktopPlugins::invoke("pomodoro".into(), "state".into(), "{}".into());
        assert!(timeout(WAIT, timer).await.unwrap().is_ok());
        assert_eq!(
            invoke("state", json!({"id":id})).await.unwrap()["status"],
            "running"
        );
        match mode {
            "cancel" => {
                invoke("cancel", json!({"id":id})).await.unwrap();
            }
            "disable" => DesktopPlugins::configure(vec!["pomodoro".into()])
                .await
                .unwrap(),
            _ => DesktopPlugins::configure(vec![]).await.unwrap(),
        }
        assert!(invoke("state", json!({"id":id})).await.is_err());
        assert!(timeout(WAIT, socket.read_u8()).await.unwrap().is_err());
    }
}

#[tokio::test]
async fn rejects_unsafe_or_oversized_requests_before_network_io() {
    let surface = Surface::default();
    let _entered = surface.enter();
    enable().await;
    let basic = json!({"baseUrl":"http://localhost/v1", "provider":"openai", "apiKey":"", "model":"demo", "input":"x"});
    for patch in [
        json!({"baseUrl":"http://example.invalid"}),
        json!({"baseUrl":"http://127.1"}),
        json!({"baseUrl":"https://example.invalid"}),
        json!({"baseUrl":"https://private@localhost"}),
        json!({"baseUrl":"file:///private"}),
        json!({"baseUrl":"http://localhost#private"}),
        json!({"baseUrl":"http://127.0.0.1/?key=private"}),
        json!({"apiKey":"private\r\nfoo: test"}),
        json!({"input":""}),
        json!({"model":""}),
        json!({"provider":"other"}),
        json!({"input":"x".repeat(16*1024+1)}),
        json!({"input":"x".repeat(96*1024)}),
        json!({"history": vec![json!({"user":"a", "assistant":"b"});7]}),
        json!({"history":[{"role":"system", "user":"a", "assistant":"b"}]}),
        json!({"ctx":"private"}),
        json!({"tools":[]}),
    ] {
        let mut input = basic.clone();
        input
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(!invoke("chat", input).await.unwrap_err().contains("private"));
    }
    assert!(invoke("exec", basic).await.is_err());
    DesktopPlugins::configure(vec![]).await.unwrap();
}
