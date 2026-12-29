use neko_plugin::{InvokeRequest, PluginError, Runtime, TargetRequest};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{sleep, timeout};

async fn runtime(dir: &std::path::Path) -> Runtime {
    let entries = super::super::registrations(Some(dir), &crate::files::Gate::new()).unwrap();
    for entry in &entries {
        assert_eq!(
            entry
                .resources
                .require::<Option<neko_plugin::AsrModelDirectory>>("asr-models")
                .is_ok(),
            entry.manifest.id == "tinyasr"
        );
    }
    let runtime = Runtime::start(entries).await.unwrap();
    assert!(runtime.failures().is_empty());
    assert!(call(&runtime, "status", json!({})).await.is_err());
    runtime.configure("tinyasr", true).await.unwrap();
    runtime
}

async fn call(rt: &Runtime, operation: &str, fields: Value) -> Result<Value, PluginError> {
    let reply = rt
        .invoke(
            "tinyasr",
            InvokeRequest {
                target: TargetRequest::default(),
                operation: operation.into(),
                content_type: "application/json".into(),
                payload: serde_json::to_vec(&fields).unwrap(),
            },
        )
        .await?;
    Ok(serde_json::from_slice(&reply.payload).unwrap())
}

async fn install(rt: &Runtime, ticket: &Value, bytes: Vec<u8>) -> Result<Value, PluginError> {
    let mut target = TargetRequest::default();
    target.metadata.insert("ticket".into(), ticket.to_string());
    let reply = rt
        .invoke(
            "tinyasr",
            InvokeRequest {
                target,
                operation: "install".into(),
                content_type: "application/octet-stream".into(),
                payload: bytes,
            },
        )
        .await?;
    Ok(serde_json::from_slice(&reply.payload).unwrap())
}

async fn poll(rt: &Runtime, job: &Value) -> Value {
    let id = job["id"].as_u64().unwrap();
    timeout(Duration::from_secs(150), async {
        loop {
            let reply = call(rt, "state", json!({"id":id})).await.unwrap();
            if matches!(reply["status"].as_str(), Some("complete" | "failed")) {
                return reply;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn scope_picker_lifetime_single_use_and_untrusted_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(dir.path()).await;
    let status = call(&rt, "status", json!({})).await.unwrap();
    assert_eq!(status["models"].as_array().unwrap().len(), 38);
    assert!(status["active"].is_null());
    for (op, args) in [
        ("record", json!({})),
        ("finish", json!({"id":1})),
        ("import", json!({"path":"not-allowed"})),
        ("install", json!({})),
        (
            "download",
            json!({"modelId":"zh", "url":"http://localhost"}),
        ),
        ("download", json!({"modelId":"unknown"})),
    ] {
        assert!(call(&rt, op, args).await.is_err());
    }
    let stale = call(&rt, "import", json!({})).await.unwrap();
    rt.configure("tinyasr", false).await.unwrap();
    rt.configure("tinyasr", true).await.unwrap();
    let ticket = call(&rt, "import", json!({})).await.unwrap();
    assert!(install(&rt, &stale, vec![0]).await.is_err());
    let job = install(&rt, &ticket, vec![1, 2, 3]).await.unwrap();
    assert!(call(&rt, "cancel", json!({"id":0})).await.is_err());
    assert_eq!(poll(&rt, &job).await["error"], "invalidPack");
    assert!(install(&rt, &ticket, vec![1]).await.is_err());
    assert!(call(&rt, "state", json!({"id":job["id"]})).await.is_err());
    assert!(!dir.path().join("asr").exists());
    rt.shutdown().await.unwrap();
}

#[tokio::test]
async fn finish_racing_the_capture_deadline_does_not_lose_the_transcript() {
    use std::sync::{Arc, Mutex, mpsc};
    for phase in ["recording", "decoding"] {
        let (tx, rx) = mpsc::channel();
        drop(rx); // The device is already closed; the UI hasn't seen the last poll yet.
        let job = super::Job {
            id: 1,
            stop: Some(tx),
            phase: Arc::new(Mutex::new(phase)),
            task: tokio::spawn(async { Ok("本地文字".to_owned()) }),
        };
        while !job.task.is_finished() {
            tokio::task::yield_now().await;
        }
        let plugin = super::TinyAsr {
            directory: Arc::new(None),
            jobs: Mutex::new(super::Jobs {
                picker: None,
                current: Some(job),
            }),
        };
        let reply = plugin.control("finish", Some(1)).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&reply.payload).unwrap()["text"],
            "本地文字"
        );
        assert!(plugin.control("state", Some(1)).await.is_err());
    }
}

#[tokio::test]
#[ignore = "requires local official zh.tzf.gz, neko-tinyasr and a 16 kHz mono s16le speech fixture; no device"]
async fn real_desktop_model_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let rt = runtime(temp.path()).await;
    let dir = temp.path().join("asr/tinyasr");
    let file = std::fs::read(std::env::var_os("NEKO_TINYASR_PACKAGE").unwrap()).unwrap();
    let ticket = call(&rt, "import", json!({})).await.unwrap();
    let job = install(&rt, &ticket, file).await.unwrap();
    assert_eq!(poll(&rt, &job).await["status"], "complete");
    let lang = |language: &str| json!({"modelId":"zh","language":language});
    assert_eq!(
        call(&rt, "status", json!({})).await.unwrap()["active"],
        lang("zh-Hans")
    );
    call(&rt, "language", lang("zh-Hant")).await.unwrap();
    assert!(call(&rt, "language", lang("en")).await.is_err());
    let ticket = call(&rt, "import", json!({})).await.unwrap();
    let job = install(&rt, &ticket, vec![42]).await.unwrap();
    assert_eq!(poll(&rt, &job).await["error"], "invalidPack");
    rt.configure("tinyasr", false).await.unwrap();
    rt.configure("tinyasr", true).await.unwrap();
    assert_eq!(
        call(&rt, "status", json!({})).await.unwrap()["active"],
        lang("zh-Hant")
    );
    let raw = std::fs::read(std::env::var_os("NEKO_TINYASR_PCM").unwrap()).unwrap();
    let pcm = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| i16::from_le_bytes(pair))
        .collect();
    let text = super::model::required(&dir)
        .unwrap()
        .transcribe(&dir, pcm)
        .await
        .unwrap();
    assert!(text.contains("語音識別"), "{text}");
    let job = call(&rt, "remove", json!({})).await.unwrap();
    assert_eq!(poll(&rt, &job).await["status"], "complete");
    assert!(!dir.exists());
    rt.shutdown().await.unwrap();
}
