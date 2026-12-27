//! Receiver for tests-auto/ming-terminal/handoff.sh only. Never dials a host.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use neko_terminal_native::{DesktopProtocol, handoff::receive};
    assert_eq!(
        std::env::var("MING_NEKO_FIXTURE").as_deref(),
        Ok("isolated")
    );
    let mut args = std::env::args().skip(1);
    let uri = args.next().unwrap();
    assert!(args.next().is_none());
    // Only the isolated fixture may exercise the same explicit settings actions
    // as the UI. Neither of these flags exists in the packaged client.
    if uri == "--register-fixture" || uri == "--confirm-fixture" {
        assert_eq!(std::env::var("HOME").unwrap(), "/home");
        assert_eq!(
            std::env::current_exe().unwrap().to_str(),
            Some("/home/小橘 绿色版/neko-terminal")
        );
        if uri == "--register-fixture" {
            let status = DesktopProtocol::association("register".into()).await;
            assert_eq!(status.state, "registered");
        } else {
            let status = DesktopProtocol::ming("inspect".into(), String::new())
                .await
                .unwrap();
            assert_eq!(status.path, "/home/鸣台 绿色版/ming");
            assert!(!status.trusted);
            assert!(
                DesktopProtocol::ming("confirm".into(), status.identity)
                    .await
                    .unwrap()
                    .trusted
            );
        }
        return;
    }
    let Some(target) = receive(&uri).await else {
        std::fs::File::create_new("/tmp/neko-handoff-rejected").unwrap();
        return;
    };
    assert_eq!(target.network, 2);
    assert_eq!(target.mesh, "home");
    assert_eq!(target.local_ip.to_string(), "10.77.1.2");
    assert_eq!(target.remote.to_string(), "10.77.1.3:32001");
    assert_eq!(
        target.local.to_string(),
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"
    );
    assert_eq!(
        target.node.to_string(),
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"
    );
    assert_eq!(
        target.lease.to_string(),
        "11111111-1111-4111-8111-111111111111"
    );
    assert!(receive(&uri).await.is_none());
    // Ming closes the child's stdio. Signal success without storing a URI or any device data.
    std::fs::File::create_new("/tmp/neko-handoff-passed").unwrap();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("requires the isolated Linux test namespace");
}
