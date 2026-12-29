//! Launch a non-PTY viewer under our own endpoint, session and XDG stores.
use super::store::{Journal, local};
use anyhow::{Context, Result, ensure};
use neko_hc_client::Client;
use std::{
    env,
    path::{Path, PathBuf},
};
use tokio::process::Command;
use uuid::Uuid;

// Reuse the host's executable and private namespace checks, not its fixed
// HC_SESSION or its Windows reference to the host crate's Herdr module.
#[cfg(unix)]
#[path = "../../../../../../host/src/hc/launch.rs"]
#[expect(
    dead_code,
    reason = "NSH sets a per-namespace session on the connection"
)]
mod host;
#[cfg(windows)]
#[path = "../../../../../../host/src/herdr/transport.rs"]
#[expect(
    dead_code,
    reason = "hc uses only the current-user binary and pipe checks"
)]
mod transport;

#[cfg(unix)]
fn prepare(dir: &Path, namespace: Uuid) -> Result<(PathBuf, PathBuf)> {
    use rustix::process::{getegid, geteuid, getgid, getuid};
    use std::os::unix::fs::MetadataExt;
    let name = namespace.to_string();
    let mut launch = host::Launch::discover(&name, None, Some(dir))?
        .context("hc is not installed or not on PATH")?;
    ensure!(
        getuid() == geteuid()
            && getgid() == getegid()
            && launch.binary.metadata()?.mode() & 0o6000 == 0,
        "hc must run as the current login user"
    );
    // Distinct even from a remoted host with the same namespace UUID.
    launch.socket.set_file_name("native.sock");
    launch.prepare(&name)?;
    Ok((launch.binary, launch.socket))
}

#[cfg(windows)]
fn prepare(dir: &Path, namespace: Uuid) -> Result<(PathBuf, PathBuf)> {
    let binary = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .take(64)
        .filter(|p| local(p))
        .map(|p| p.join("hc.exe"))
        .find(|p| p.is_file())
        .context("hc.exe is not installed or not on PATH")?
        .canonicalize()?;
    ensure!(local(&binary), "hc.exe must be local");
    transport::validate_binary(&binary)?;
    let config = dir.join("config");
    std::fs::create_dir_all(&config)?;
    ensure!(
        super::store::private(&config, true)?,
        "hc config directory disappeared"
    );
    let pipe = format!(r"\\.\pipe\neko-native-hc-{}", namespace.simple());
    Ok((binary, pipe.into()))
}

#[cfg(unix)]
fn verify_endpoint(path: &Path) -> Result<()> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let metadata = std::fs::symlink_metadata(path)?;
    ensure!(
        metadata.file_type().is_socket()
            && metadata.uid() == rustix::process::geteuid().as_raw()
            && metadata.mode() & 0o022 == 0,
        "hc socket is not private to this user"
    );
    Ok(())
}

#[cfg(windows)]
fn verify_endpoint(path: &Path) -> Result<()> {
    transport::verify_core_pipe(path)
}

// NSH may itself be running inside another terminal. Preserve the login shell
// and desktop essentials, not HC_*, loader flags, shell hooks or app secrets.
fn environment(command: &mut Command) -> Result<()> {
    #[cfg(unix)]
    const HOME: &str = "HOME";
    #[cfg(windows)]
    const HOME: &str = "USERPROFILE";
    let home = env::var_os(HOME).context("hc requires a user home directory")?;
    ensure!(
        local(Path::new(&home)),
        "hc requires a local user home directory"
    );
    command.env_clear().current_dir(&home).env(HOME, &home);
    const COMMON: &[&str] = &["USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TZ"];
    #[cfg(unix)]
    const PLATFORM: &[&str] = &[
        "SHELL",
        "XDG_RUNTIME_DIR",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "TMPDIR",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
    ];
    #[cfg(windows)]
    const PLATFORM: &[&str] = &[
        "USERNAME",
        "SystemRoot",
        "WINDIR",
        "ComSpec",
        "PATHEXT",
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
        "HOMEDRIVE",
        "HOMEPATH",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ];
    for key in COMMON.iter().chain(PLATFORM) {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    let path = env::var_os("PATH").context("hc requires PATH")?;
    command.env(
        "PATH",
        env::join_paths(env::split_paths(&path).filter(|p| local(p)))?,
    );
    Ok(())
}

pub(super) async fn start(dir: &Path, saved: &Journal, create: bool) -> Result<Client> {
    let (binary, endpoint) = prepare(dir, saved.namespace)?;
    match verify_endpoint(&endpoint) {
        Ok(()) => ensure!(
            saved.is_bound(),
            "refusing to adopt an existing hc endpoint"
        ),
        Err(error) => {
            let absent = error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound);
            if !create || !absent {
                return Err(error).context("hc private endpoint unavailable");
            }
        }
    }
    let mut command = Command::new(binary);
    environment(&mut command)?;
    command
        .arg("connect")
        .env("HC_SOCKET", &endpoint)
        .env(
            "HC_SESSION",
            format!("neko-native-{}", saved.namespace.simple()),
        )
        .env("XDG_STATE_HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join("config"));
    #[cfg(windows)]
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    let client = Client::start(command).await?;
    verify_endpoint(&endpoint).context("hc did not use its private endpoint")?;
    Ok(client)
}
