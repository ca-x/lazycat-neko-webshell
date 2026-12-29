//! Exercise the bridge without a running backend or a real PTY.
use super::*;
use std::{
    cell::Cell,
    task::{Context, Waker},
};

#[test]
fn bridge_has_no_stream_or_command_methods() {
    let registry = crate::registry();
    let terminal = registry
        .specs()
        .into_iter()
        .find(|s| s.export == "ManagedTerminal")
        .unwrap();
    assert_eq!(
        terminal
            .props
            .iter()
            .map(|p| (p.name, p.optional))
            .collect::<Vec<_>>(),
        [
            ("backend", false),
            ("sessionId", true),
            ("selected", false),
            ("fontSize", true),
            ("palette", true)
        ]
    );
    assert_eq!(
        terminal.events.iter().map(|e| e.name).collect::<Vec<_>>(),
        [
            "grid",
            "created",
            "started",
            "exited",
            "failed",
            "fileDropped"
        ]
    );
    assert_eq!(
        terminal.methods.iter().map(|m| m.name).collect::<Vec<_>>(),
        ["sendKey", "sendLine", "sendText", "file"]
    );
    assert!(terminal.methods.iter().all(|m| m.promises()));
    let sessions = registry
        .module_specs()
        .into_iter()
        .find(|m| m.name == "managedSessions")
        .unwrap();
    let [edit, list] = &sessions.functions[..] else {
        panic!("only scoped edits and list are public")
    };
    assert_eq!(edit.name, "edit");
    assert!(edit.promises());
    assert_eq!(
        edit.params.iter().map(|p| p.0).collect::<Vec<_>>(),
        ["id", "revision", "action", "value"]
    );
    assert_eq!(list.name, "list");
    assert!(list.promises());
    assert_eq!(list.params.len(), 1);
    assert_eq!(list.params[0].0, "backend");
}

#[test]
fn only_a_new_hc_can_request_another_grid() {
    for name in ["", "HC", "shell", "herdr "] {
        assert!(Backend::parse(name).is_err());
    }
    for name in ["hc", "herdr"] {
        let backend = Backend::parse(name).unwrap();
        assert_eq!(backend.can_resize(None), name == "hc");
        assert!(!backend.can_resize(Some("")));
        assert!(!backend.can_resize(Some("existing")));
    }
    let mut m = PaintMetrics::default();
    assert_eq!(proposal(&m), Some((80, 24)));
    m.cell_width *= 2.;
    assert_eq!(proposal(&m), Some((40, 24)));
    for invalid in [0., 1., f32::INFINITY, f32::NAN] {
        m.width = invalid;
        assert_eq!(proposal(&m), None);
    }
    (m.width, m.height) = (1e6, 1e6);
    assert_eq!(proposal(&m), Some((500, 200)));
}

#[test]
fn grid_is_authoritative_and_snapshot_replaces_even_an_unfinished_escape() {
    let mut screen = Screen::default();
    for invalid in [
        Event::Bytes(vec![1]),
        Event::Snapshot(vec![]),
        Event::Grid(0, 30),
        Event::Grid(90, 201),
    ] {
        assert_eq!(screen.apply(invalid, false, |_| panic!()), Err(BAD_GRID));
    }
    let mut notices = Vec::new();
    let mut snapshot = b"new\x1b[6n".to_vec();
    let text = "猫".as_bytes();
    snapshot.push(text[0]);
    for event in [
        Event::Grid(80, 24),
        Event::Bytes(b"old\x1b]0;partial".to_vec()),
        Event::Grid(80, 24),
        Event::Snapshot(snapshot),
        Event::Bytes(text[1..].to_vec()),
        Event::Grid(93, 28),
    ] {
        assert_eq!(screen.apply(event, false, |n| notices.push(n)), Ok(None));
    }
    assert!(matches!(
        notices.as_slice(),
        [Notice::Grid(80, 24), Notice::Started, Notice::Grid(93, 28)]
    ));
    let (_, observer) = screen.0.as_mut().unwrap();
    assert!(!observer.has_text(93, 28, "old"));
    assert!(observer.has_text(93, 28, "new猫"));
    let theme = theme_patch(false, Some(r##"{"foreground":"#123456"}"##));
    assert_ne!(theme.foreground, theme_patch(false, None).foreground);
    assert_eq!(theme_patch(true, Some("bad")), theme_patch(true, None));
    let _ = observer.paint_styled(
        PaintMetrics {
            width: 250.,
            font_size: 22.,
            ..Default::default()
        },
        theme,
    );
    assert!(observer.has_text(93, 28, "new猫"));
}

#[tokio::test]
async fn drains_a_completed_run_in_order_without_answering_queries() {
    let (_keys, input) = bounded(INPUT_CAPACITY);
    let (tx, events) = bounded(OUTPUT_CAPACITY);
    let run = async move {
        tx.send(Event::Grid(80, 24)).await?;
        tx.send(Event::Snapshot(b"one\x1b[6n".to_vec())).await?;
        tx.send(Event::Bytes(b"two".to_vec())).await?;
        tx.send(Event::Exit(37)).await?;
        Ok(())
    };
    let mut screen = Screen::default();
    let result = drive(run, events, &input, |event| {
        screen.apply(event, false, |_| {})
    })
    .await;
    assert_eq!(result, Ok(37));
    assert!(screen.0.as_mut().unwrap().1.has_text(80, 24, "onetwo"));
    assert!(input.is_empty());
}

#[tokio::test]
async fn a_lost_stream_is_not_a_successful_exit_or_a_raw_backend_error() {
    for (result, expected) in [
        (Ok(()), DISCONNECTED),
        (Err(anyhow::anyhow!("private PTY data")), FAILED),
    ] {
        let (_keys, input) = bounded(INPUT_CAPACITY);
        let (tx, events) = bounded(OUTPUT_CAPACITY);
        let run = async move {
            drop(tx);
            result
        };
        assert_eq!(
            drive(run, events, &input, |_| panic!()).await,
            Err(expected)
        );
    }
}

#[test]
fn only_permitted_user_input_enters_the_bounded_queue() {
    let (keys, input) = bounded(INPUT_CAPACITY);
    let selected = Rc::new(Cell::new(false));
    let enabled = selected.clone();
    let api = input_api(Slot::local(), keys.clone(), move || enabled.get());
    assert!(!api.send_text("inactive".into()));
    selected.set(true);
    assert!(!api.send_text("\x1b[6n".into()));
    assert!(!api.send_line("a\nb".into()));
    assert!(!api.send_key("raw".into()));
    assert!(api.send_text("abc".into()));
    assert!(api.send_line("ok".into()));
    assert!(api.send_key("ArrowUp".into()));
    for bytes in [b"abc", b"ok\r", b"\x1b[A"] {
        assert!(matches!(input.try_recv(), Ok(Input::Data(data)) if data == bytes));
    }
    keys.try_send(Input::Resize(80, 24)).unwrap();
    for _ in 1..INPUT_CAPACITY {
        assert!(api.send_key("Enter".into()));
    }
    assert!(!api.send_key("Enter".into()));
    assert!(discard(&input));
    assert!(input.is_empty());
}

#[tokio::test]
async fn dropping_the_owner_synchronously_retires_pending_io_input_and_files() {
    let (keys, input) = bounded(INPUT_CAPACITY);
    let files = Slot::local();
    let api = input_api(files.clone(), keys, || true);
    let attachment = Attachment {
        input: input.clone(),
        files,
    };
    let (tx, events) = bounded(OUTPUT_CAPACITY);
    let task = async move {
        let run = async move {
            let _writer = tx;
            std::future::pending().await
        };
        drive(run, events, &attachment.input, |_| panic!()).await
    };
    let mut task = Box::pin(task);
    assert!(
        task.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    assert!(api.send_line("not yet sent".into()));
    assert_eq!(input.len(), 1);
    drop(task);
    assert!(input.is_closed() && input.is_empty());
    assert!(!api.send_key("Enter".into()));
    assert!(api.file("cancel".into(), "{}".into()).contains("\"error\""));
}
