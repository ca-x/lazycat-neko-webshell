//! Opt-in two-node discovery probe for MingHub 0.3.68 and SDK 0.2.3.
use super::*;
#[path = "../../src/plugins/ming_terminal/publication.rs"]
mod publication;
use publication::{Publication, Target};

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

async fn wait_for_direct(target: SocketAddr, viewer: &mut Viewer) -> Result<Ipv4Addr> {
    let (peer, ip) = viewer.as_mut().ok_or("missing viewer")?;
    assert_ne!(target.ip(), *ip);
    let dest = target.ip().to_string();
    // Give the mesh time to replace its bootstrap route with a P2P path.
    let started = std::time::Instant::now();
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Some(row) = peer.interface().await?
                && let Some(route) = row.routes.iter().find(|r| {
                    r.ip.as_deref().and_then(|a| a.split('/').next()) == Some(dest.as_str())
                })
                && route.direct
            {
                return Result::Ok(());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .map_err(|_| "no direct route from viewer")??;
    eprintln!("viewer route direct=true, waited {:?}", started.elapsed());
    Ok(*ip)
}

async fn peer_dial(
    service: &Publication<'_>,
    current: &Target,
    target: SocketAddr,
    ip: Ipv4Addr,
) -> Result<()> {
    // The same listener must be unreachable over the underlay. The two
    // endpoints independently verify the source address on the overlay.
    let pid = env::var("PROBE_PEER_PID")?;
    let net = ["-t", &pid, "-n"];
    let interfaces = inspect_addresses(Command::new("nsenter").args(net).arg("ip"))?;
    let tun = tun_for(&interfaces, ip).ok_or("no unique /24 viewer TUN")?;
    let mut client = Command::new("nsenter")
        .args(net)
        .args([
            "python3",
            "-I",
            "-c",
            r#"
import socket, sys
port = int(sys.argv[2])
with socket.socket() as s:
    s.settimeout(2)
    if s.connect_ex(('192.0.2.1', port)) == 0:
        sys.exit('unexpected underlay listener')
with socket.socket() as s:
    s.settimeout(5)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_BINDTODEVICE, sys.argv[4].encode())
    s.bind((sys.argv[3], 0))
    s.connect((sys.argv[1], port))
    if s.getsockname()[0] != sys.argv[3] or s.recv(5, socket.MSG_WAITALL) != b'probe':
        sys.exit('invalid viewer address or data')
"#,
            &target.ip().to_string(),
            &target.port().to_string(),
            &ip.to_string(),
            tun,
        ])
        .spawn()?;
    let start = std::time::Instant::now();
    loop {
        match service.try_accept(current) {
            Ok((mut conn, source)) => {
                assert_eq!(source.ip(), ip);
                conn.set_write_timeout(Some(TIMEOUT))?;
                conn.write_all(b"probe")?;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if client.try_wait()?.is_some() || start.elapsed() > Duration::from_secs(8) {
                    let _ = client.kill();
                    let _ = client.wait();
                    return Err("no connection from viewer".into());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => return Err(e.into()),
        }
    }
    assert!(client.wait()?.success());
    Ok(())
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
    peer_dial(&share, &target, addr, source).await?;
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
