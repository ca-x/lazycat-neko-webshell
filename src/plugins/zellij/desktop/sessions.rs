use std::{io, path::PathBuf};

#[derive(Default, serde::Serialize)]
pub(super) struct Listing {
    pub sessions: Vec<Session>,
    pub skipped: usize,
}

#[derive(serde::Serialize)]
pub(super) struct Session {
    pub name: String,
    pub running: bool,
}

pub(super) fn valid(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn snapshot() -> io::Result<(PathBuf, Listing)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "当前平台不支持本机 Zellij",
    ))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn snapshot() -> io::Result<(PathBuf, Listing)> {
    let binary = local::binary()?;
    let listing = local::read(&binary)?;
    Ok((binary, listing))
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
pub(super) fn parse(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> io::Result<Listing> {
    let mut listing = Listing::default();
    // An empty list is a specific nonzero exit, not any failure to read sessions.
    if code == Some(1)
        && stdout.is_empty()
        && stderr.trim_ascii() == b"No active zellij sessions found."
    {
        return Ok(listing);
    }
    if code != Some(0) || !stderr.is_empty() || stdout.is_empty() {
        return Err(io::Error::other("无法读取本机 Zellij 会话"));
    }
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "无法识别 Zellij 会话列表");
    let lines = std::str::from_utf8(stdout).map_err(|_| malformed())?;
    let mut seen = std::collections::HashSet::new();
    for line in lines.lines() {
        // --short loses the EXITED flag. Never interpret a display prefix as a name.
        let (name, info) = line.rsplit_once(" [Created ").ok_or_else(malformed)?;
        let (age, suffix) = info.split_once(" ago]").ok_or_else(malformed)?;
        if age.is_empty() || name.is_empty() || !seen.insert(name) || seen.len() > 256 {
            return Err(malformed());
        }
        let running = match suffix.trim() {
            "" | "(current)" => true,
            "(EXITED - attach to resurrect)" => false,
            _ => return Err(malformed()),
        };
        if valid(name) {
            listing.sessions.push(Session {
                name: name.into(),
                running,
            });
        } else {
            listing.skipped += 1;
        }
    }
    Ok(listing)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod local {
    use super::*;
    use rustix::process::{getegid, geteuid, getgid, getuid};
    use std::{
        env,
        io::Read,
        os::unix::fs::MetadataExt,
        path::Path,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    pub(super) fn binary() -> io::Result<PathBuf> {
        let denied = || io::Error::new(io::ErrorKind::PermissionDenied, "无法安全运行本机 Zellij");
        if getuid() != geteuid() || getgid() != getegid() {
            return Err(denied());
        }
        for path in [
            #[cfg(target_os = "macos")]
            "/opt/homebrew/bin/zellij",
            "/usr/local/bin/zellij",
            "/usr/bin/zellij",
        ] {
            let path = match Path::new(path).canonicalize() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            let file = path.metadata()?;
            if !file.is_file()
                || file.mode() & 0o111 == 0
                || file.mode() & 0o6022 != 0
                || (file.uid() != 0 && file.uid() != getuid().as_raw())
            {
                return Err(denied());
            }
            return Ok(path);
        }
        Err(io::Error::new(io::ErrorKind::NotFound, "未找到本机 Zellij"))
    }

    pub(super) fn read(binary: &Path) -> io::Result<Listing> {
        let mut cmd = Command::new(binary);
        cmd.args(["list-sessions", "--no-formatting"])
            .env_clear()
            .env("PATH", "/usr/bin:/bin");
        for key in [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
            "XDG_DATA_HOME",
            "TMPDIR",
        ] {
            if let Some(value) = env::var_os(key) {
                if !Path::new(&value).is_absolute() {
                    return Err(io::Error::other("Zellij 用户目录必须为绝对路径"));
                }
                cmd.env(key, value);
            }
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let result = (|| {
            let mut out = child.stdout.take().unwrap();
            let mut err = child.stderr.take().unwrap();
            rustix::io::ioctl_fionbio(&out, true)?;
            rustix::io::ioctl_fionbio(&err, true)?;
            let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let done_out = drain(&mut out, &mut stdout)?;
                let done_err = drain(&mut err, &mut stderr)?;
                if done_out
                    && done_err
                    && let Some(status) = child.try_wait()?
                {
                    return parse(status.code(), &stdout, &stderr);
                }
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "读取 Zellij 会话超时",
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })();
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }

    // Neither a full stderr pipe nor a writer inherited by a child may stall the PTY host.
    fn drain(pipe: &mut impl Read, bytes: &mut Vec<u8>) -> io::Result<bool> {
        const LIMIT: usize = 64 * 1024;
        let read = pipe
            .take((LIMIT + 1 - bytes.len()) as u64)
            .read_to_end(bytes);
        if bytes.len() > LIMIT {
            return Err(io::Error::other("Zellij 输出过大"));
        }
        match read {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(false),
            Err(e) => Err(e),
        }
    }
}
