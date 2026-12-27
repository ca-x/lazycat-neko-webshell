//! Test-only SDK_WEB_EXAMPLE for the isolated MingHub sdk_web_live fixture.
//! Never accepts commands or grants access to a terminal.

#[cfg_attr(feature = "discovery", path = "discovery.rs")]
mod mode;

use minghub_sdk::{Approval, Connection, Tunnel, WebEnrollment};
use serde_json::Value;
use socket2::{Domain, Socket, Type};
use std::{
    env,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    process::Command,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Viewer = Option<(Connection, Ipv4Addr)>;
const TIMEOUT: Duration = Duration::from_secs(2);

fn devices() -> Result<Vec<Value>> {
    inspect_addresses(&mut Command::new("ip"))
}

fn inspect_addresses(ip: &mut Command) -> Result<Vec<Value>> {
    let output = ip.args(["-json", "-details", "address", "show"]).output()?;
    if !output.status.success() {
        return Err("ip address failed".into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

// Resolve by the approved address, not an assumed interface name. A second
// local owner of the same IP (even on a non-TUN interface) is ambiguous.
fn tun_for(devices: &[Value], ip: Ipv4Addr) -> Option<&str> {
    let addr = ip.to_string();
    let mut owners = devices
        .iter()
        .flat_map(|device| {
            device["addr_info"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |address| (device, address))
        })
        .filter(|(_, a)| a["family"] == "inet" && a["local"] == addr);
    let (device, address) = owners.next()?;
    if owners.next().is_some()
        || address["prefixlen"] != 24
        || device["linkinfo"]["info_kind"] != "tun"
        || device["linkinfo"]["info_data"]["type"] != "tun"
        || !device["flags"].as_array()?.iter().any(|flag| flag == "UP")
    {
        return None;
    }
    device["ifname"].as_str().filter(|name| !name.is_empty())
}

fn listener(ip: Ipv4Addr, tun: &str) -> Result<TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
    socket.bind_device(Some(tun.as_bytes()))?;
    assert_eq!(socket.device()?.as_deref(), Some(tun.as_bytes()));
    socket.bind(&SocketAddr::from((ip, 0)).into())?;
    socket.listen(1)?;
    Ok(socket.into())
}

// A self-dial in one network namespace tests the local socket lifecycle, not
// delivery through another node, NAT traversal, or platform idle eviction.
fn self_dial(service: &TcpListener) -> Result<()> {
    let mut client = TcpStream::connect_timeout(&service.local_addr()?, TIMEOUT)?;
    let (mut server, _) = service.accept()?;
    server.set_write_timeout(Some(TIMEOUT))?;
    client.set_read_timeout(Some(TIMEOUT))?;
    server.write_all(b"probe")?;
    let mut buf = [0; 5];
    client.read_exact(&mut buf)?;
    assert_eq!(&buf, b"probe");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let hub = env::var("MING_HUB")?;
    let cli = env::var_os("MING_CLI").ok_or("missing test CLI")?;
    if std::fs::read_link("/proc/self/ns/net")?.as_os_str()
        == env::var("PROBE_PARENT_NETNS")?.as_str()
    {
        return Err("probe must run in a new network namespace".into());
    }
    let initial = devices()?;
    if !hub.starts_with("http://127.0.0.1:")
        || initial.len() != mode::LINKS.len()
        || !mode::LINKS
            .iter()
            .all(|name| initial.iter().any(|d| d["ifname"] == *name))
    {
        return Err("requires the isolated test fixture".into());
    }
    let request = mode::enroll(&hub).await?;
    // Only the test parent reads this pipe. Do not print credentials.
    println!("Open {}", request.verification_uri());
    let approved = request.wait().await?;
    let saved = approved.export()?;
    let mut viewer = mode::viewer(&hub).await?;
    let mut addresses = Vec::new();
    for device in [approved, Tunnel::restore(&saved)?] {
        let mut connection = device.connect(&cli).await?;
        let ip = connection.wait_for_ip(Duration::from_secs(30)).await?;
        let status = device.status().await?;
        assert_eq!(status.status, Approval::Approved);
        assert_eq!(status.ipv4, Some(ip));
        assert_eq!(ip.octets()[..3], [10, 77, 1]);
        // The CLI may report its assigned address before the kernel has it.
        let tun = tokio::time::timeout(TIMEOUT, async {
            loop {
                if let Some(name) = tun_for(&devices()?, ip) {
                    return Result::Ok(name.to_owned());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await??;
        let service = listener(ip, &tun)?;
        let addr = service.local_addr()?;
        assert_eq!(addr.ip(), ip);
        assert!(
            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, addr.port()).into(), TIMEOUT)
                .is_err()
        );
        self_dial(&service)?;
        assert!(
            connection
                .interface()
                .await?
                .is_some_and(|row| row.running && row.id == device.id())
        );
        mode::check(&device, &mut connection, service, &mut viewer).await?;
        assert!(TcpStream::connect_timeout(&addr, TIMEOUT).is_err());
        connection.disconnect().await?;
        assert!(tun_for(&devices()?, ip).is_none());
        addresses.push(ip);
    }
    if let Some((peer, _)) = viewer {
        peer.disconnect().await?;
    }
    // The parent also checks both addresses, device and API key counts.
    for ip in addresses {
        println!("Connected: {ip}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_unique_tun_only() {
        let ip = "10.77.1.2".parse().unwrap();
        let dev = json!({"ifname":"tun0", "flags":["UP"], "addr_info":[{"family":"inet", "local":"10.77.1.2", "prefixlen":24}],
            "linkinfo":{"info_kind":"tun", "info_data":{"type":"tun"}}});
        assert_eq!(tun_for(std::slice::from_ref(&dev), ip), Some("tun0"));
        let mut second = dev.clone();
        second["ifname"] = json!("tun1");
        assert_eq!(tun_for(&[dev.clone(), second.clone()], ip), None);
        second["linkinfo"]["info_kind"] = json!("veth");
        assert_eq!(tun_for(&[dev.clone(), second], ip), None);
        assert_eq!(
            tun_for(std::slice::from_ref(&dev), "10.77.1.3".parse().unwrap()),
            None
        );
        for (field, value) in [
            ("/flags", json!([])),
            ("/addr_info/0/prefixlen", json!(16)),
            ("/addr_info/0/prefixlen", json!(null)),
            ("/linkinfo/info_kind", json!("veth")),
            ("/linkinfo/info_data/type", json!("tap")),
        ] {
            let mut changed = dev.clone();
            *changed.pointer_mut(field).unwrap() = value;
            assert_eq!(tun_for(&[changed], ip), None);
        }
    }
}
