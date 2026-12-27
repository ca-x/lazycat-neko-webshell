use nix::{ifaddrs::getifaddrs, net::if_::InterfaceFlags, unistd::geteuid};
use socket2::{Domain, Socket, Type};
use std::{
    fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::Duration,
};

// The SDK invokes exactly this server-owned binary with its fixed `sdk` argument.
// Reject symlinks and untrusted ancestors, not just a writable final executable.
fn trusted(path: &Path) -> bool {
    let uid = geteuid().as_raw();
    path.is_absolute()
        && !path.components().any(|part| part == Component::ParentDir)
        && path.ancestors().all(|part| {
            fs::symlink_metadata(part).is_ok_and(|m| {
                (m.uid() == 0 || m.uid() == uid)
                    && m.mode() & 0o022 == 0
                    && if part == path {
                        m.is_file() && m.mode() & 0o111 != 0
                    } else {
                        m.is_dir()
                    }
            })
        })
}

pub(super) fn cli() -> Result<PathBuf, &'static str> {
    // The LPK content directory is fixed by lzc-manifest.yml. Never search PATH
    // or fall back to another binary if the packaged one is present but unsafe.
    let packaged = Path::new("/lzcapp/pkg/content/ming-cli");
    let path = if let Some(path) = std::env::var_os("NEKO_WEBSHELL_MING_CLI") {
        PathBuf::from(path)
    } else if packaged.try_exists().map_err(|_| "无法检查随包 ming-cli")? {
        packaged.to_owned()
    } else {
        PathBuf::from("/usr/local/bin/ming-cli")
    };
    trusted(&path)
        .then_some(path)
        .ok_or("服务端缺少受信任的 ming-cli 可执行文件")
}

// Exactly one local owner of this IP (including non-TUN and down interfaces).
pub(super) fn unique_tun(ip: Ipv4Addr) -> Option<String> {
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
    (flags & 3 == 1).then_some(iface.interface_name)
}

fn bind(ip: Ipv4Addr, name: &str) -> io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
    socket.bind_device(Some(name.as_bytes()))?;
    socket.bind(&SocketAddr::from((ip, 0)).into())?;
    socket.listen(4)?;
    Ok(socket.into())
}

pub(super) struct Tun {
    ip: Ipv4Addr,
    name: String,
    index: u32,
}

impl Tun {
    pub fn valid(&self) -> bool {
        unique_tun(self.ip).as_ref() == Some(&self.name)
            && nix::net::if_::if_nametoindex(self.name.as_str()) == Ok(self.index)
    }
}

pub(super) async fn listen(ip: Ipv4Addr) -> Result<(TcpListener, Tun), &'static str> {
    // The SDK can observe the assigned IP before the kernel does.
    let name = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(name) = unique_tun(ip) {
                return name;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .map_err(|_| "找不到唯一启用的 /24 TUN 接口")?;
    let index = nix::net::if_::if_nametoindex(name.as_str()).map_err(|_| "TUN 接口已失效")?;
    let listener = bind(ip, &name).map_err(|_| "无法绑定 TUN 接口，请检查服务端网络权限")?;
    Ok((listener, Tun { ip, name, index }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_path_search_or_loopback_listener() {
        for path in [
            "ming-cli",
            "./ming-cli",
            "/",
            "/proc/self/exe",
            "/usr/../usr/bin/true",
        ] {
            assert!(!trusted(Path::new(path)));
        }
        assert!(unique_tun(Ipv4Addr::LOCALHOST).is_none());
    }
}
