//! Public Web enrollment baseline. The discovery fixture uses its own mode.
use super::*;

pub const LINKS: &[&str] = &["lo"];

pub async fn enroll(hub: &str) -> Result<WebEnrollment> {
    Ok(WebEnrollment::start(hub, "neko-isolated-probe").await?)
}

pub async fn viewer(_hub: &str) -> Result<Viewer> {
    Ok(None)
}

pub async fn check(
    _device: &Tunnel,
    _connection: &mut Connection,
    service: TcpListener,
    _viewer: &mut Viewer,
) -> Result<()> {
    self_dial(&service)
}
