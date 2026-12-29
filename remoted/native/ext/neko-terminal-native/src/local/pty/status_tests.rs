use super::*;

#[test]
fn late_text_and_enter_are_distinct_from_background_reports() {
    for bytes in [
        b"e".as_slice(),
        "输入".as_bytes(),
        b"\r",
        b"\x1b[13;2u",
        b"\x1b[200~paste\x1b[201~",
    ] {
        assert!(is_typing(bytes));
    }
    for bytes in [
        b"\x1b[O".as_slice(),
        b"\x1b[13;2R",
        b"\x1b[?1;2c",
        b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\",
    ] {
        assert!(!is_typing(bytes));
    }
}

#[test]
fn split_reports_publish_only_changes_to_the_highest_priority_record() {
    let (tx, rx) = async_channel::bounded(16);
    let mut status = Status::default();
    let report = b"\x1b]7501;state=blocked:kind=permission:progress=42:app=codex:title=5rWL6K+V:msg=QXBwcm92ZQ==:id=a\x1b\\";
    status.observe(b"\x1b]7501;?\x07\x1b]7501;state=unknown\x07");
    status.observe(&report[..10]);
    status.publish(&tx);
    assert!(rx.is_empty());
    status.observe(&report[10..]);
    status.publish(&tx);
    let Output::Program(Some(program)) = rx.try_recv().unwrap() else {
        panic!("expected a report");
    };
    assert_eq!(program.name, "codex");
    assert_eq!(program.status, "blocked");
    assert_eq!(program.description, "42% · 等待授权 · 测试 · Approve");

    for data in [
        report.as_slice(),
        b"\x1b]7501;state=working:id=b\x07",
        b"\x1b]7501;state=blocked:id=b\x07",
    ] {
        status.observe(data);
        status.publish(&tx);
        assert!(rx.is_empty());
    }
    status.observe(b"\x1b]7501;state=error:id=b\x07");
    status.publish(&tx);
    assert!(
        matches!(rx.try_recv(), Ok(Output::Program(Some(p))) if p.name == "Agent" && p.status == "error")
    );
    status.observe(b"\x1b]7501;state=clear:id=b\x07");
    status.publish(&tx);
    assert!(matches!(rx.try_recv(), Ok(Output::Program(Some(p))) if p == program));
    status.observe(b"\x1bc");
    status.publish(&tx);
    assert!(matches!(rx.try_recv(), Ok(Output::Program(None))));
    status.publish(&tx);
    assert!(rx.is_empty());
}

#[test]
fn only_user_input_releases_a_blocked_hook_and_native_reports_still_win() {
    let mut status = Status::default();
    let (tx, rx) = async_channel::bounded(16);
    let hook = neko_program_status::hook_report(
        "codex",
        br#"{"session_id":"test","hook_event_name":"PermissionRequest"}"#,
    )
    .unwrap();
    for input in [b"y".as_slice(), b"\x1b[13u"] {
        status.observe(&hook);
        status.publish(&tx);
        assert!(matches!(rx.try_recv(), Ok(Output::Program(Some(p))) if p.status == "blocked"));
        let reply = b"\x1b[13;3R";
        status.input(reply, 0..2);
        status.input(reply, 2..reply.len());
        status.publish(&tx);
        assert!(rx.is_empty());
        status.input(input, 0..input.len());
        status.publish(&tx);
        assert!(matches!(rx.try_recv(), Ok(Output::Program(None))));
    }

    status.observe(b"\x1b]7501;state=blocked:kind=auth:app=native\x07");
    status.publish(&tx);
    assert!(matches!(rx.try_recv(), Ok(Output::Program(Some(p))) if p.name == "native"));
    status.input(b"\x03", 0..1);
    status.observe(&hook);
    status.publish(&tx);
    assert!(rx.is_empty());
}

#[cfg(unix)]
fn script(shell: &str, args: &[&str]) -> CommandBuilder {
    let mut command = CommandBuilder::new(shell);
    command.args(args);
    command.cwd(std::env::temp_dir());
    command.env("PATH", "/usr/bin:/bin");
    for key in ["BASH_ENV", "ENV"] {
        command.env_remove(key);
    }
    command
}

#[cfg(unix)]
async fn receive(rx: &Receiver<Output>) -> Output {
    tokio::time::timeout(std::time::Duration::from_secs(8), rx.recv())
        .await
        .expect("PTY worker stalled")
        .expect("missing exit event")
}

#[cfg(unix)]
#[tokio::test]
async fn ssh_launcher_shares_pty_environment_and_passes_bytes_without_a_second_responder() {
    // Stand in for the validated client with a local fixture. Never connect.
    let mut command = script(
        "/bin/sh",
        &[
            "-c",
            r#"
        [ "$TERM:$COLORTERM:${LINES-unset}:${COLUMNS-unset}:$KEPT" = xterm-256color:truecolor:unset:unset:yes ] || exit 41
        stty -echo
        printf '\033]7501;?\007\033]7501;state=working:app=codex\007\377'
        IFS= read -r answer
        [ "$answer" = ack ] || exit 42
        printf '\033]7501;state=clear\007'
        exit 7
    "#,
        ],
    );
    for key in ["TERM", "COLORTERM", "LINES", "COLUMNS"] {
        command.env(key, "999");
    }
    command.env("KEPT", "yes");
    let (pty, rx) = Pty::launch_program(PtySize::default(), command).unwrap();
    assert!(matches!(receive(&rx).await, Output::Started));
    let mut bytes = Vec::new();
    let mut changes = Vec::new();
    loop {
        match receive(&rx).await {
            Output::Bytes(data) => bytes.extend(data),
            Output::Program(Some(program)) => {
                assert_eq!(program.name, "codex");
                changes.push(Some(program.status));
                assert!(pty.input(b"ack\r"));
            }
            Output::Program(None) => changes.push(None),
            Output::Exited(code) => {
                assert_eq!(code, 7);
                break;
            }
            _ => panic!("unexpected PTY state"),
        }
        assert!(bytes.len() < 1024);
    }
    assert_eq!(changes, [Some("working".to_owned()), None]);
    assert_eq!(
        bytes,
        b"\x1b]7501;?\x07\x1b]7501;state=working:app=codex\x07\xff\x1b]7501;state=clear\x07"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn silent_foreground_job_is_detected_then_native_reporting_wins_until_job_exit() {
    async fn next_program(rx: &Receiver<Output>) -> Option<Program> {
        let mut size = 0;
        loop {
            match receive(rx).await {
                Output::Program(program) => return program,
                Output::Bytes(data) => size += data.len(),
                _ => panic!("unexpected event while waiting for status"),
            }
            assert!(size < 1024);
        }
    }

    // Job control gives cat a foreground group of its own. Both it and the
    // shell waiting after it are silent, requiring the idle poll. The second
    // "codex" shares their UID/session/TTY but must stay invisible in back.
    let command = script(
        "/bin/bash",
        &[
            "--noprofile",
            "--norc",
            "-mc",
            r#"
        stty -echo
        /bin/bash -c 'exec -a codex /bin/sleep 10' &
        background=$!
        /bin/bash -c 'exec -a codex /bin/cat'
        IFS= read -r answer
        { kill "$background" && wait "$background"; } 2>/dev/null
        [ "$answer" = end ]
    "#,
        ],
    );
    let (pty, rx) = Pty::start(PtySize::default(), command).unwrap();
    assert!(matches!(receive(&rx).await, Output::Started));
    assert_eq!(next_program(&rx).await.unwrap().name, "codex");
    assert!(pty.input(b"\x1b]9;4;1;37\x07\r"));
    let auto = next_program(&rx).await.unwrap();
    assert_eq!(auto.status, "working");
    assert!(auto.description.contains("37%"));
    assert!(pty.input(b"\x1b]7501;state=blocked:kind=question:app=reported\x07\r"));
    let native = next_program(&rx).await.unwrap();
    assert_eq!(native.name, "reported");
    assert_eq!(native.status, "blocked");
    assert!(pty.input(b"\x04"));
    assert_eq!(next_program(&rx).await, None);
    assert!(pty.input(b"end\r"));
    assert!(matches!(receive(&rx).await, Output::Exited(0)));
}
