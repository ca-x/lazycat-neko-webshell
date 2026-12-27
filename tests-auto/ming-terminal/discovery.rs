//! Opt-in two-node discovery probe for MingHub 0.3.68 and SDK 0.2.3.
use super::*;
#[path = "authenticated.rs"]
mod authenticated;
#[path = "pty.rs"]
mod pty;
#[path = "../../src/plugins/ming_terminal/publication.rs"]
mod publication;
use publication::{Publication, Target};
use uuid::Uuid;

pub const LINKS: &[&str] = &["lo", "probe0"];

pub async fn enroll(hub: &str) -> Result<WebEnrollment> {
    Ok(WebEnrollment::start_neko_terminal(hub, "neko-isolated-probe").await?)
}

pub async fn viewer(hub: &str) -> Result<Viewer> {
    let request = WebEnrollment::start(hub, "neko-viewer").await?;
    println!("Open {}", request.verification_uri());
    let peer = request.wait().await?;
    let cli = env::var_os("PROBE_PEER_CLI").ok_or("missing viewer CLI")?;
    let mut connection = peer.connect(&cli).await?;
    let ip = connection.wait_for_ip(Duration::from_secs(30)).await?;
    assert_eq!(ip.octets()[..3], [10, 77, 1]);
    Ok(Some((connection, ip)))
}

struct ViewerEndpoint {
    ip: Ipv4Addr,
    device: Uuid,
}

async fn wait_for_direct(target: SocketAddr, viewer: &mut Viewer) -> Result<ViewerEndpoint> {
    let (peer, ip) = viewer.as_mut().ok_or("missing viewer")?;
    assert_ne!(target.ip(), *ip);
    let dest = target.ip().to_string();
    // Give the mesh time to replace its bootstrap route with a P2P path.
    let started = std::time::Instant::now();
    let device = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(row) = peer.interface().await?
                && row.running
                && let Some(route) = row.routes.iter().find(|r| {
                    r.ip.as_deref().and_then(|a| a.split('/').next()) == Some(dest.as_str())
                })
                && route.direct
            {
                return Result::Ok(row.id);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .map_err(|_| "no direct route from viewer")??;
    eprintln!("viewer route direct=true, waited {:?}", started.elapsed());
    Ok(ViewerEndpoint { ip: *ip, device })
}

// Enter the other network namespace only on a disposable thread, never a
// runtime worker. The connected socket retains its namespace after join.
fn viewer_socket(target: SocketAddr, ip: Ipv4Addr) -> Result<TcpStream> {
    use rustix::thread::{LinkNameSpaceType, move_into_link_name_space};
    use std::{fs::File, os::fd::AsFd};

    let pid: u32 = env::var("PROBE_PEER_PID")?.parse()?;
    let namespace = File::open(format!("/proc/{pid}/ns/net"))?;
    move_into_link_name_space(namespace.as_fd(), Some(LinkNameSpaceType::Network))?;
    let interfaces = devices()?;
    let tun = tun_for(&interfaces, ip).ok_or("no unique /24 viewer TUN")?;
    let underlay = SocketAddr::from(([192, 0, 2, 1], target.port()));
    assert!(TcpStream::connect_timeout(&underlay, TIMEOUT).is_err());
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
    socket.bind_device(Some(tun.as_bytes()))?;
    assert_eq!(socket.device()?.as_deref(), Some(tun.as_bytes()));
    socket.bind(&SocketAddr::from((ip, 0)).into())?;
    socket.connect_timeout(&target.into(), Duration::from_secs(5))?;
    let client: TcpStream = socket.into();
    assert_eq!(client.local_addr()?.ip(), ip);
    assert_eq!(client.peer_addr()?, target);
    Ok(client)
}

async fn peer_dial(
    service: &Publication<'_>,
    current: &Target,
    target: SocketAddr,
    ip: Ipv4Addr,
) -> Result<(TcpStream, TcpStream)> {
    let client = std::thread::spawn(move || viewer_socket(target, ip))
        .join()
        .map_err(|_| "viewer socket thread failed")??;
    let (server, source) = tokio::time::timeout(TIMEOUT, async {
        loop {
            match service.try_accept(current) {
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                result => return result,
            }
        }
    })
    .await??;
    assert_eq!(source, client.local_addr()?);
    assert_eq!(server.local_addr()?, target);
    for stream in [&client, &server] {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.set_nodelay(true)?;
    }
    Ok((client, server))
}

fn wait_for_hub() -> Result<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    if line != "OK\n" {
        return Err("missing node-list acknowledgement".into());
    }
    Ok(())
}

fn unique_tun(ip: Ipv4Addr) -> Option<String> {
    tun_for(&devices().ok()?, ip).map(str::to_owned)
}

pub async fn check(
    device: &Tunnel,
    connection: &mut Connection,
    service: TcpListener,
    viewer: &mut Viewer,
) -> Result<()> {
    let addr = service.local_addr()?;
    let port = addr.port();
    let source = wait_for_direct(addr, viewer).await?;
    // Only the local deployment identity is synthetic. No platform ticket or
    // shell grant is involved. Test the plugin's actual publication lifecycle.
    let target = Target::lightos("test", "webshell", "same@one", "alice").unwrap();
    let other = Target::lightos("test", "webshell", "same@two", "alice").unwrap();
    let unbound = TcpListener::bind((addr.ip(), 0))?;
    assert!(
        Publication::start(device, connection, target.clone(), unbound, unique_tun)
            .await
            .is_err()
    );
    let share = Publication::start(device, connection, target.clone(), service, unique_tun).await?;
    let id = share.id();
    let share = share
        .renew(connection, Some(&target), unique_tun)
        .await?
        .ok_or("renew failed")?;
    assert_eq!(share.id(), id);
    println!("Published: {id} {port}");
    wait_for_hub()?;
    assert_eq!(
        share.try_accept(&other).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let ip = source.ip;
    authenticated::check(device, &share, &target, addr, source).await?;
    pty::check(device, &share, &target, addr, ip).await?;
    assert!(
        share
            .renew(connection, Some(&other), unique_tun)
            .await?
            .is_none()
    );
    assert!(TcpStream::connect_timeout(&addr, TIMEOUT).is_err());
    println!("Withdrawn");
    wait_for_hub()
}
