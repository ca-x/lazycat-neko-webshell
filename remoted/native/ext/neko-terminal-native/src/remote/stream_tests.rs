use super::*;
use crate::remote::RemoteTerminalApi;
use crate::session::Screen;
use neko_direct::{Incoming, Server};
use neko_remoted_protocol::{
    crypto::{Identity, TerminalBinding},
    decode,
    screen::{Event, Frame},
};
use std::rc::Rc;
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};

// Exercise the real direct wire on isolated loopback sockets. Never add a
// non-TUN fallback to the application or expose a test endpoint through NSH.
async fn channel() -> (Client, Server) {
    channel_for(false).await
}

async fn channel_for(files: bool) -> (Client, Server) {
    let viewer = Identity::generate().unwrap();
    let host = Identity::generate().unwrap();
    let binding = TerminalBinding {
        device: [1; 16],
        lease: [2; 16],
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (server, _) = listener.accept().await.unwrap();
    tokio::try_join!(
        async {
            if files {
                Client::connect_files(client, binding, &viewer, host.public()).await
            } else {
                Client::connect(client, binding, &viewer, host.public()).await
            }
        },
        async {
            let socket = match (files, Incoming::read(server).await?) {
                (true, Incoming::ConnectFiles(s)) | (false, Incoming::Connect(s)) => s,
                _ => panic!("unexpected negotiation"),
            };
            Server::accept(socket, binding, &host, viewer.public()).await
        }
    )
    .unwrap()
}

fn frame(sequence: u64, event: Event) -> Message {
    Message::Screen(Frame {
        stream: 1,
        sequence,
        event,
    })
}

#[test]
fn text_cannot_inject_controls_or_bypass_the_wire_size_limit() {
    let inbox = Rc::new(Inbox::default());
    let api = inbox.api();
    inbox.transition(Phase::Control);
    for invalid in ["a\nb", "\x1b[A", "\r", "\t", "\0", "\u{9b}"] {
        assert!(!api.send_text(invalid.into()));
        assert!(!api.send_line(invalid.into()));
    }
    for invalid in ["Ctrl+Cc", "\x1b[C", "Enter\r", "neoko-terminal://", "x"] {
        assert!(!api.send_key(invalid.into()));
    }
    assert!(!api.send_text(String::new()));
    assert!(!api.send_line("é".repeat(2048)));
    assert!(!api.send_text("é".repeat(2049)));
    assert!(!inbox.has_pending());
}

async fn assert_input_burst(api: &RemoteTerminalApi, server: &mut Server) {
    // A whole burst in one UI turn. The first reply must be this text,
    // never an observer's DSR/DA response. Assert exact record boundaries.
    let text = "é".repeat(2048);
    let keys = [
        ("ArrowLeft", "\x1b[D"),
        ("ArrowUp", "\x1b[A"),
        ("ArrowUp", "\x1b[A"),
        ("ArrowDown", "\x1b[B"),
        ("ArrowRight", "\x1b[C"),
        ("Backspace", "\x7f"),
        ("Ctrl+C", "\x03"),
        ("Tab", "\t"),
        ("Escape", "\x1b"),
        ("Enter", "\r"),
        ("Home", "\x1b[H"),
        ("End", "\x1b[F"),
        ("Delete", "\x1b[3~"),
        ("Ctrl+D", "\x04"),
    ];
    let line = "橘".repeat(1365);
    assert!(api.send_text(text.clone()));
    for (key, _) in keys {
        assert!(api.send_key(key.into()));
    }
    assert!(api.send_line(line.clone()));
    for expected in std::iter::once(text.as_str())
        .chain(keys.map(|(_, bytes)| bytes))
        .chain([format!("{line}\r").as_str()])
    {
        let Command::Input { lease, data } = server.recv().await.unwrap() else {
            panic!("expected terminal input")
        };
        assert_eq!(lease, u64::MAX);
        assert_eq!(decode(&data, 4096).unwrap(), expected.as_bytes());
    }
}

#[tokio::test]
async fn actual_direct_observer_never_replies_and_only_explicit_control_can_send() {
    let (mut client, mut server) = channel().await;
    let inbox = Rc::new(Inbox::default());
    let api = inbox.api();
    let mut screen = Screen::default();
    let token = screen.subscribe(1).unwrap();
    let (tx, mut phases) = tokio::sync::mpsc::unbounded_channel();
    let panel = run(
        &mut client,
        &inbox,
        |phase| {
            inbox.transition(phase);
            tx.send(phase).unwrap();
        },
        |record| {
            let result = screen.receive(&token, record, true);
            if result == Update::Live {
                assert!(screen.vt().unwrap().has_text(80, 24, "real replay"));
            }
            result
        },
    );
    let owner = async {
        assert_eq!(phases.recv().await, Some(Phase::Replay));
        server
            .send(Message::Access {
                operate: false,
                lease: 0,
            })
            .await
            .unwrap();
        server
            .send(frame(0, Event::Begin { cols: 80, rows: 24 }))
            .await
            .unwrap();
        server
            .send(frame(
                1,
                Event::Output {
                    data: encode(b"real replay\x1b[6n\x1b[c"),
                },
            ))
            .await
            .unwrap();
        assert!(!inbox.submit(Intent::Control(true)));
        server.send(frame(2, Event::Live {})).await.unwrap();
        assert_eq!(phases.recv().await, Some(Phase::View));
        assert!(!inbox.submit(Intent::Control(true)));
        assert!(!api.send_line("no".into()));
        assert!(!api.send_text("x".into()));
        assert!(!api.send_key("ArrowUp".into()));
        server
            .send(Message::Access {
                operate: true,
                lease: 0,
            })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Available));
        assert!(!api.send_line("no".into()));
        assert!(!api.send_text("x".into()));
        assert!(!api.send_key("ArrowUp".into()));
        assert!(inbox.submit(Intent::Control(true)));
        assert_eq!(phases.recv().await, Some(Phase::Requesting));
        assert!(!api.send_line("too early".into()));
        assert!(!api.send_key("Enter".into()));
        assert!(matches!(
            server.recv().await.unwrap(),
            Command::Control { take: true }
        ));
        server
            .send(Message::Access {
                operate: true,
                lease: u64::MAX,
            })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Control));
        assert_input_burst(&api, &mut server).await;
        assert!(api.send_line("discard me".into()));
        assert!(api.send_text("and me".into()));
        assert!(api.send_key("Enter".into()));
        api.control(false);
        assert!(!api.send_line("too late".into()));
        assert!(matches!(
            server.recv().await.unwrap(),
            Command::Control { take: false }
        ));
        assert_eq!(phases.recv().await, Some(Phase::Releasing));
        server
            .send(Message::Access {
                operate: true,
                lease: 0,
            })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Available));
        server.send(frame(3, Event::Revoked {})).await.unwrap();
    };
    let (reason, ()) = timeout(Duration::from_secs(5), async { tokio::join!(panel, owner) })
        .await
        .unwrap();
    assert_eq!(reason, "revoked");
    assert!(screen.vt().is_none());
}

#[tokio::test]
async fn silence_pings_at_four_and_eight_seconds_then_stops() {
    let (mut client, mut server) = channel().await;
    tokio::time::pause();
    let inbox = Inbox::default();
    let start = Instant::now();
    let reason = run(
        &mut client,
        &inbox,
        |p| inbox.transition(p),
        |_| unreachable!(),
    )
    .await;
    assert_eq!(reason, "timeout");
    assert!((DEAD..DEAD + Duration::from_millis(10)).contains(&start.elapsed()));
    drop(client);
    tokio::time::resume();
    for _ in 0..2 {
        assert!(matches!(server.recv().await.unwrap(), Command::Ping {}));
    }
    assert!(server.recv().await.is_err());
}

#[tokio::test]
async fn no_unsolicited_or_swapped_lease_and_no_carry_over_on_regrant() {
    let mut access = Access {
        live: true,
        ..Default::default()
    };
    assert!(!access.update(false, 1));
    assert!(!access.update(true, 1));
    assert!(access.update(true, 0));
    assert!(access.command(Intent::Control(true)).is_some());
    assert!(access.update(true, 8));
    assert!(!access.update(true, 9));
    let inbox = Rc::new(Inbox::default());
    let api = inbox.api();
    inbox.transition(access.phase());
    assert!(api.send_key("Enter".into()));
    let already_dequeued = inbox.next().await;
    assert!(api.send_line("old".into()));
    assert!(api.send_key("Escape".into()));
    assert!(api.send_text("stale".into()));
    assert!(access.update(true, 0));
    inbox.transition(access.phase());
    assert!(!inbox.has_pending());
    assert!(access.command(already_dequeued).is_none());
    assert!(access.command(Intent::Control(true)).is_some());
    assert!(access.update(true, 9));
    inbox.transition(access.phase());
    assert!(api.send_line("new".into()));
    assert!(
        matches!(access.command(inbox.next().await), Some(Command::Input { lease: 9, data }) if data == encode(b"new\r"))
    );
    assert!(api.send_key("Ctrl+C".into()));
    assert!(access.update(false, 0));
    inbox.transition(access.phase());
    assert!(!inbox.has_pending());
    assert!(!api.send_key("Ctrl+C".into()));
}

#[tokio::test]
async fn file_transfer_requires_a_separate_offer_and_verified_commit_on_this_lease() {
    use crate::plugins::DesktopPlugins;
    use neko_remoted_protocol::FILE_CHUNK;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    let surface = nsh_core::element::Runtime::default();
    let _entered = surface.enter();
    DesktopPlugins::configure(vec!["file-transfer".into()])
        .await
        .unwrap();
    let (mut client, mut server) = channel_for(true).await;
    let inbox = Rc::new(Inbox::default());
    let api = inbox.api();
    let mut screen = Screen::default();
    let token = screen.subscribe(1).unwrap();
    let (tx, mut phases) = tokio::sync::mpsc::unbounded_channel();
    let panel = run(
        &mut client,
        &inbox,
        |phase| {
            inbox.transition(phase);
            tx.send(phase).unwrap();
        },
        |record| screen.receive(&token, record, true),
    );
    let owner = async {
        let state =
            || serde_json::from_str::<Value>(&api.file("state".into(), "{}".into())).unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Replay));
        server
            .send(Message::Access {
                operate: true,
                lease: 0,
            })
            .await
            .unwrap();
        server
            .send(frame(0, Event::Begin { cols: 80, rows: 24 }))
            .await
            .unwrap();
        server.send(frame(1, Event::Live {})).await.unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Available));
        api.control(true);
        assert_eq!(phases.recv().await, Some(Phase::Requesting));
        assert!(matches!(
            server.recv().await.unwrap(),
            Command::Control { take: true }
        ));
        server
            .send(Message::Access {
                operate: true,
                lease: 9,
            })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Control));
        assert_eq!(state()["phase"], "error"); // operating isn't file access
        server
            .send(Message::UploadReady { lease: 9 })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Control));
        assert!(inbox.files.offered());
        assert_eq!(state()["phase"], "idle");
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("橘 子.txt");
        let bytes = vec![0x8d; FILE_CHUNK * 34 + 1];
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let path = "/home/a/MingUploads/橘 子.txt";
        std::fs::write(&local, &bytes).unwrap();
        for number in 1..=4 {
            let review = inbox.files.fixture_choice(&local).await;
            let ticket = json!({"ticket":review["ticket"]}).to_string();
            assert_eq!(review["phase"], "selected");
            assert!(
                api.file("upload".into(), ticket.clone())
                    .contains("uploading")
            );
            let Command::UploadBegin {
                lease: 9,
                id,
                name,
                size,
                sha256,
            } = server.recv().await.unwrap()
            else {
                panic!("expected start")
            };
            assert_eq!(
                (id, name.as_str(), size, sha256.as_str()),
                (number, "橘 子.txt", bytes.len() as u64, digest.as_str())
            );
            match number {
                1 => {
                    // A dropped cancel ACK may arrive after the next start.
                    api.file("cancel".into(), ticket);
                    assert!(matches!(
                        server.recv().await.unwrap(),
                        Command::UploadCancel { lease: 9, id: 1 }
                    ));
                    assert_eq!(state()["phase"], "idle");
                }
                2 => {
                    server.send(Message::UploadFailed { id: 1 }).await.unwrap();
                    server
                        .send(Message::UploadProgress { id, offset: 1 })
                        .await
                        .unwrap();
                    assert!(matches!(
                        server.recv().await.unwrap(),
                        Command::UploadCancel { lease: 9, id: 2 }
                    ));
                    assert_eq!(state()["phase"], "error");
                }
                3 => {
                    let mut offset = 0;
                    for chunk in bytes.chunks(FILE_CHUNK) {
                        server
                            .send(Message::UploadProgress { id, offset })
                            .await
                            .unwrap();
                        let Command::UploadChunk {
                            lease: 9,
                            id: 3,
                            offset: at,
                            data,
                        } = server.recv().await.unwrap()
                        else {
                            panic!("expected chunk")
                        };
                        assert_eq!(at, offset);
                        assert_eq!(decode(&data, FILE_CHUNK).unwrap(), chunk);
                        offset += chunk.len() as u64;
                    }
                    server
                        .send(Message::UploadProgress { id, offset })
                        .await
                        .unwrap();
                    assert!(matches!(
                        server.recv().await.unwrap(),
                        Command::UploadCommit { lease: 9, id: 3 }
                    ));
                    assert_eq!(state()["confirmed"], size);
                    assert!(state().get("path").is_none());
                    server
                        .send(Message::UploadDone {
                            id,
                            path: path.into(),
                            sha256,
                        })
                        .await
                        .unwrap();
                    while state()["phase"] == "uploading" {
                        tokio::task::yield_now().await;
                    }
                    let ready: Value =
                        serde_json::from_str(&api.file("reference".into(), ticket)).unwrap();
                    assert_eq!(ready["quoted"], format!("'{path}'"));
                    // No automatic return, paste or command from the transfer.
                    assert!(api.send_text("ok".into()));
                    assert!(
                        matches!(server.recv().await.unwrap(),Command::Input{lease:9,data} if data==encode(b"ok"))
                    );
                }
                _ => {
                    server
                        .send(Message::Access {
                            operate: false,
                            lease: 0,
                        })
                        .await
                        .unwrap();
                    assert_eq!(phases.recv().await, Some(Phase::View));
                    assert!(!api.send_text("no".into()));
                    assert_eq!(state()["phase"], "error");
                    assert!(!api.file("reference".into(), ticket).contains(path));
                }
            }
        }
        api.disconnect();
    };
    let (reason, ()) = timeout(Duration::from_secs(12), async {
        tokio::join!(panel, owner)
    })
    .await
    .unwrap();
    assert_eq!(reason, "disconnected");
    DesktopPlugins::configure(vec![]).await.unwrap();
}
