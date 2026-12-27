//! Linux publication lifecycle. Only the trusted host constructs target and TUN
//! snapshots. These are additional binding checks, not user authentication.
//! No selector, login or owner ever travels to the Hub or over the socket.
use minghub_sdk::{Approval, Connection, NekoTerminalLease, Tunnel};
use socket2::SockRef;
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) owner: String,
    pub(super) provider: String,
    pub(super) selector: String,
    pub(super) login: String,
}

impl Target {
    // Only after authorizing the named deployment and resolving a LightOS
    // instance. Never deserialize a peer's or browser's identity into this type.
    pub(super) fn lightos(
        owner: &str,
        provider: &str,
        selector: &str,
        login: &str,
    ) -> Option<Self> {
        let (name, deployment) = selector.split_once('@')?;
        if [owner, provider, name, deployment, login]
            .into_iter()
            .any(|s| s.is_empty() || s.trim() != s || s.chars().any(char::is_control))
            || selector.contains(['/', '\\', ':'])
            || deployment.contains('@')
            || deployment == "ssh"
        {
            return None;
        }
        Some(Self {
            owner: owner.into(),
            provider: provider.into(),
            selector: selector.into(),
            login: login.into(),
        })
    }
}

fn remote_on_mesh(local: Ipv4Addr, remote: Ipv4Addr) -> bool {
    local != remote
        && local.octets()[..3] == remote.octets()[..3]
        && !matches!(remote.octets()[3], 0 | 255)
}

fn interface_ip(value: &str) -> Option<Ipv4Addr> {
    // The CLI can omit the prefix. An explicit one must match remote_on_mesh.
    value.strip_suffix("/24").unwrap_or(value).parse().ok()
}

// The host resolves an address to exactly one UP Linux TUN (not TAP). Both
// that device and the approved IP must match the kernel's socket binding.
async fn ready(
    device: &Tunnel,
    connection: &mut Connection,
    listener: &TcpListener,
    unique_tun: impl FnOnce(Ipv4Addr) -> Option<String>,
) -> Result<Ipv4Addr> {
    let SocketAddr::V4(addr) = listener.local_addr()? else {
        return Err("an IPv4 TUN listener is required".into());
    };
    let ip = *addr.ip();
    if addr.port() < 1024
        || ip.is_loopback()
        || matches!(ip.octets()[0], 0 | 224..=255)
        || matches!(ip.octets()[3], 0 | 255)
    {
        return Err("invalid terminal listener".into());
    }
    let bound = SockRef::from(listener)
        .device()?
        .ok_or("socket is not bound to a device")?;
    let status = device.status().await?;
    let row = connection.interface().await?.ok_or("missing tunnel")?;
    if status.status != Approval::Approved
        || status.ipv4 != Some(ip)
        || !row.running
        || row.id != device.id()
        || row.ip.as_deref().and_then(interface_ip) != Some(ip)
        || bound.is_empty()
        || unique_tun(ip).as_deref().map(str::as_bytes) != Some(&bound)
    {
        return Err("terminal tunnel binding changed".into());
    }
    Ok(ip)
}

// One owner for the listening socket and its discovery lease. Dropping the
// task closes the socket even if the Hub is unreachable or a request stalls.
pub(super) struct Publication<'a> {
    device: &'a Tunnel,
    target: Target,
    ip: Ipv4Addr,
    listener: TcpListener,
    lease: NekoTerminalLease<'a>,
}

impl<'a> Publication<'a> {
    pub(super) async fn start(
        device: &'a Tunnel,
        connection: &mut Connection,
        target: Target,
        listener: TcpListener,
        unique_tun: impl FnOnce(Ipv4Addr) -> Option<String>,
    ) -> Result<Self> {
        listener.set_nonblocking(true)?;
        let ip = ready(device, connection, &listener, unique_tun).await?;
        let lease = device
            .publish_neko_terminal(listener.local_addr()?.port())
            .await?;
        Ok(Self {
            device,
            target,
            ip,
            listener,
            lease,
        })
    }

    pub(super) fn id(&self) -> String {
        self.lease.id().to_string()
    }

    pub(super) fn expires_in(&self) -> std::time::Duration {
        self.lease.expires_in()
    }

    // The live worker must abort peers *before* awaiting withdrawal, even when
    // the Hub stalls mid-renewal. Keep ownership so it can do that on timeout.
    pub(super) async fn refresh(
        &mut self,
        connection: &mut Connection,
        current: &Target,
        unique_tun: impl FnOnce(Ipv4Addr) -> Option<String>,
    ) -> Result<()> {
        if current != &self.target || self.expires_in().is_zero() {
            return Err("terminal publication expired or changed".into());
        }
        ready(self.device, connection, &self.listener, unique_tun).await?;
        self.lease.renew().await?;
        Ok(())
    }

    // Consume the previous state: an error or cancellation can never leave a
    // usable old listener behind. A different target needs a new publication.
    #[allow(
        dead_code,
        reason = "The isolated discovery probe uses this consuming API"
    )]
    pub(super) async fn renew(
        mut self,
        connection: &mut Connection,
        current: Option<&Target>,
        unique_tun: impl FnOnce(Ipv4Addr) -> Option<String>,
    ) -> Result<Option<Self>> {
        let Some(current) = current.filter(|t| *t == &self.target && !self.expires_in().is_zero())
        else {
            self.stop().await?;
            return Ok(None);
        };
        if let Err(error) = self.refresh(connection, current, unique_tun).await {
            self.stop().await?;
            return Err(error);
        }
        Ok(Some(self))
    }

    pub(super) async fn stop(self) -> Result<()> {
        drop(self.listener);
        self.lease.withdraw().await?;
        Ok(())
    }

    /// The returned socket is **unauthenticated**. It may only enter pairing
    /// or a fresh authenticated handshake, never session or input APIs.
    pub(super) fn try_accept(&self, current: &Target) -> io::Result<(TcpStream, SocketAddr)> {
        if current != &self.target || self.expires_in().is_zero() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (stream, addr) = self.listener.accept()?;
        if !matches!(addr, SocketAddr::V4(remote) if remote_on_mesh(self.ip, *remote.ip())) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok((stream, addr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_verified_deployment_not_a_display_name() {
        let target =
            |owner, provider, selector, login| Target::lightos(owner, provider, selector, login);
        let a = target("user", "provider", "same@one", "alice").unwrap();
        for other in [
            target("user", "provider", "same@two", "alice"),
            target("user2", "provider", "same@one", "alice"),
            target("user", "new", "same@one", "alice"),
            target("user", "provider", "same@one", "bob"),
        ] {
            assert!(a != other.unwrap());
        }
        for invalid in [
            "same",
            "same@",
            "a@b@c",
            "same@ssh",
            "client:target@one",
            "same@one ",
            "@one",
            "same@a/b",
            "same@a\\b",
            "a\n@one",
            "11111111-1111-4111-8111-111111111111",
        ] {
            assert!(target("user", "provider", invalid, "alice").is_none());
        }
    }

    #[test]
    fn interface_must_not_override_the_mesh_prefix() {
        let expected = Some(Ipv4Addr::new(10, 77, 1, 2));
        assert_eq!(interface_ip("10.77.1.2"), expected);
        assert_eq!(interface_ip("10.77.1.2/24"), expected);
        for suffix in ["/16", "/24/24", "/", "/0"] {
            assert_eq!(interface_ip(&format!("10.77.1.2{suffix}")), None);
        }
    }

    #[test]
    fn only_another_mesh_host_may_begin_pairing() {
        let local = Ipv4Addr::new(10, 77, 1, 2);
        assert!(remote_on_mesh(local, Ipv4Addr::new(10, 77, 1, 3)));
        for peer in [
            local,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(10, 77, 2, 3),
            Ipv4Addr::new(10, 77, 1, 0),
            Ipv4Addr::new(10, 77, 1, 255),
        ] {
            assert!(!remote_on_mesh(local, peer));
        }
    }
}
