use super::builtins::registrations;
use super::storage::{Reminder, TimerRecord};
use super::*;
use crate::plugins::DesktopPlugins;
use neko_plugin::{ErrorCode, PluginNotifications, PluginStorage};
use nsh_core::element::Runtime as Surface;
use serde_json::{Value, json};

const POMODORO: &str = "pomodoro";
const DIAGNOSTICS: &str = "terminal-diagnostics";

async fn call(plugin: &str, action: &str, args: Value) -> Value {
    let state = DesktopPlugins::invoke(plugin.into(), action.into(), args.to_string())
        .await
        .unwrap();
    serde_json::from_str(&state).unwrap()
}

#[tokio::test]
async fn desktop_switches_control_rutis_without_restarting_the_other_tool() {
    let surface = Surface::default();
    let _entered = surface.enter();
    assert!(
        DesktopPlugins::invoke(POMODORO.into(), "state".into(), "{}".into())
            .await
            .is_err()
    );
    DesktopPlugins::configure(vec![POMODORO.into()])
        .await
        .unwrap();
    assert_eq!(
        invoke(DIAGNOSTICS.into(), "state".into(), "{}".into())
            .await
            .unwrap_err()
            .code,
        ErrorCode::FailedPrecondition
    );
    let idle = call(POMODORO, "state", json!({})).await;
    assert_eq!(
        idle,
        json!({"status":"idle", "durationMinutes":25, "totalRounds":4,
                            "currentRound":0, "startedAtMs":0, "deadlineMs":0})
    );
    let start = call(
        POMODORO,
        "start",
        json!({"minutes":7,"rounds":3,"currentRound":2}),
    )
    .await;
    assert_eq!(start["status"], "running");
    assert_eq!(start["currentRound"], 2);
    assert_eq!(start["totalRounds"], 3);
    assert_eq!(
        start["deadlineMs"],
        start["startedAtMs"].as_u64().unwrap() + 420_000
    );
    DesktopPlugins::configure(vec![POMODORO.into(), DIAGNOSTICS.into()])
        .await
        .unwrap();
    assert_eq!(call(POMODORO, "state", json!({})).await, start);
    DesktopPlugins::configure(vec![DIAGNOSTICS.into()])
        .await
        .unwrap();
    assert_eq!(
        invoke(POMODORO.into(), "start".into(), r#"{"minutes":5}"#.into())
            .await
            .unwrap_err()
            .code,
        ErrorCode::FailedPrecondition
    );
    DesktopPlugins::configure(vec![POMODORO.into()])
        .await
        .unwrap();
    assert_eq!(call(POMODORO, "state", json!({})).await, idle);
    let defaults = call(POMODORO, "start", json!({"minutes":200})).await;
    assert_eq!(defaults["durationMinutes"], 180);
    assert_eq!(defaults["totalRounds"], 4);
    assert_eq!(defaults["currentRound"], 1);
    let stopped = call(POMODORO, "stop", json!({})).await;
    assert_eq!(stopped["status"], "idle");
    assert_eq!(stopped["durationMinutes"], 180);
    DesktopPlugins::configure(vec![]).await.unwrap();
    assert!(global::<RefCell<Option<Worker>>>().with_untracked(|slot| slot.borrow().is_none()));
}

#[tokio::test]
async fn diagnostics_only_returns_local_numeric_samples() {
    let surface = Surface::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec![DIAGNOSTICS.into()])
        .await
        .unwrap();
    let state = call(DIAGNOSTICS, "state", json!({})).await;
    let sampled_at = state["trace"]["sampledAtMs"].as_u64().unwrap();
    let parallelism = state["performance"]["availableParallelism"]
        .as_u64()
        .unwrap();
    assert!(sampled_at > 0);
    assert_eq!(
        state,
        json!({
            "version": 1,
            "trace": {"sampledAtMs": sampled_at},
            "performance": {"availableParallelism": parallelism},
        })
    );
    for bad in [json!({"title":"private"}), json!({"tabs":1}), json!([])] {
        let error = DesktopPlugins::invoke(DIAGNOSTICS.into(), "state".into(), bad.to_string())
            .await
            .unwrap_err();
        assert!(!error.contains("private"));
    }
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn rutis_disposes_the_scoped_timer_and_its_reminder() {
    let plugins = registrations(None, &Gate::new()).unwrap();
    let resources = |id: &str| {
        &plugins
            .iter()
            .find(|plugin| plugin.manifest.id == id)
            .unwrap()
            .resources
    };
    let timer = resources(POMODORO);
    let record = timer.require::<TimerRecord>("storage").unwrap();
    let reminder = timer.require::<Reminder>("notifications").unwrap();
    assert!(
        resources(DIAGNOSTICS)
            .require::<TimerRecord>("storage")
            .is_err()
    );
    assert!(record.store("other", b"{}").is_err());
    assert!(record.store(POMODORO, &[0; 1025]).is_err());

    let runtime = Runtime::start(plugins).await.unwrap();
    assert!(runtime.failures().is_empty());
    runtime.configure(POMODORO, true).await.unwrap();
    assert!(runtime.terminal_backend(POMODORO).await.is_none());
    let request = |action: &str| InvokeRequest {
        target: TargetRequest::default(),
        operation: action.into(),
        content_type: "application/json".into(),
        payload: b"{}".to_vec(),
    };
    let invoke = async |action| {
        let reply = runtime.invoke(POMODORO, request(action)).await.unwrap();
        serde_json::from_slice::<Value>(&reply.payload).unwrap()
    };

    // Seed an elapsed deadline instead of waiting a minute for the real clock.
    let elapsed = br#"{"status":"running","startedAtMs":1,"deadlineMs":2}"#;
    record.store(POMODORO, elapsed).unwrap();
    let completed = invoke("state").await;
    assert_eq!(completed["status"], "completed");
    assert_eq!(completed["completedAtMs"], 2);
    let id = completed["notificationId"].as_str().unwrap();
    assert!(reminder.notification(id).unwrap().is_some());
    assert_eq!(invoke("state").await, completed);
    assert_eq!(invoke("dismiss").await["status"], "idle");
    assert!(reminder.notification(id).unwrap().is_none());

    record.store(POMODORO, elapsed).unwrap();
    let completed = invoke("state").await;
    let id = completed["notificationId"].as_str().unwrap();
    runtime.shutdown().await.unwrap();
    assert!(record.load(POMODORO).unwrap().is_none());
    assert!(reminder.notification(id).unwrap().is_none());
    assert!(runtime.invoke(POMODORO, request("state")).await.is_err());
}

#[tokio::test]
async fn surfaces_do_not_share_state_and_dropping_one_releases_its_worker() {
    let outer = Surface::default();
    let _entered = outer.enter();
    DesktopPlugins::configure(vec![POMODORO.into()])
        .await
        .unwrap();
    let running = call(POMODORO, "start", json!({"minutes":25})).await;
    let task = {
        let inner = Surface::default();
        let _entered = inner.enter();
        assert!(
            invoke(POMODORO.into(), "state".into(), "{}".into())
                .await
                .is_err()
        );
        DesktopPlugins::configure(vec![POMODORO.into(), DIAGNOSTICS.into()])
            .await
            .unwrap();
        assert_eq!(call(POMODORO, "state", json!({})).await["status"], "idle");
        global::<RefCell<Option<Worker>>>()
            .with_untracked(|slot| slot.borrow().as_ref().unwrap().done.abort_handle())
    };
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while !task.is_finished() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(call(POMODORO, "state", json!({})).await, running);
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn rejects_unknown_plugins_actions_and_bad_requests_without_mutation() {
    let surface = Surface::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec![POMODORO.into(), DIAGNOSTICS.into()])
        .await
        .unwrap();
    assert_eq!(
        invoke("other".into(), "state".into(), "{}".into())
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    for invalid in [vec!["other".into()], vec![POMODORO.into(), POMODORO.into()]] {
        assert!(DesktopPlugins::configure(invalid).await.is_err());
    }
    for (plugin, action, payload) in [
        (DIAGNOSTICS, "start", "{}"),
        (POMODORO, "execute", "{}"),
        (POMODORO, "start", "{}"),
        (POMODORO, "start", r#"{"minutes":1,"path":"private"}"#),
        (POMODORO, "start", r#"{"minutes":"1"}"#),
        (POMODORO, "state", "{"),
        (POMODORO, "stop", "null"),
    ] {
        let error = invoke(plugin.into(), action.into(), payload.into())
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
    }
    assert_eq!(
        invoke(POMODORO.into(), "start".into(), " ".repeat(MAX_PAYLOAD + 1))
            .await
            .unwrap_err()
            .code,
        ErrorCode::ResourceExhausted
    );
    assert_eq!(call(POMODORO, "state", json!({})).await["status"], "idle");
    DesktopPlugins::configure(vec![]).await.unwrap();
}
