use super::*;
use neko_direct::Client;
use neko_remoted_protocol::{decode32, screen::MAX_OUTPUT};
use std::{env, net::TcpListener};
use tokio::task::JoinHandle;

mod uploads;

#[test]
fn single_use_expiring_invitation_and_approval() -> Result<()> {
    let access = Access::new()?;
    let expired = Deadline(
        Instant::now().checked_sub(EXPIRY).unwrap(),
        SystemTime::now(),
    );
    *access.gate() = Gate::Invitation {
        code: [1; 32],
        deadline: expired,
    };
    assert!(access.consume(&[1; 32], [2; 32]).is_err());
    let old = decode32(&access.invite()?)?;
    let current = decode32(&access.invite()?)?;
    assert!(access.consume(&old, [2; 32]).is_err());
    access.consume(&current, [2; 32])?;
    assert!(access.consume(&current, [2; 32]).is_err());
    assert!(access.invite().is_err());
    assert!(access.decide("stale", Some(Permission::Operate)).is_err());
    let status = access.snapshot();
    let request = status["pending"]["request"].as_str().unwrap();
    assert!(status.get("invitation").is_none());
    if let Gate::Pending { deadline, .. } = &mut *access.gate() {
        *deadline = Deadline(
            Instant::now(),
            SystemTime::now().checked_sub(EXPIRY).unwrap(),
        );
    }
    assert!(access.decide(request, Some(Permission::Operate)).is_err());
    let current = decode32(&access.invite()?)?;
    access.consume(&current, [3; 32])?;
    assert!(access.decide(request, Some(Permission::Operate)).is_err());
    let status = access.snapshot();
    access.decide(status["pending"]["request"].as_str().unwrap(), None)?;
    assert!(access.snapshot().get("paired").is_none());
    Ok(())
}

struct Harness {
    access: Access,
    source: Source,
    viewer: Identity,
    binding: TerminalBinding,
    mesh: bool,
}

// Only the isolated --pty harness supplies sockets. No listen address, selector,
// command or existing Agent socket can be provided to this test.
fn mesh_pair() -> Result<(TcpStream, TcpStream)> {
    use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
    use std::{
        io::{IoSliceMut, stdin},
        mem::MaybeUninit,
    };
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut buffer = RecvAncillaryBuffer::new(&mut storage);
    let mut tag = [0];
    let result = recvmsg(
        stdin(),
        &mut [IoSliceMut::new(&mut tag)],
        &mut buffer,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    ensure!(result.bytes == 1 && tag == *b"T");
    let Some(RecvAncillaryMessage::ScmRights(mut fds)) = buffer.drain().next() else {
        anyhow::bail!("missing socket pair")
    };
    let client = TcpStream::from(fds.next().context("missing viewer")?);
    let server = TcpStream::from(fds.next().context("missing host")?);
    ensure!(
        client.local_addr()? == server.peer_addr()?
            && client.peer_addr()? == server.local_addr()?
            && client.local_addr()?.ip() != server.local_addr()?.ip()
    );
    Ok((client, server))
}

impl Harness {
    fn open(&self) -> Result<(tokio::net::TcpStream, JoinHandle<Result<()>>)> {
        let (client, server) = if self.mesh {
            mesh_pair()?
        } else {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let client = TcpStream::connect(listener.local_addr()?)?;
            (client, listener.accept()?.0)
        };
        client.set_nonblocking(true)?;
        let (access, binding, source) = (self.access.clone(), self.binding, self.source.clone());
        let task = tokio::spawn(async move { access.serve(server, binding, source).await });
        Ok((tokio::net::TcpStream::from_std(client)?, task))
    }

    async fn pair(&self) -> Result<([u8; 32], String)> {
        let code = self.access.invite()?;
        let (socket, task) = self.open()?;
        let host = Client::pair(socket, self.binding, &self.viewer, &code).await?;
        task.await??;
        let status = self.access.snapshot();
        assert_eq!(status["hostFingerprint"], fingerprint(&host));
        assert_eq!(
            status["pending"]["fingerprint"],
            fingerprint(self.viewer.public())
        );
        Ok((
            host,
            status["pending"]["request"].as_str().unwrap().to_owned(),
        ))
    }

    async fn denied(&self, host: &[u8; 32]) -> Result<()> {
        let (socket, task) = self.open()?;
        assert!(
            Client::connect(socket, self.binding, &self.viewer, host)
                .await
                .is_err()
        );
        assert!(task.await?.is_err());
        Ok(())
    }

    async fn attach(
        &self,
        host: &[u8; 32],
        permit: bool,
    ) -> Result<(Client, JoinHandle<Result<()>>)> {
        self.attach_version(host, permit, false).await
    }

    async fn attach_version(
        &self,
        host: &[u8; 32],
        permit: bool,
        files: bool,
    ) -> Result<(Client, JoinHandle<Result<()>>)> {
        let (socket, task) = self.open()?;
        let mut client = if files {
            Client::connect_files(socket, self.binding, &self.viewer, host).await?
        } else {
            Client::connect(socket, self.binding, &self.viewer, host).await?
        };
        assert!(matches!(client.recv().await?,Message::Access{operate,lease:0} if operate==permit));
        let mut next = 0;
        loop {
            let Message::Screen(frame) = client.recv().await? else {
                panic!()
            };
            assert_eq!((frame.stream, frame.sequence), (1, next));
            if next == 0 {
                assert!(matches!(frame.event, Event::Begin { cols: 96, rows: 30 }));
            }
            if matches!(frame.event, Event::Live {}) {
                break;
            }
            next += 1;
        }
        assert_eq!(self.access.snapshot()["connected"], true);
        Ok((client, task))
    }
}

async fn control(client: &mut Client, take: bool) -> Result<u64> {
    client.send(Command::Control { take }).await?;
    loop {
        if let Message::Access {
            operate: true,
            lease,
        } = client.recv().await?
        {
            assert_eq!(lease != 0, take);
            return Ok(lease);
        }
    }
}

async fn execute(client: &mut Client, lease: u64, command: &str, expected: &str) -> Result<()> {
    client
        .send(Command::Input {
            lease,
            data: encode(command.as_bytes()),
        })
        .await?;
    let mut output = vec![];
    loop {
        if let Message::Screen(Frame {
            event: Event::Output { data },
            ..
        }) = client.recv().await?
        {
            output.extend(decode(&data, MAX_OUTPUT)?);
            ensure!(output.len() < 128 * 1024);
            if String::from_utf8_lossy(&output).contains(expected) {
                return Ok(());
            }
        }
    }
}

async fn exercise(h: &Harness) -> Result<()> {
    let (host, request) = h.pair().await?;
    h.denied(&host).await?;
    h.access.decide(&request, Some(Permission::View))?;
    let (mut client, task) = h.attach(&host, false).await?;
    client.send(Command::Control { take: true }).await?;
    assert!(task.await?.is_err());
    h.access.revoke();
    let (host, request) = h.pair().await?;
    h.access.decide(&request, Some(Permission::Operate))?;
    let (mut client, task) = h.attach(&host, true).await?;
    let first = control(&mut client, true).await?;
    // The Agent selects the login shell from passwd (which may be fish).
    // Switch just this disposable PTY to POSIX syntax before checking its PID.
    execute(
        &mut client,
        first,
        "exec /bin/sh -c 'printf \"POSIX:%s:\" OK; exec /bin/sh'\r",
        "POSIX:OK:",
    )
    .await?;
    execute(
        &mut client,
        first,
        "neko_probe=$$; printf 'SIZE:%s:' \"$(stty size)\"\r",
        "SIZE:30 96:",
    )
    .await?;
    control(&mut client, false).await?;
    let second = control(&mut client, true).await?;
    assert_ne!(first, second);
    client
        .send(Command::Input {
            lease: first,
            data: encode(b"neko_probe=bad\r"),
        })
        .await?;
    assert!(task.await?.is_err());
    let (mut client, task) = h.attach(&host, true).await?;
    let lease = control(&mut client, true).await?;
    execute(
        &mut client,
        lease,
        "[ \"$neko_probe\" = \"$$\" ] && printf 'SAME:%s:' PTY\r",
        "SAME:PTY:",
    )
    .await?;
    h.access.revoke();
    task.await??;
    while client.recv().await.is_ok() {}
    h.denied(&host).await?;
    assert!(h.access.snapshot().get("paired").is_none());
    h.source.validate().await?;
    eprintln!(
        "terminal: paired, pending denied, read-only, control, PTY 96x30, stale input denied, same shell reattached, revoke & reconnect denied"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires NEKO_TEST_AGENT; optionally tests-auto/ming-terminal/run.sh --pty"]
async fn isolated_agent_pty() -> Result<()> {
    let mesh = env::var_os("NEKO_TEST_DEVICE").is_some();
    let binding = if mesh {
        TerminalBinding {
            device: env::var("NEKO_TEST_DEVICE")?
                .parse::<uuid::Uuid>()?
                .into_bytes(),
            lease: env::var("NEKO_TEST_LEASE")?
                .parse::<uuid::Uuid>()?
                .into_bytes(),
        }
    } else {
        TerminalBinding {
            device: [1; 16],
            lease: [2; 16],
        }
    };
    let (source, _guard) = super::super::source::fixture().await?;
    let h = Harness {
        access: Access::new()?,
        source,
        viewer: Identity::generate()?,
        binding,
        mesh,
    };
    timeout(Duration::from_secs(12), exercise(&h)).await?
}
