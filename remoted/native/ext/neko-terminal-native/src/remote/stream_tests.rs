use super::*;
use crate::session::Screen;
use neko_direct::{Incoming, Server};
use neko_remoted_protocol::{
    crypto::{Identity, TerminalBinding},
    decode,
    screen::{Event, Frame},
};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};

// Exercise the real direct wire on isolated loopback sockets. Never add a
// non-TUN fallback to the application or expose a test endpoint through NSH.
async fn channel() -> (Client, Server) {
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
        Client::connect(client, binding, &viewer, host.public()),
        async {
            let Incoming::Connect(socket) = Incoming::read(server).await? else {
                panic!()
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

#[tokio::test]
async fn actual_direct_observer_never_replies_and_only_explicit_control_can_send() {
    let (mut client, mut server) = channel().await;
    let inbox = Inbox::default();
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
        assert!(!inbox.submit(Intent::Line("no".into())));
        server
            .send(Message::Access {
                operate: true,
                lease: 0,
            })
            .await
            .unwrap();
        assert_eq!(phases.recv().await, Some(Phase::Available));
        assert!(!inbox.submit(Intent::Line("no".into())));
        assert!(inbox.submit(Intent::Control(true)));
        assert_eq!(phases.recv().await, Some(Phase::Requesting));
        assert!(!inbox.submit(Intent::Line("too early".into())));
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
        assert!(!inbox.submit(Intent::Line("a\nb".into())));
        assert!(!inbox.submit(Intent::Line("é".repeat(2048))));
        let line = "橘".repeat(1365);
        assert!(inbox.submit(Intent::Line(line.clone())));
        let Command::Input { lease, data } = server.recv().await.unwrap() else {
            panic!()
        };
        assert_eq!(lease, u64::MAX);
        assert_eq!(decode(&data, 4096).unwrap(), format!("{line}\r").as_bytes());
        assert!(inbox.submit(Intent::Line("discard me".into())));
        assert!(inbox.submit(Intent::Control(false)));
        assert!(!inbox.submit(Intent::Line("too late".into())));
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
    let inbox = Inbox::default();
    inbox.transition(access.phase());
    assert!(inbox.submit(Intent::Line("old".into())));
    assert!(access.update(true, 0));
    inbox.transition(access.phase());
    assert!(access.command(Intent::Line("also stale".into())).is_none());
    assert!(access.command(Intent::Control(true)).is_some());
    assert!(access.update(true, 9));
    inbox.transition(access.phase());
    assert!(inbox.submit(Intent::Line("new".into())));
    assert!(
        matches!(access.command(inbox.next().await), Some(Command::Input { lease: 9, data }) if data == encode(b"new\r"))
    );
}
