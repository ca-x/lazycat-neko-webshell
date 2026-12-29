use super::*;
use neko_plugin::{ErrorCode, TargetRequest};
use std::fs;

fn provider(dir: &Path) -> TinyAsr {
    TinyAsr {
        directory: Arc::new(AsrModelDirectory {
            path: dir.join("tinyasr"),
        }),
        operation: Mutex::new(()),
    }
}

fn request(operation: &str, model: &str, payload: Vec<u8>) -> InvokeRequest {
    InvokeRequest {
        target: TargetRequest {
            metadata: [
                ("modelId".into(), model.into()),
                ("language".into(), "zh-Hant".into()),
            ]
            .into(),
            ..TargetRequest::default()
        },
        operation: operation.into(),
        content_type: if operation == "transcribe" {
            "audio/wav"
        } else {
            "application/octet-stream"
        }
        .into(),
        payload,
    }
}

#[tokio::test]
async fn only_explicit_known_downloads_are_allowed() {
    let temp = tempfile::tempdir().unwrap();
    let provider = provider(temp.path());
    for operation in ["download", "transcribe", "upload"] {
        let error = provider
            .invoke(request(operation, "../../unknown", vec![0; 16]))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
    }
    let _locked = provider.operation.lock().await;
    let error = provider
        .invoke(request("download", "zh", vec![]))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ResourceExhausted);
    let status = provider
        .invoke(request("status", "", vec![]))
        .await
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&status.payload).unwrap();
    assert_eq!(data["ready"], false);
    assert_eq!(
        data["models"][0]["languages"],
        json!(["zh-Hans", "zh-Hant"])
    );
    assert!(!provider.directory.path.exists());
}

#[tokio::test]
async fn local_selection_is_validated_before_use() {
    let temp = tempfile::tempdir().unwrap();
    let provider = provider(temp.path());
    let dir = &provider.directory.path;
    fs::create_dir_all(dir).unwrap();
    let model = model::pack("zh").unwrap();
    fs::File::create(dir.join("zh.tzf"))
        .unwrap()
        .set_len(model.bytes as u64)
        .unwrap();
    fs::write(
        dir.join("active.json"),
        br#"{"modelId":"zh","language":"zh-Hans"}"#,
    )
    .unwrap();
    assert!(
        model::required(dir)
            .unwrap()
            .select(dir, "zh", "en")
            .is_err()
    );
    assert!(
        model::required(dir)
            .unwrap()
            .select(dir, "ja", "ja")
            .is_err()
    );
    provider
        .invoke(request("language", "zh", vec![]))
        .await
        .unwrap();
    assert_eq!(model::required(dir).unwrap().language, "zh-Hant");
    for _ in 0..2 {
        provider
            .invoke(request("remove", "", vec![]))
            .await
            .unwrap();
    }
    assert!(!dir.exists());
}

#[tokio::test]
#[ignore = "requires official TinyASR zh.tzf.gz and a 16-bit Mandarin WAV fixture"]
async fn offline_import_and_recognition() {
    let temp = tempfile::tempdir().unwrap();
    let provider = provider(temp.path());
    let dir = &provider.directory.path;
    let mut bytes = fs::read(std::env::var_os("NEKO_TINYASR_PACKAGE").unwrap()).unwrap();
    let wav = fs::read(std::env::var_os("NEKO_TINYASR_WAV").unwrap()).unwrap();
    provider
        .invoke(request("upload", "", bytes.clone()))
        .await
        .unwrap();
    assert_eq!(model::required(dir).unwrap().language, "zh-Hans");
    provider
        .invoke(request("language", "zh", vec![]))
        .await
        .unwrap();
    bytes[200] ^= 1;
    assert!(provider.invoke(request("upload", "", bytes)).await.is_err());
    provider.configure(false.into()).await.unwrap();
    provider.configure(true.into()).await.unwrap();
    assert_eq!(model::required(dir).unwrap().language, "zh-Hant");
    let response = provider
        .invoke(request("transcribe", "", wav.clone()))
        .await
        .unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&response.payload).unwrap();
    eprintln!("Mandarin: {}", reply["text"]);
    assert!(reply["text"].as_str().unwrap().contains("語音識別"));
    let raw = fs::read(dir.join("zh.tzf")).unwrap();
    provider.invoke(request("upload", "", raw)).await.unwrap();
    assert_eq!(model::required(dir).unwrap().language, "zh-Hant");
    let mut silence = wav;
    silence[44..].fill(0);
    let response = provider
        .invoke(request("transcribe", "", silence))
        .await
        .unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&response.payload).unwrap();
    assert_eq!(reply["text"], "");
}

#[tokio::test]
#[ignore = "explicit network smoke test; downloads a pinned official TinyASR language pack"]
async fn official_download_and_install() {
    let temp = tempfile::tempdir().unwrap();
    let provider = provider(temp.path());
    provider
        .invoke(request("download", "zh", vec![]))
        .await
        .unwrap();
    assert_eq!(
        model::required(&provider.directory.path).unwrap().model_id,
        "zh"
    );
}
