use super::*;
use crate::{
    agent_protocol::{binary_frame_with_sequence, program_status_frame, replay_complete_frame},
    proto::lazycat::webshell::v1::{AgentPaneState, AgentTabState},
};
use neko_remoted_protocol::{decode, screen::MAX_OUTPUT};

const SELECTOR: &str = "box@deployment";
const PANE: &str = "pane-2";
const SESSION: &str = "34caef80-7973-4b64-8ad9-79a1c321af56";

#[test]
fn only_an_explicit_lightos_workspace_pane_is_accepted() {
    assert!(check_request(SELECTOR, PANE).is_ok());
    for selector in [
        "box",
        "box@ssh",
        "client:phone@deployment",
        SESSION,
        "a@b@c",
        " box@deployment",
    ] {
        assert!(check_request(selector, PANE).is_err());
    }
    for pane in [
        "",
        "active",
        "pane-0",
        "pane-02",
        "box@deployment:pane-2",
        SESSION,
    ] {
        assert!(check_request(SELECTOR, pane).is_err());
    }
}

#[test]
fn binds_a_unique_running_server_authority_not_the_active_pane() -> Result<()> {
    let selected = AgentPaneState {
        id: Some(PANE.into()),
        session_id: Some(SESSION.into()),
        status: Some("running".into()),
        session_backend: Some("webshell".into()),
        terminal_reply_authority: Some("server".into()),
        cols: Some(96),
        rows: Some(30),
        ..Default::default()
    };
    let mut workspace = AgentWorkspaceState {
        selector: Some(SELECTOR.into()),
        tabs: vec![AgentTabState {
            active_pane_id: Some("pane-1".into()),
            panes: vec![selected.clone()],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        select(&workspace, SELECTOR, PANE)?,
        (SESSION.into(), (96, 30))
    );
    assert!(select(&workspace, "box@other", PANE).is_err());
    assert!(select(&workspace, SELECTOR, "pane-1").is_err());
    for invalid in [
        AgentPaneState {
            session_backend: Some("ssh".into()),
            ..selected.clone()
        },
        AgentPaneState {
            status: Some("exited".into()),
            ..selected.clone()
        },
        AgentPaneState {
            terminal_reply_authority: Some("client".into()),
            ..selected.clone()
        },
        AgentPaneState {
            session_id: Some(PANE.into()),
            ..selected.clone()
        },
        AgentPaneState {
            rows: Some(0),
            ..selected.clone()
        },
    ] {
        workspace.tabs[0].panes[0] = invalid;
        assert!(select(&workspace, SELECTOR, PANE).is_err());
    }
    workspace.tabs[0].panes = vec![selected.clone(), selected];
    assert!(select(&workspace, SELECTOR, PANE).is_err());
    workspace.tabs[0].panes[1].id = Some("pane-1".into());
    assert!(select(&workspace, SELECTOR, PANE).is_err());
    Ok(())
}

#[test]
fn replay_preserves_raw_bytes_and_defers_layout_and_status_until_live() -> Result<()> {
    let source = Source {
        control: Arc::default(),
        viewports: Arc::default(),
        target: Target::lightos("owner", "provider", SELECTOR, "user").unwrap(),
        pane: PANE.into(),
        session: SESSION.into(),
        local: None,
    };
    let mut screen = screen::Screen::new((96, 30));
    assert!(matches!(
        screen.pending(),
        Some(Event::Begin { cols: 96, rows: 30 })
    ));
    screen.layout((120, 36));
    let mut raw = vec![0xff; MAX_OUTPUT];
    raw.extend(b"\x1b[6n");
    let mut next = screen.consume(&source, binary_frame_with_sequence(raw.clone(), 1))?;
    let mut delivered = vec![];
    while let Some(Event::Output { data }) = next {
        delivered.extend(decode(&data, MAX_OUTPUT)?);
        next = screen.pending();
    }
    assert_eq!(delivered, raw);
    assert!(next.is_none());
    assert!(screen.consume(&source, program_status_frame(&[])).is_err());
    let wrong = replay_complete_frame("replaced", SELECTOR, PANE, 1);
    assert!(screen.consume(&source, wrong).is_err());
    let complete = replay_complete_frame(SESSION, SELECTOR, PANE, 1);
    assert!(matches!(
        screen.consume(&source, complete)?,
        Some(Event::Live {})
    ));
    assert!(matches!(
        screen.pending(),
        Some(Event::Layout {
            cols: 120,
            rows: 36
        })
    ));
    assert!(
        matches!(screen.consume(&source, program_status_frame(&[]))?, Some(Event::Programs { records }) if records.is_empty())
    );
    Ok(())
}

async fn replay(pane: &mut Attached) -> Result<Vec<u8>> {
    assert!(matches!(
        pane.next().await?,
        Event::Begin { cols: 96, rows: 30 }
    ));
    assert!(pane.control(true).is_err());
    let mut output = vec![];
    loop {
        match pane.next().await? {
            Event::Live {} => break,
            Event::Output { data } => output.extend(decode(&data, MAX_OUTPUT)?),
            _ => anyhow::bail!("unexpected event during replay"),
        }
    }
    assert!(matches!(pane.next().await?, Event::Programs { .. }));
    assert!(!pane.controls());
    Ok(output)
}

#[tokio::test]
#[ignore = "requires NEKO_TEST_AGENT pointing to a local Agent binary"]
async fn isolated_agent_pty_lifecycle() -> Result<()> {
    timeout(Duration::from_secs(20), async {
        let (source, _fixture) = fixture().await?;
        let local = source.control.connect(&source.session)?;
        let mut pane = source.attach().await?;
        replay(&mut pane).await?;
        assert!(
            source
                .control
                .is_controller(&source.session, &local.connection_id)
        );
        assert!(pane.control(true)?);
        source
            .control
            .take_control(&source.session, &local.connection_id)?;
        source
            .control
            .disconnect(&source.session, &local.connection_id)?;
        assert!(!pane.controls());
        assert!(pane.input(b"exit 1\r".to_vec()).await.is_err());
        assert!(pane.control(true)?);
        // The login shell may be fish. Build the expected marker in /bin/sh
        // so that the terminal's echo cannot satisfy the assertion.
        pane.input(
            b"exec /bin/sh -c 'printf \"GRID:%s:\" \"$(stty size)\"; exec /bin/sh'\r".to_vec(),
        )
        .await?;
        let mut output = vec![];
        while !String::from_utf8_lossy(&output).contains("GRID:30 96:") {
            if let Event::Output { data } = pane.next().await? {
                output.extend(decode(&data, MAX_OUTPUT)?);
            }
        }
        drop(pane);
        assert!(source.control.subscribe(&source.session).is_none());
        source.validate().await?;
        let mut pane = source.attach().await?;
        assert!(String::from_utf8_lossy(&replay(&mut pane).await?).contains("GRID:30 96:"));
        assert!(pane.control(true)?);
        pane.input(b"exit 23\r".to_vec()).await?;
        loop {
            if let Event::Exit { code } = pane.next().await? {
                assert_eq!(code, 23);
                break;
            }
        }
        assert!(!pane.controls());
        assert!(source.validate().await.is_err());
        Ok(())
    })
    .await?
}
