use super::*;
use neko_remoted_protocol::{encode, pack};

fn send(view: &mut Screen, token: &Subscription, sequence: u64, event: Event) -> Update {
    let data = pack(&Frame {
        stream: 1,
        sequence,
        event,
    })
    .unwrap();
    view.receive(token, &data, false)
}

fn start(view: &mut Screen) -> Subscription {
    let token = view.subscribe(1).unwrap();
    assert_eq!(
        send(
            view,
            &token,
            0,
            Event::Begin {
                cols: 160,
                rows: 45
            }
        ),
        Update::Replaying
    );
    token
}

fn output(data: &[u8]) -> Event {
    Event::Output { data: encode(data) }
}

#[test]
fn replay_then_live_preserves_bytes_and_only_the_provider_can_resize() {
    let mut screen = Screen::default();
    let token = start(&mut screen);
    let bytes = "小橘".as_bytes();
    assert_eq!(
        send(&mut screen, &token, 1, output(&bytes[..4])),
        Update::Replaying
    );
    assert_eq!(send(&mut screen, &token, 2, Event::Live {}), Update::Live);
    assert_eq!(
        send(&mut screen, &token, 3, output(&bytes[4..])),
        Update::Live
    );
    assert!(screen.vt().unwrap().has_text(160, 45, "小橘"));
    assert_eq!(
        send(&mut screen, &token, 4, Event::Layout { cols: 46, rows: 32 }),
        Update::Live
    );
    assert!(screen.vt().unwrap().has_text(46, 32, "小橘"));
    assert_eq!(
        send(&mut screen, &token, 5, Event::Exit { code: 7 }),
        Update::Exited(7)
    );
    assert!(screen.vt().is_none());
    assert_eq!(send(&mut screen, &token, 6, output(b"late")), Update::Stale);
}

#[test]
fn replacing_the_connection_fences_all_late_events_even_if_stream_id_is_reused() {
    let mut screen = Screen::default();
    let old = start(&mut screen);
    send(&mut screen, &old, 1, output(b"secret\x1b["));
    let new = start(&mut screen);
    assert_eq!(screen.receive(&old, b"invalid", true), Update::Stale);
    assert_eq!(send(&mut screen, &old, 2, Event::Revoked {}), Update::Stale);
    assert!(!screen.disconnect(&old));
    send(&mut screen, &new, 1, output(b"5n"));
    assert!(screen.vt().unwrap().has_text(160, 45, "5n"));
    assert!(!screen.vt().unwrap().has_text(160, 45, "secret"));
    assert!(screen.disconnect(&new));
    assert!(screen.vt().is_none());
    assert_eq!(send(&mut screen, &new, 2, Event::Live {}), Update::Stale);
}

#[test]
fn revoke_invalid_grid_gap_duplicate_wrong_stream_or_invalid_data_retires_the_view() {
    for (seq, event, result) in [
        (2, Event::Revoked {}, Update::Revoked),
        (2, Event::Layout { cols: 0, rows: 1 }, Update::Invalid),
        (3, output(b"gap"), Update::Invalid),
        (1, output(b"duplicate"), Update::Invalid),
        (2, Event::Live {}, Update::Invalid),
        (2, Event::Begin { cols: 2, rows: 1 }, Update::Invalid),
        (2, Event::Output { data: "!".into() }, Update::Invalid),
        (2, output(&vec![0; MAX_OUTPUT + 1]), Update::Invalid),
    ] {
        let mut screen = Screen::default();
        let token = start(&mut screen);
        send(&mut screen, &token, 1, Event::Live {});
        assert_eq!(send(&mut screen, &token, seq, event), result);
        assert!(screen.vt().is_none());
        assert!(!screen.disconnect(&token));
    }
    let mut screen = Screen::default();
    let token = start(&mut screen);
    let wrong = pack(&Frame {
        stream: 2,
        sequence: 1,
        event: Event::Live {},
    })
    .unwrap();
    assert_eq!(screen.receive(&token, &wrong, false), Update::Invalid);
    assert!(screen.vt().is_none());
}
