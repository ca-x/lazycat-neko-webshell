use super::*;
use crate::plugins::DesktopPlugins;
use nsh_core::element::Runtime;

impl Slot {
    // Exercise the native result path from a real, private fixture file. This
    // method is absent in the app, including the NSH declarations.
    pub(crate) async fn fixture_choice(&self, path: &Path) -> Value {
        self.fixture_choices(vec![path.to_owned()]).await
    }
    async fn fixture_choices(&self, paths: Vec<PathBuf>) -> Value {
        let job = Arc::new(Job::new(permit().unwrap()));
        let local = {
            let mut owner = self.0.borrow_mut();
            owner.clear();
            owner.job = Some(job.clone());
            matches!(owner.target.as_ref().unwrap(), Target::Local)
        };
        choose(job, local, Ok(Some(paths))).await;
        serde_json::from_str(&self.call("state", "{}")).unwrap()
    }
}

#[tokio::test]
async fn only_the_picked_argument_can_be_inserted_once_in_this_pane_and_enable_period() {
    let surface = Runtime::default();
    let _entered = surface.enter();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("我的 a'b.txt");
    std::fs::write(&path, b"sample").unwrap();
    let local = Slot::local();
    assert!(permit().is_err());
    let enable = || DesktopPlugins::configure(vec!["file-transfer".into()]);
    enable().await.unwrap();
    let view = local.fixture_choice(&path).await;
    assert_eq!(view["phase"], "ready");
    assert_eq!(view["path"], path.to_str().unwrap());
    let action = json!({"ticket":view["ticket"],"shell":"posix"}).to_string();
    assert!(local.call("upload", &action).contains("error"));
    assert!(local.call("pick", r#"{"path":"other"}"#).contains("error"));
    assert!(
        local
            .dispatch("insert", "{}", |_| panic!())
            .contains("error")
    );
    assert!(
        Slot::local()
            .dispatch("insert", &action, |_| panic!())
            .contains("error")
    );
    let mut inserted = String::new();
    assert!(
        local
            .dispatch("insert", &action, |text| {
                inserted = text.to_owned();
                true
            })
            .contains("idle")
    );
    assert_eq!(Some(inserted), quote(path.to_str().unwrap(), "posix"));
    assert!(
        local
            .dispatch("insert", &action, |_| panic!())
            .contains("error")
    );

    let selected = local.fixture_choice(&path).await;
    let stale = json!({"ticket":selected["ticket"]}).to_string();
    DesktopPlugins::configure(vec!["pomodoro".into()])
        .await
        .unwrap();
    enable().await.unwrap();
    assert!(
        local
            .dispatch("insert", &stale, |_| panic!())
            .contains("error")
    );
    assert!(local.call("state", "{}").contains("idle"));
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn remote_review_only_displays_basename_and_cancel_never_targets_a_replacement() {
    let surface = Runtime::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hello.txt");
    std::fs::write(&path, b"sample").unwrap();
    let remote = Slot::ssh("example.invalid".into(), 0);
    let old = remote.fixture_choice(&path).await;
    assert_eq!(old["name"], "hello.txt");
    assert_eq!(old["size"], 6);
    assert_eq!(old["phase"], "selected");
    assert!(old.get("path").is_none() && old.get("quoted").is_none());
    let old = json!({"ticket":old["ticket"]}).to_string();
    assert!(remote.call("reference", &old).contains("error"));
    let next = remote.fixture_choice(&path).await;
    remote.call("cancel", &old);
    assert!(remote.call("upload", &old).contains("error"));
    assert_eq!(
        serde_json::from_str::<Value>(&remote.call("state", "{}")).unwrap(),
        next
    );
    remote.retire();
    assert!(remote.call("state", "{}").contains("error"));
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[test]
fn never_open_a_directory_link_or_oversized_file_for_upload() {
    let dir = tempfile::tempdir().unwrap();
    assert!(inspect(&[dir.path().to_owned()], false).is_err());
    let file = dir.path().join("large");
    let f = File::create(&file).unwrap();
    #[cfg(unix)]
    {
        for name in ["bad:name", " ", ".neko-remoted-v1"] {
            let invalid = dir.path().join(name);
            std::fs::write(&invalid, b"sample").unwrap();
            assert!(inspect(std::slice::from_ref(&invalid), false).is_err());
            assert!(inspect(std::slice::from_ref(&invalid), true).is_ok());
        }
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&file, &alias).unwrap();
        assert!(inspect(std::slice::from_ref(&alias), false).is_err());
    }
    f.set_len(LIMIT + 1).unwrap();
    assert!(inspect(std::slice::from_ref(&file), false).is_err());
    assert!(inspect(std::slice::from_ref(&file), true).is_ok());
}

#[tokio::test]
async fn remote_reads_require_ssh_and_a_current_directory_ticket_not_an_upload_ticket() {
    let surface = Runtime::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let local = Slot::local();
    #[cfg(target_os = "linux")]
    let direct = {
        let slot = Slot::default();
        slot.authorize(1, async_channel::bounded(1).0);
        slot
    };
    for action in [
        "browse",
        "listing",
        "useRemote",
        "download",
        "preview",
        "mkdir",
        "detail",
        "useDirectory",
    ] {
        assert!(local.call(action, "{}").contains("仅 SSH"));
        #[cfg(target_os = "linux")]
        assert!(direct.call(action, "{}").contains("仅 SSH"));
    }
    let ssh = Slot::ssh("example.invalid".into(), 0);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pending");
    std::fs::write(&file, b"pending").unwrap();
    let selected = ssh.fixture_choice(&file).await;
    let arg = json!({"ticket":selected["ticket"], "entry":"name"}).to_string();
    for action in [
        "listing",
        "useRemote",
        "download",
        "preview",
        "mkdir",
        "detail",
        "useDirectory",
    ] {
        assert!(ssh.call(action, &arg).contains("远端目录已变化"));
    }
    assert!(
        ssh.call("download", r#"{"entry":"name","path":"other"}"#)
            .contains("无效的文件操作")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&ssh.call("state", "{}")).unwrap(),
        selected
    );
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[tokio::test]
async fn multi_pick_is_atomic_ordered_and_quotes_each_argument_once() {
    let surface = Runtime::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = [dir.path().join("z '蓝图"), dir.path().join("a file")];
    for file in &files {
        std::fs::write(file, b"test").unwrap();
    }
    let slot = Slot::local();
    let review = slot.fixture_choices(files.to_vec()).await;
    assert_eq!(review["phase"], "ready");
    assert_eq!(review["paths"], json!(files));
    let expected = files
        .iter()
        .map(|p| quote(p.to_str().unwrap(), "posix").unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    let arg = json!({"ticket":review["ticket"],"shell":"posix"}).to_string();
    assert!(
        slot.dispatch("insert", &arg, |text| {
            assert_eq!(text, expected);
            true
        })
        .contains("idle")
    );
    assert!(
        slot.dispatch("insert", &arg, |_| panic!())
            .contains("error")
    );
    assert!(queue::arguments(&["x".repeat(2048), "y".repeat(2048)], "posix").is_none());
    assert!(queue::arguments(&["valid".into(), "bad%".into()], "cmd").is_none());
    assert!(inspect(&vec![files[0].clone(); MAX_FILES + 1], true).is_err());
    assert!(inspect(&[files[0].clone(), files[0].clone()], false).is_err());
    assert!(inspect(&[files[0].clone(), dir.path().to_owned()], false).is_err());
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn direct_queue_commits_one_at_a_time_and_never_reuses_a_stale_ack_or_grant() {
    use tokio::time::{Duration, timeout};
    let surface = Runtime::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let files = ["z file", "a", "b"].map(|name| {
        let path = dir.path().join(name);
        std::fs::write(&path, name.as_bytes()).unwrap();
        path
    });
    let slot = Slot::default();
    let (sender, receiver) = async_channel::bounded(4);
    slot.authorize(7, sender);
    let next = || async {
        timeout(Duration::from_secs(3), receiver.recv())
            .await
            .unwrap()
            .unwrap()
    };
    let state = || serde_json::from_str::<Value>(&slot.call("state", "{}")).unwrap();
    for outcome in ["finish", "fail", "cancel", "retire"] {
        let review = slot.fixture_choices(files.to_vec()).await;
        assert_eq!(review["items"][0]["name"], "z file");
        assert!(!review.to_string().contains(dir.path().to_str().unwrap()));
        assert!(receiver.is_empty());
        let ticket = json!({"ticket":review["ticket"]}).to_string();
        let redirected = json!({"ticket":review["ticket"], "directory":"/other"}).to_string();
        assert!(
            slot.call("upload", &redirected)
                .contains("目标目录由共享端指定")
        );
        assert!(slot.call("upload", &ticket).contains("uploading"));
        let first = next().await;
        assert_eq!(first.lease, 7);
        assert_eq!(first.bytes, b"z file");
        first.progress(6);
        assert_eq!(state()["confirmed"], 6);
        assert!(receiver.is_empty());
        assert!(slot.call("reference", &ticket).contains("error"));
        first.complete(Ok("/home/MingUploads/z file".into()));
        let second = next().await;
        assert_eq!(second.name, "a");
        first.complete(Err("late"));
        first.progress(6);
        assert_eq!(state()["index"], 1);
        assert_eq!(state()["confirmed"], 0);
        match outcome {
            "finish" => {
                second.complete(Ok("/home/MingUploads/a".into()));
                let last = next().await;
                assert_eq!(last.name, "b");
                last.complete(Ok("/home/MingUploads/b".into()));
                assert_eq!(
                    state()["quoted"],
                    "'/home/MingUploads/z file' '/home/MingUploads/a' '/home/MingUploads/b'"
                );
            }
            "fail" => {
                second.complete(Err("failed"));
                assert_eq!(state()["phase"], "error");
                assert_eq!(state()["index"], 1);
                assert!(slot.call("reference", &ticket).contains("error"));
            }
            "cancel" => {
                slot.call("cancel", &ticket);
                second.complete(Ok("/home/MingUploads/a".into()));
                assert_eq!(state()["phase"], "idle");
            }
            _ => {
                slot.retire();
                assert!(!second.active());
                second.complete(Ok("/home/MingUploads/a".into()));
                assert_eq!(state()["phase"], "error");
            }
        }
        assert!(receiver.is_empty());
    }
    DesktopPlugins::configure(vec![]).await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn only_this_listing_can_bind_a_batch_or_issue_a_directory_reference() {
    let surface = Runtime::default();
    let _entered = surface.enter();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("z"), b"z").unwrap();
    std::fs::write(root.join("a"), b"a").unwrap();
    std::fs::create_dir(root.join("sub")).unwrap();
    let Some(rows) = sftp::Listing::local_fixture(root).await else {
        return;
    };
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let pane = Slot::ssh("example.invalid".into(), 0);
    let listing = Arc::new(Job::new(permit().unwrap()));
    let directory = rows.directory.clone();
    *listing.state.lock().unwrap() = State::Listed(rows);
    pane.0.borrow_mut().browser = Some(listing.clone());
    let batch = |files: &[&str]| json!({"ticket":listing.ticket,"entries":files}).to_string();
    for bad in [&["a", "z", "z"][..], &["a", "../z"], &["sub"], &["unknown"]] {
        for action in ["useRemote", "download"] {
            assert!(pane.call(action, &batch(bad)).contains("error"));
        }
    }
    let forged = json!({"ticket":listing.ticket,"directory":"/other","entry":"z"}).to_string();
    for action in ["mkdir", "preview", "useDirectory", "download"] {
        assert!(pane.call(action, &forged).contains("error"));
    }
    for action in ["preview", "mkdir"] {
        let invalid = json!({"ticket":listing.ticket,"entry":"../z"}).to_string();
        assert!(pane.call(action, &invalid).contains("error"));
    }
    let args = batch(&["z", "a"]);
    assert!(
        Slot::ssh("example.invalid".into(), 0)
            .call("useRemote", &args)
            .contains("error")
    );
    let view: Value = serde_json::from_str(&pane.call("useRemote", &args)).unwrap();
    assert_eq!(
        view["paths"],
        json!([format!("{directory}/z"), format!("{directory}/a")])
    );
    assert!(!listing.active());
    assert!(pane.call("useRemote", &args).contains("error"));
    let second = Arc::new(Job::new(permit().unwrap()));
    *second.state.lock().unwrap() =
        State::Listed(sftp::Listing::local_fixture(root).await.unwrap());
    pane.0.borrow_mut().browser = Some(second.clone());
    let args = json!({"ticket":second.ticket}).to_string();
    let view: Value = serde_json::from_str(&pane.call("useDirectory", &args)).unwrap();
    assert_eq!(view["path"], directory);
    assert!(pane.call("useDirectory", &args).contains("error"));
    DesktopPlugins::configure(vec![]).await.unwrap();
}
