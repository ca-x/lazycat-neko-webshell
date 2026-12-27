//! Explicit opt-in only. Pass connected sockets, not keys or a shell endpoint,
//! to an isolated provider test. Both TCP endpoints retain their original netns.
use super::*;
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::{
    io::IoSlice,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixDatagram,
    },
};

pub(super) async fn check(
    device: &Tunnel,
    share: &Publication<'_>,
    target: &Target,
    addr: SocketAddr,
    ip: Ipv4Addr,
) -> Result<()> {
    if env::var("PROBE_ISOLATED_PTY").as_deref() != Ok("1") {
        return Ok(());
    }
    let (tx, rx) = UnixDatagram::pair()?;
    rx.set_read_timeout(Some(TIMEOUT))?;
    // Each pairing, attachment or rejection gets a fresh, published TCP connection.
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    for _ in 0..7 {
        let (viewer, host) = peer_dial(share, target, addr, ip).await?;
        let fds = [viewer.as_fd(), host.as_fd()];
        let mut control = SendAncillaryBuffer::new(&mut storage);
        assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
        assert_eq!(
            sendmsg(&tx, &[IoSlice::new(b"T")], &mut control, SendFlags::empty())?,
            1
        );
    }
    let result = Command::new(env::var_os("NEKO_TEST_PROVIDER").ok_or("missing test provider")?)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env(
            "NEKO_TEST_AGENT",
            env::var_os("NEKO_TEST_AGENT").ok_or("missing test agent")?,
        )
        .env("NEKO_TEST_DEVICE", device.id().to_string())
        .env("NEKO_TEST_LEASE", share.id())
        .args([
            "--exact",
            "plugins::ming_terminal::peer::tests::isolated_agent_pty",
            "--ignored",
            "--nocapture",
        ])
        .stdin(OwnedFd::from(rx))
        .output()?;
    eprint!("{}", String::from_utf8_lossy(&result.stderr));
    if !result.status.success() || !String::from_utf8_lossy(&result.stdout).contains("1 passed;") {
        return Err("isolated agent PTY failed or was not run".into());
    }
    Ok(())
}
