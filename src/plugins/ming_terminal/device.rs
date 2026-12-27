//! Private app KV (SQLite, WAL and SHM restricted to 0600), never plugin
//! settings or public metadata. A credential is not permission to start sharing.
use super::{
    publication::Target,
    runtime::{Job, Phase},
};
use crate::database::AppDatabase;
use minghub_sdk::{Tunnel, WebEnrollment};
use secrecy::zeroize::{Zeroize, Zeroizing};
use serde::{Deserialize, Serialize};
use url::Url;

const NS: &str = "ming-terminal-v1";
const KEY: &str = "device";
const INVALID: &str = "本机鸣枢凭据无效，请忘记设备后重新授权";
const BAD_HUB: &str = "请输入不含账号、参数或片段的鸣枢 HTTPS 地址";
const STORAGE: &str = "无法读写本机鸣枢凭据";

type Result<T> = std::result::Result<T, &'static str>;

pub(super) fn https(input: &str) -> Result<String> {
    if input.len() > 2048
        || !input
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
        || input[8..].starts_with('/')
        || input[8..]
            .split('/')
            .next()
            .is_some_and(|host| host.contains('@'))
        || input.contains(['\\', '?', '#'])
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(BAD_HUB);
    }
    let url = Url::parse(input).map_err(|_| BAD_HUB)?;
    if !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port() == Some(0)
    {
        return Err(BAD_HUB);
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    scope: [String; 4],
    tunnel: String,
}

impl Drop for Saved {
    fn drop(&mut self) {
        self.tunnel.zeroize();
    }
}

#[derive(Deserialize)]
struct Origin {
    base: String,
}

fn scope(target: &Target) -> [String; 4] {
    [
        target.owner.clone(),
        target.provider.clone(),
        target.selector.clone(),
        target.login.clone(),
    ]
}

fn load(db: &AppDatabase, target: &Target, requested: Option<&str>) -> Result<Option<Tunnel>> {
    let Some(bytes) = db.load_kv(NS, KEY).map_err(|_| STORAGE)? else {
        return Ok(None);
    };
    let bytes = Zeroizing::new(bytes);
    let saved: Saved = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    // Check the exported origin itself. SDK test credentials may use loopback HTTP;
    // the product must never restore those, even if no hub was supplied on start.
    let origin: Origin = serde_json::from_str(&saved.tunnel).map_err(|_| INVALID)?;
    let hub = https(&origin.base).map_err(|_| INVALID)?;
    if saved.scope != scope(target) || requested.is_some_and(|s| s != hub) {
        return Err("本机已绑定其他鸣枢或 LightOS 目标，请先忘记原设备");
    }
    let device = Tunnel::restore(&saved.tunnel).map_err(|_| INVALID)?;
    if device.id().is_nil() || device.network() <= 0 {
        return Err(INVALID);
    }
    Ok(Some(device))
}

fn save(db: &AppDatabase, target: &Target, tunnel: &Tunnel) -> Result<()> {
    let saved = Saved {
        scope: scope(target),
        tunnel: tunnel.export().map_err(|_| STORAGE)?,
    };
    let data = Zeroizing::new(serde_json::to_vec(&saved).map_err(|_| STORAGE)?);
    db.store_kv(NS, KEY, &data).map_err(|_| STORAGE)
}

pub(super) fn forget(db: &AppDatabase) -> Result<()> {
    db.delete_kv(NS, KEY).map_err(|_| STORAGE)
}

pub(super) async fn acquire(
    db: &AppDatabase,
    job: &Job,
    target: &Target,
    hub: Option<&str>,
) -> Result<Tunnel> {
    if let Some(device) = load(db, target, hub)? {
        return Ok(device);
    }
    let request = WebEnrollment::start_neko_terminal(hub.ok_or(BAD_HUB)?, "Neko Terminal")
        .await
        .map_err(|_| "无法发起终端专用入网授权，请检查地址和鸣枢版本")?;
    job.lock().phase = Phase::Enrolling {
        uri: request.verification_uri().to_owned(),
        code: request.user_code().to_owned(),
    };
    let device = request.wait().await.map_err(|e| match e {
        minghub_sdk::Error::EnrollmentDenied => "鸣枢已拒绝入网授权",
        minghub_sdk::Error::EnrollmentExpired => "鸣枢入网授权已过期",
        _ => "未能确认入网授权，请先在鸣枢检查设备状态",
    })?;
    job.lock().phase = Phase::Starting;
    save(db, target, &device)?;
    Ok(device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn only_https_without_credentials_or_parameters() {
        assert_eq!(
            https("HTTPS://Hub.example:443/base/").unwrap(),
            "https://hub.example/base"
        );
        for invalid in [
            "",
            "http://localhost",
            "http://127.0.0.1",
            "http://[::1]",
            "https:///host",
            "https://@host",
            "https://user:pass@host",
            "https://host?key=x",
            "https://host#x",
            " https://host",
            "https://host\n",
            "https://host:0",
            "https://host\\path",
        ] {
            assert!(https(invalid).is_err());
        }
    }

    fn fake_tunnel(base: &str) -> Tunnel {
        let data = json!({"base":base, "device":{
            "id":Uuid::new_v4().to_string(), "machine":Uuid::new_v4().to_string(),
            "name":"Neko Terminal", "network":1, "token":format!("tmp_{}", Uuid::new_v4().simple()),
            "endpoint":"tcp://localhost:22020"
        }});
        Tunnel::restore(&data.to_string()).unwrap()
    }

    #[test]
    fn recover_only_the_bound_device_and_require_explicit_forget() {
        let db = AppDatabase::open(":memory:".into()).unwrap();
        let target = Target::lightos("owner", "provider", "demo@one", "login").unwrap();
        let hub = "https://hub.example";
        let tunnel = fake_tunnel(hub);
        assert!(load(&db, &target, None).unwrap().is_none());
        save(&db, &target, &tunnel).unwrap();
        for origin in [None, Some(hub)] {
            assert_eq!(
                load(&db, &target, origin).unwrap().unwrap().id(),
                tunnel.id()
            );
        }
        for other in [
            Target::lightos("other", "provider", "demo@one", "login"),
            Target::lightos("owner", "other", "demo@one", "login"),
            Target::lightos("owner", "provider", "demo@two", "login"),
            Target::lightos("owner", "provider", "demo@one", "other"),
        ] {
            assert!(load(&db, &other.unwrap(), None).is_err());
        }
        assert!(load(&db, &target, Some("https://other.example")).is_err());
        save(&db, &target, &fake_tunnel("http://127.0.0.1")).unwrap();
        assert!(matches!(load(&db, &target, None), Err(INVALID)));
        db.store_kv(NS, KEY, b"bad").unwrap();
        assert!(matches!(load(&db, &target, Some(hub)), Err(INVALID)));
        forget(&db).unwrap();
        assert!(load(&db, &target, None).unwrap().is_none());
    }
}
