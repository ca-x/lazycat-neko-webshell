use super::*;
use crate::plugin::settings::builtin_plugins;
use std::future::pending;

fn job() -> Arc<Job> {
    Arc::new(Job::new("owner".into(), "demo@one".into(), "pane-1".into()).unwrap())
}

fn ready() -> Arc<Job> {
    let job = job();
    job.lock().phase = Phase::Ready(Instant::now() + Duration::from_secs(24));
    job
}

#[test]
fn only_scoped_actions_and_read_only_by_default() {
    for request in [
        json!({"action":"exec"}),
        json!({"action":"status", "command":"foo"}),
        json!({"action":"start", "selector":"demo@one", "pane":"pane-1", "cli":"/bin/sh"}),
        json!({"action":"start", "selector":"demo@one", "pane":"pane-1", "apiKey":"key"}),
        json!({"action":"start", "selector":"demo@one"}),
        json!({"action":"approve", "operate":true}),
        json!({"action":"approve", "request":"a", "operate":true, "files":"true"}),
        json!({"action":"approve", "request":"a", "files":true, "path":"/tmp"}),
        json!({"action":"invite", "owner":"owner"}),
    ] {
        assert!(serde_json::from_value::<Action>(request).is_err());
    }
    let approve = json!({"action":"approve", "request":"a"});
    assert!(matches!(
        serde_json::from_value(approve),
        Ok(Action::Approve {
            operate: false,
            files: false,
            ..
        })
    ));
    assert!(matches!(
        serde_json::from_value(json!({"action":"approve", "request":"a", "operate":true})),
        Ok(Action::Approve {
            operate: true,
            files: false,
            ..
        })
    ));
    assert_eq!(
        ready().view(Action::Approve {
            request: "a".into(),
            operate: false,
            files: true,
        }),
        Err("上传文件需要同时授权终端控制")
    );
}

#[test]
fn comparison_code_and_invitation_have_distinct_lifetimes() {
    let job = job();
    assert!(job.view(Action::Invite {}).is_err());
    job.lock().phase = Phase::Enrolling {
        uri: "https://hub.example/".into(),
        code: "SDK-1111-2222-3333".into(),
    };
    assert_eq!(
        job.view(Action::Status {}).unwrap(),
        json!({
            "state":"enrolling", "verificationUri":"https://hub.example/", "code":"SDK-1111-2222-3333",
            "selector":"demo@one", "pane":"pane-1",
        })
    );
    job.lock().phase = Phase::Ready(Instant::now() + Duration::from_secs(24));
    let mut invite = job.view(Action::Invite {}).unwrap();
    let code = invite
        .as_object_mut()
        .unwrap()
        .remove("invitation")
        .unwrap();
    assert_eq!(code.as_str().unwrap().len(), 43);
    let status = job.view(Action::Status {}).unwrap();
    assert_eq!(status, invite);
    assert!(status["hostFingerprint"].is_string());
    assert_eq!(status["connected"], false);
    assert!(status.get("code").is_none());
    assert!(status.get("verificationUri").is_none());
    assert!(
        job.view(Action::Approve {
            request: "stale".into(),
            operate: true,
            files: false,
        })
        .is_err()
    );
    assert_ne!(
        ready().view(Action::Status {}).unwrap()["hostFingerprint"],
        status["hostFingerprint"]
    );
}

async fn assert_aborted(job: &Job, count: usize) {
    let mut peers = std::mem::take(&mut job.lock().peers);
    assert_eq!(peers.len(), count);
    timeout(Duration::from_secs(1), async {
        while let Some(result) = peers.join_next().await {
            assert!(result.unwrap_err().is_cancelled());
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn bounded_handshakes_abort_on_revocation_or_expiry() {
    let job = ready();
    for _ in 0..5 {
        job.lock().admit(|_| pending());
    }
    assert_eq!(job.view(Action::Revoke {}).unwrap()["state"], "ready");
    assert_aborted(&job, 4).await;
    job.lock().admit(|_| pending());
    job.lock().phase = Phase::Ready(Instant::now());
    job.lock().admit(|_| pending());
    assert_eq!(job.view(Action::Status {}).unwrap()["state"], "error");
    assert!(job.view(Action::Invite {}).is_err());
    assert_aborted(&job, 1).await;
}

#[tokio::test]
async fn registration_disable_and_shutdown_do_not_resume_a_share() {
    let state = Arc::new(AppState::new_for_test(":memory:".into()));
    let mut plugins = builtin_plugins();
    let record = plugins.get_mut(ID).unwrap();
    assert!(!record.enabled);
    // Exercise the HTTP owner gate even in a non-platform test environment.
    assert_eq!(
        record.metadata.remove("requiresRuntime").as_deref(),
        Some("lightos")
    );
    *state.plugin.settings.write().unwrap() = plugins;
    let manager = &state.ming_terminal;
    let runtime = state.plugin.runtime(&state).await.unwrap();
    assert!(!manager.0.lock().await.enabled);
    assert!(state.plugin.require_enabled(ID).is_err());
    assert!(
        runtime
            .prepare_configuration(ID, HashMap::from([("cli".into(), "/bin/sh".into())]))
            .unwrap()
            .is_empty()
    );
    for shutdown in [false, true] {
        state
            .plugin
            .configure(&state, ID, true, HashMap::new())
            .await
            .unwrap();
        assert!(state.plugin.require_enabled(ID).is_ok());
        let job = ready();
        job.lock().admit(|_| pending());
        {
            let mut slot = manager.0.lock().await;
            assert!(slot.enabled && slot.share.is_none());
            slot.share = Some(Share {
                task: tokio::spawn(job.cancel.clone().cancelled_owned()),
                job: Arc::clone(&job),
            });
        }
        for marker in [false, true] {
            let mut headers = HeaderMap::new();
            if marker {
                headers.insert("x-neko-remoted-request", "1".parse().unwrap());
                headers.insert("x-hc-user-id", "owner".parse().unwrap());
            }
            let response = post(
                State(Arc::clone(&state)),
                headers,
                Ok(Json(Action::Stop {})),
            )
            .await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
            assert!(!job.cancel.is_cancelled());
        }
        if shutdown {
            state.plugin.shutdown().await.unwrap();
        } else {
            state
                .plugin
                .configure(&state, ID, false, HashMap::new())
                .await
                .unwrap();
        }
        assert!(job.cancel.is_cancelled());
        assert_aborted(&job, 1).await;
        let slot = manager.0.lock().await;
        assert!(!slot.enabled && slot.share.is_none());
    }
}
