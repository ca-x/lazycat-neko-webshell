//! Receiver for tests-auto/ming-terminal/handoff.sh only. Never dials a host.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use neko_terminal_native::handoff::receive;
    assert_eq!(
        std::env::var("MING_NEKO_FIXTURE").as_deref(),
        Ok("isolated")
    );
    let mut args = std::env::args().skip(1);
    let uri = args.next().unwrap();
    assert!(args.next().is_none());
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
