//! Linux half of Ming's one-shot handoff. Not registered with the desktop or
//! exposed to TSX. It cannot dial a host, pair a device, or access a terminal.
use nix::{ifaddrs::getifaddrs, net::if_::InterfaceFlags, unistd::geteuid};
use serde::Deserialize;
use std::{
    fs,
    net::{Ipv4Addr, SocketAddrV4},
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, SystemTime},
};
use tokio::{io::AsyncReadExt, net::UnixStream, time::timeout};
use uuid::{Uuid, Variant};

const LIMIT: usize = 2048;
const WINDOW: Duration = Duration::from_secs(10);

/// Untrusted, transient routing information, never an authorization or pairing
/// identity. The transport must recheck the TUN and verify the target peer,
/// current publication and grants independently, even for an existing pairing.
#[must_use]
pub struct RoutingHint {
    pub network: u32,
    pub mesh: String,
    pub local: Uuid,
    pub local_ip: Ipv4Addr,
    pub node: Uuid,
    pub remote: SocketAddrV4,
    pub lease: Uuid,
}

fn v4(raw: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(raw).ok()?;
    (id.get_version_num() == 4 && id.get_variant() == Variant::RFC4122 && id.to_string() == raw)
        .then_some(id)
}

fn request(uri: &str) -> Option<Uuid> {
    // No URL normalization, query, fragment, encoded characters or arbitrary socket paths.
    v4(uri.strip_prefix("neoko-terminal://open/v1/")?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Message {
    protocol: String,
    request: String,
    network: String,
    mesh: String,
    local: String,
    local_ip: String,
    node: String,
    ip: String,
    port: u16,
    lease: String,
}

fn parse(expected: Uuid, bytes: &[u8]) -> Option<RoutingHint> {
    if bytes.len() > LIMIT || !bytes.starts_with(b"{") {
        return None;
    }
    let m: Message = serde_json::from_slice(bytes).ok()?;
    let network = m.network.parse::<u32>().ok()?;
    let local = v4(&m.local)?;
    let node = v4(&m.node)?;
    let local_ip = m.local_ip.parse::<Ipv4Addr>().ok()?;
    let ip = m.ip.parse::<Ipv4Addr>().ok()?;
    if m.protocol != "neko-terminal/v1"
        || v4(&m.request)? != expected
        || network == 0
        || network > i32::MAX as u32
        || network.to_string() != m.network
        || m.mesh.trim().is_empty()
        || m.mesh.len() > 128
        || m.mesh.chars().any(char::is_control)
        || local == node
        || m.port < 1024
        || local_ip == ip
        || matches!(ip.octets()[0], 0 | 127 | 224..=255)
        || matches!(ip.octets()[3], 0 | 255)
        || matches!(local_ip.octets()[3], 0 | 255)
        || ip.octets()[..3] != local_ip.octets()[..3]
    {
        return None;
    }
    Some(RoutingHint {
        network,
        mesh: m.mesh,
        local,
        local_ip,
        node,
        remote: SocketAddrV4::new(ip, m.port),
        lease: v4(&m.lease)?,
    })
}

// A process name, PATH lookup, user-writable portable marker or desktop file
// cannot identify the other end of the socket. Only allow system installations.
fn installed(path: &Path, exe: &fs::Metadata) -> Option<()> {
    let file = fs::symlink_metadata(path).ok()?;
    if !file.is_file()
        || file.mode() & 0o111 == 0
        || file.mode() & 0o6000 != 0
        || (file.dev(), file.ino()) != (exe.dev(), exe.ino())
    {
        return None;
    }
    for component in path.ancestors() {
        let meta = fs::symlink_metadata(component).ok()?;
        if meta.uid() != 0 || meta.mode() & 0o022 != 0 || meta.is_symlink() {
            return None;
        }
    }
    Some(())
}

fn trusted_peer(socket: &UnixStream) -> Option<()> {
    let peer = socket.peer_cred().ok()?;
    if peer.uid() != geteuid().as_raw() {
        return None;
    }
    let exe = fs::metadata(format!("/proc/{}/exe", peer.pid()?)).ok()?;
    ["/usr/bin/ming", "/opt/ming/ming"]
        .into_iter()
        .find_map(|path| installed(Path::new(path), &exe))
}

fn current_tun(ip: Ipv4Addr) -> Option<()> {
    let mut matches = getifaddrs().ok()?.filter(|i| {
        i.address
            .as_ref()
            .and_then(|a| a.as_sockaddr_in())
            .is_some_and(|a| a.ip() == ip)
    });
    let iface = matches.next()?;
    if matches.next().is_some()
        || !iface.flags.contains(InterfaceFlags::IFF_UP)
        || iface.netmask?.as_sockaddr_in()?.ip().octets() != [255, 255, 255, 0]
    {
        return None;
    }
    let flags =
        fs::read_to_string(format!("/sys/class/net/{}/tun_flags", iface.interface_name)).ok()?;
    let flags = u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).ok()?;
    (flags & 3 == 1).then_some(())
}

async fn read(socket: &mut UnixStream, request: Uuid) -> Option<RoutingHint> {
    let mut data = Vec::new();
    let mut reader = socket.take(LIMIT as u64 + 1);
    reader.read_to_end(&mut data).await.ok()?;
    parse(request, &data)
}

// Keep one budget for connect + read + validation. Check both clocks when a
// result is ready: timeout alone can return a late result on the final poll,
// and monotonic time need not include suspend on Linux.
async fn within_window(work: impl Future<Output = Option<RoutingHint>>) -> Option<RoutingHint> {
    let started = tokio::time::Instant::now();
    let wall = SystemTime::now();
    let hint = timeout(WINDOW, work).await.ok()??;
    (started.elapsed() < WINDOW && wall.elapsed().ok()? < WINDOW).then_some(hint)
}

/// Resolve exactly one live request on a worker runtime. Ming consumes the
/// listener at first accept, then either commits one message or closes empty.
/// No retry, persistent request cache, or fallback to a URI-supplied address.
pub async fn receive(uri: &str) -> Option<RoutingHint> {
    let id = request(uri)?;
    within_window(async {
        let mut socket = UnixStream::connect(format!("\0ming.neko.{id}"))
            .await
            .ok()?;
        trusted_peer(&socket)?;
        let hint = read(&mut socket, id).await?;
        trusted_peer(&socket)?;
        current_tun(hint.local_ip)?;
        Some(hint)
    })
    .await
}

#[cfg(test)]
mod tests;
