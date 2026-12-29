use super::*;
use std::time::Duration;
use tempfile::tempdir;
use tokio::time::timeout;

#[tokio::test]
async fn offline_discovery_and_pending_creation_survive_a_restart() -> Result<()> {
    let root = tempdir()?;
    let dir = root.path().join("hc");
    assert!(list(root.path()).await?.is_empty());
    assert!(!dir.exists());
    assert!(open(root.path(), Some("t1"), 80, 24).await.is_err());
    assert!(Journal::read(&dir)?.is_none());

    let lock = store::lock(&dir).await?;
    let mut journal = Journal::new();
    journal.terminals.push(Record::new());
    assert!(journal.write(&dir).await.is_err()); // no pinned core
    let hello = json!({"core":{"id":"ours"}});
    journal.bind_core(&hello)?;
    journal.write(&dir).await?;
    let id = journal.terminals[0].id.to_string();
    assert!(
        timeout(Duration::from_millis(50), store::lock(&dir))
            .await
            .is_err()
    );
    drop(lock);

    let sessions = list(root.path()).await?;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, id);
    let _lock = store::lock(&dir).await?;
    let mut restored = Journal::read(&dir)?.unwrap();
    assert!(
        restored
            .bind_core(&json!({"core":{"id":"another"}}))
            .is_err()
    );
    restored.bind_core(&hello)?;
    assert_eq!(restored.namespace, journal.namespace);
    assert!(restored.terminals[0].address.is_none());
    restored.terminals[0].address = Some("t1".into());
    restored.write(&dir).await?;
    let confirmed = list(root.path()).await?;
    assert_eq!(confirmed[0].id, id);
    assert_ne!(confirmed[0].label, sessions[0].label);
    std::fs::write(dir.join("sessions.json"), b"{")?;
    assert!(list(root.path()).await.is_err());
    Ok(())
}

#[test]
fn reconciliation_requires_exactly_one_local_terminal_with_both_labels() -> Result<()> {
    let ns = Journal::new().namespace;
    let mut record = Record::new();
    let terminal = json!({"labels":record.labels(ns), "name":record.name(), "address":"t1b"});
    let mut other = terminal.clone();
    other["labels"]["neko_native"] = "another".into();
    for entries in [json!([]), json!([other]), json!([terminal, terminal])] {
        assert!(record.resolve(ns, json!({"terminals":entries})).is_err());
    }
    let found = record.resolve(ns, json!({"terminals":[other, terminal]}))?;
    assert_eq!(record.verify(ns, &found)?, "t1b");
    let mut last = terminal.clone();
    last["address"] = "t6kf3jk5".into(); // upstream u32::MAX
    assert!(record.verify(ns, &last).is_ok());
    for address in ["t0", "t1a", "t6kf3jk6", "t99999999", "remote/t1", "name"] {
        let mut wrong = terminal.clone();
        wrong["address"] = address.into();
        assert!(record.verify(ns, &wrong).is_err());
    }
    other = terminal.clone();
    other["name"] = "another".into();
    assert!(record.verify(ns, &other).is_err());
    other = terminal.clone();
    other["labels"]["neko_session"] = "another".into();
    assert!(record.verify(ns, &other).is_err());
    record.address = Some("t2".into());
    assert!(record.verify(ns, &terminal).is_err());
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn state_must_not_follow_links_or_be_group_accessible() -> Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = tempdir()?;
    let dir = root.path().join("hc");
    let _lock = store::lock(&dir).await?;
    symlink(dir.join("sessions.lock"), dir.join("sessions.json"))?;
    assert!(list(root.path()).await.is_err());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750))?;
    assert!(store::lock(&dir).await.is_err());
    Ok(())
}

#[test]
fn disconnect_is_not_an_exit() {
    for reason in ["holder_lost", "server_stop", "stopped_by_restart", ""] {
        assert!(stream::exit(&json!({"reason":reason, "exit_code":0})).is_err());
    }
    assert!(stream::exit(&json!({"reason":"killed"})).is_err());
    assert!(matches!(
        stream::exit(&json!({"reason":"exited", "exit_code":7})),
        Ok(Event::Exit(7))
    ));
}

// Exercise the real framed client against the host's isolated test peer. No
// binary discovery, real core, user configuration or shell is involved.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn early_paint_and_credit_precede_user_input() -> Result<()> {
    let root = tempdir()?;
    let ns = Journal::new().namespace;
    let terminal = json!({"address":"t1", "labels":Record::new().labels(ns), "state":"running"});
    let state = json!({"core_id":"ours", "terminals":[terminal]});
    std::fs::write(root.path().join("fixture.json"), state.to_string())?;
    let mut command = tokio::process::Command::new("/usr/bin/python3");
    command
        .env_clear()
        .current_dir(root.path())
        .env("HOME", root.path())
        .env("XDG_STATE_HOME", root.path())
        .env("HC_SESSION", ns.to_string())
        .env("HC_SOCKET", root.path().join("own.sock"))
        .args([
            "-I",
            "-c",
            include_str!("../../../../../../host/src/hc/fixture.py"),
        ]);
    let mut client = Client::start(command).await?;
    let (input, rx) = async_channel::bounded(1);
    let (tx, events) = async_channel::bounded(1);
    input.send(Input::Data(b"key".to_vec())).await?;
    let serve = stream::serve(&mut client, &terminal, (91, 27), true, &rx, &tx);
    let consume = async {
        assert!(matches!(events.recv().await?, Event::Grid(91, 27)));
        assert!(
            matches!(events.recv().await?, Event::Snapshot(bytes) if bytes == b"initial\x1b[6n\r\n")
        );
        assert!(matches!(events.recv().await?, Event::Bytes(bytes) if bytes == b"echo:key"));
        drop(input);
        Ok(())
    };
    timeout(Duration::from_secs(5), async {
        tokio::try_join!(serve, consume)
    })
    .await??;
    client.close().await?;
    let log = std::fs::read_to_string(root.path().join("requests.jsonl"))?;
    let frames = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<serde_json::Result<Vec<_>>>()?;
    assert_eq!(frames[0]["method"], "terminal.attach");
    assert_eq!(
        frames[1],
        json!({"channel":1,"kind":neko_hc_client::CREDIT,"data":[13,0,0,0]})
    );
    assert_eq!(frames[2]["kind"], neko_hc_client::FOCUS);
    assert_eq!(frames[3]["data"], json!(b"key"));
    Ok(())
}
