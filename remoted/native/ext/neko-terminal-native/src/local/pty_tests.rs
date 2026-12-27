use super::*;
use std::time::Duration;

fn test_shell() -> (Pty, Receiver<Output>) {
    #[cfg(unix)]
    let mut builder = CommandBuilder::new("/bin/sh");
    #[cfg(windows)]
    let mut builder = {
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.arg("/D");
        cmd.env("PROMPT", "NEKO$G");
        cmd
    };
    builder.cwd(std::env::temp_dir());
    for key in ["ENV", "BASH_ENV", "COLUMNS", "LINES"] {
        builder.env_remove(key);
    }
    Pty::start(PtySize::default(), builder).unwrap()
}

async fn receive(rx: &Receiver<Output>) -> Output {
    tokio::time::timeout(Duration::from_secs(8), rx.recv())
        .await
        .expect("PTY worker stalled")
        .expect("missing final status")
}

// portable-pty opens ConPTY with PSEUDOCONSOLE_INHERIT_CURSOR. Conhost
// can block startup (including ResizePseudoConsole) until the live terminal
// answers its cursor-position request. Use the same VT as the desktop, not
// a hard-coded response or a second responder in the PTY worker.
#[cfg(windows)]
async fn wait_for_prompt(pty: &Pty, rx: &Receiver<Output>) {
    use nsh_ghostty::{GhosttyEngine, GhosttyEvent, TerminalTheme, TerminalThemeName};
    let size = PtySize::default();
    let theme = TerminalTheme::from_name(TerminalThemeName::CatppuccinMocha, true);
    let mut vt = GhosttyEngine::new(size.cols, size.rows, 100, theme);
    let mut received = 0;
    loop {
        let Output::Bytes(bytes) = receive(rx).await else {
            panic!("cmd exited before its prompt");
        };
        received += bytes.len();
        assert!(received < 128 * 1024, "no cmd prompt");
        for event in vt.feed(&bytes) {
            if let GhosttyEvent::PtyWrite(reply) = event {
                assert!(pty.input(&reply));
            }
        }
        if vt.frame().rows_data.iter().any(|row| {
            row.runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>()
                .contains("NEKO>")
        }) {
            break;
        }
    }
}

async fn collect(rx: Receiver<Output>, expected: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        match receive(&rx).await {
            Output::Bytes(bytes) => out.extend(bytes),
            Output::Exited(code) => {
                assert_eq!(code, expected);
                return out;
            }
            _ => panic!("unexpected PTY state"),
        }
        assert!(out.len() < 128 * 1024);
    }
}

#[tokio::test]
async fn two_independent_shells_resize_input_final_output_and_exit() {
    let (a, ar) = test_shell();
    let (b, br) = test_shell();
    assert!(matches!(receive(&ar).await, Output::Started));
    assert!(matches!(receive(&br).await, Output::Started));
    #[cfg(windows)]
    {
        tokio::join!(wait_for_prompt(&a, &ar), wait_for_prompt(&b, &br));
    }
    assert!(a.resize(PtySize {
        cols: 113,
        rows: 27,
        ..PtySize::default()
    }));
    assert!(b.resize(PtySize {
        cols: 46,
        rows: 32,
        ..PtySize::default()
    }));
    assert!(!a.input(&vec![0; 1024 * 1024 + 1]));
    #[cfg(unix)]
    {
        assert!(a.input(b"stty size; printf '\\141\\142\\143\\377'; exit 7\r"));
        assert!(b.input("stty size; echo 小橘; exit 9\r".as_bytes()));
    }
    #[cfg(windows)]
    {
        assert!(a.input(b"echo alpha&exit 7\r"));
        assert!(b.input(b"echo bravo&exit 9\r"));
    }
    let left = collect(ar, 7).await;
    let right = collect(br, 9).await;
    #[cfg(unix)]
    {
        assert!(left.windows(4).any(|window| window == b"abc\xff"));
        assert!(String::from_utf8_lossy(&left).contains("27 113"));
        let text = String::from_utf8_lossy(&right);
        assert!(text.contains("小橘") && text.contains("32 46"));
        assert!(!text.contains("27 113"));
    }
    #[cfg(windows)]
    {
        let left = String::from_utf8_lossy(&left);
        let right = String::from_utf8_lossy(&right);
        assert!(left.contains("alpha") && !left.contains("bravo"));
        assert!(right.contains("bravo") && !right.contains("alpha"));
    }
    assert!(!a.input(b"after exit"));
    assert!(!b.input(b"after exit"));
}

#[tokio::test]
async fn retiring_a_tab_closes_the_session_without_waiting_for_user_input() {
    let (pty, rx) = test_shell();
    assert!(matches!(receive(&rx).await, Output::Started));
    drop(pty);
    tokio::time::timeout(Duration::from_secs(8), async {
        while rx.recv().await.is_ok() {}
    })
    .await
    .expect("shell not reaped");
}

#[tokio::test]
async fn missing_program_is_not_success_or_an_implicit_fallback() {
    let missing = std::env::temp_dir().join(".no-such-neko-test-shell-3d806d2d");
    let (_pty, events) = Pty::start(PtySize::default(), CommandBuilder::new(missing)).unwrap();
    assert!(matches!(receive(&events).await, Output::Failed));
}

#[test]
fn overload_rejects_a_whole_paste_but_preserves_the_latest_ordered_resize() {
    let mut queue = Queue::default();
    let mut size = PtySize::default();
    queue.resize(size);
    assert!(queue.push(&vec![1; MAX_INPUT_BYTES - 1]));
    assert!(!queue.push(b"ab"));
    assert!(queue.push(b"c"));
    assert!(!queue.push(b"d"));
    for n in 1..=500 {
        size.cols = n;
        queue.resize(size);
    }
    assert_eq!(queue.items.len(), 4);
    assert!(matches!(queue.pop(), Some(Command::Resize(_))));
    assert!(matches!(queue.pop(), Some(Command::Input(b)) if b.len() == MAX_INPUT_BYTES - 1));
    assert!(matches!(queue.pop(), Some(Command::Input(b)) if b == b"c"));
    assert!(matches!(queue.pop(), Some(Command::Resize(s)) if s.cols == 500));
    assert_eq!(queue.bytes, 0);
    for _ in 0..MAX_COMMANDS {
        assert!(queue.push(b"x"));
    }
    assert!(!queue.push(b"y"));
    queue.resize(size);
    assert_eq!(queue.items.len(), MAX_COMMANDS + 1);
}
