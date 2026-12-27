//! The two sockets live on different TUNs. Only this test process holds the
//! temporary pairing. No private keys are passed to discovery, the CLI or the wire.
use super::*;
use protocol::{
    Error,
    crypto::{Channel, Identity, TerminalBinding},
};
use std::cell::Cell;

struct Pair {
    host: Identity,
    viewer: Identity,
}

// probe.rs calls check twice on its current-thread runtime. Keep the first
// pairing in memory until restore, but never reuse a Noise transport state.
thread_local! {
    static FIRST: Cell<Option<(Pair, TerminalBinding)>> = const { Cell::new(None) };
}

// Fixture-only framing. Bound both handshake and tiny encrypted test records
// before allocation; a truncated frame or timeout is never a successful denial.
fn transfer(from: &mut TcpStream, to: &mut TcpStream, bytes: &[u8]) -> Result<Vec<u8>> {
    assert!((1..=256).contains(&bytes.len()));
    from.write_all(&(bytes.len() as u16).to_be_bytes())?;
    from.write_all(bytes)?;
    let mut header = [0; 2];
    to.read_exact(&mut header)?;
    let len = u16::from_be_bytes(header);
    if !(1..=256).contains(&len) {
        return Err("invalid probe frame length".into());
    }
    let mut frame = vec![0; usize::from(len)];
    to.read_exact(&mut frame)?;
    Ok(frame)
}

fn rejected(
    (mut client, mut server): (TcpStream, TcpStream),
    pair: &Pair,
    active: TerminalBinding,
    viewer: &Identity,
    hint: TerminalBinding,
) -> Result<Error> {
    let (_, hello) = hint.initiate(viewer, pair.host.public())?;
    let received = transfer(&mut client, &mut server, &hello)?;
    let Err(reason) = active.accept(&pair.host, pair.viewer.public(), &received) else {
        return Err("unexpectedly admitted viewer".into());
    };
    drop(server);
    // Not even a handshake response, let alone a data record.
    assert_eq!(client.read(&mut [0])?, 0);
    Ok(reason)
}

fn record(
    from: &mut TcpStream,
    sender: &mut Channel,
    to: &mut TcpStream,
    receiver: &mut Channel,
    expected: &[u8],
) -> Result<()> {
    let ciphertext = transfer(from, to, &sender.encrypt(expected)?)?;
    assert_eq!(receiver.decrypt(&ciphertext)?, expected);
    Ok(())
}

pub(super) async fn check(
    device: &Tunnel,
    service: &Publication<'_>,
    target: &Target,
    addr: SocketAddr,
    source: ViewerEndpoint,
) -> Result<()> {
    let active = TerminalBinding {
        device: device.id().into_bytes(),
        lease: Uuid::parse_str(&service.id())?.into_bytes(),
    };
    let dial = || peer_dial(service, target, addr, source.ip);
    let (pair, previous) = match FIRST.take() {
        Some((pair, old)) => (pair, Some(old)),
        None => (
            Pair {
                host: Identity::generate()?,
                viewer: Identity::generate()?,
            },
            None,
        ),
    };
    // A network member knowing the current routing hint and host key is not paired.
    let stranger = Identity::generate()?;
    assert!(matches!(
        rejected(dial().await?, &pair, active, &stranger, active)?,
        Error::Handshake
    ));
    // Even valid keys and a current lease cannot redirect to another mesh node.
    let wrong_device = TerminalBinding {
        device: source.device.into_bytes(),
        ..active
    };
    assert_ne!(wrong_device.device, active.device);
    assert!(matches!(
        rejected(dial().await?, &pair, active, &pair.viewer, wrong_device)?,
        Error::Crypto(_)
    ));
    eprintln!("terminal: unpaired viewer and wrong device rejected without a reply");
    if let Some(old) = previous {
        assert_eq!(old.device, active.device);
        assert_ne!(old.lease, active.lease);
        // Same approved keys and device, new socket and hello, withdrawn lease.
        assert!(matches!(
            rejected(dial().await?, &pair, active, &pair.viewer, old)?,
            Error::Crypto(_)
        ));
        eprintln!("terminal: previous lease rejected without a reply");
    }

    let (mut client, mut server) = dial().await?;
    let (pending, hello) = active.initiate(&pair.viewer, pair.host.public())?;
    let hello = transfer(&mut client, &mut server, &hello)?;
    let (mut host, response) = active.accept(&pair.host, pair.viewer.public(), &hello)?;
    let mut viewer = pending.finish(&transfer(&mut server, &mut client, &response)?)?;
    record(&mut client, &mut viewer, &mut server, &mut host, b"probe")?;
    record(&mut server, &mut host, &mut client, &mut viewer, b"ack")?;
    eprintln!("terminal: paired Noise IK, encrypted probe and ack verified");
    if previous.is_none() {
        FIRST.set(Some((pair, active)));
    }
    Ok(())
}
