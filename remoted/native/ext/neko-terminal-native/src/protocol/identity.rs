//! A user selection finds a *candidate*, never a trusted peer. Trust requires
//! a separate confirmation of the inspected files, or the legacy managed
//! package. Replacing or moving a portable installation invalidates its pin.
use super::{MingStatus, files};
use gio::prelude::*;
use gio_unix::DesktopAppInfo;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
};

fn pin_path() -> PathBuf {
    gio::glib::user_config_dir().join("com.lazycat.neko.terminal/ming.identity")
}

fn pin() -> Option<String> {
    let path = pin_path();
    let meta = path.symlink_metadata().ok()?;
    if meta.uid() != nix::unistd::geteuid().as_raw() || meta.mode() & 0o077 != 0 {
        return None;
    }
    files::text(&path)
}

// Preserve the two older system package layouts, but do not extend this
// exception to arbitrary root-owned binaries or user-created launchers.
fn managed(path: &Path) -> bool {
    matches!(path.to_str(), Some("/usr/bin/ming" | "/opt/ming/ming"))
        && files::checked(path, true)
            .is_some_and(|m| m.is_file() && m.mode() & 0o111 != 0 && m.mode() & 0o6000 == 0)
}

fn candidate() -> Option<PathBuf> {
    let app = gio::AppInfo::default_for_uri_scheme("ming")?
        .downcast::<DesktopAppInfo>()
        .ok()?;
    let desktop = app.filename()?;
    if !matches!(
        desktop.file_name()?.to_str()?,
        "app.minghub.ming.desktop" | "app.minghub.ming.portable.desktop"
    ) || app.is_hidden()
        || app.boolean("Terminal")
        || app.boolean("DBusActivatable")
        || !app.supports_uris()
        || !app
            .string("MimeType")?
            .split(';')
            .any(|v| v == "x-scheme-handler/ming")
    {
        return None;
    }
    files::checked(&desktop, false)?;
    let line = app.string("Exec")?;
    let arg = line
        .strip_suffix(" %u")
        .or_else(|| line.strip_suffix(" %U"))?;
    let name = if let Some(quoted) = arg.strip_prefix('"') {
        quoted.strip_suffix('"')?
    } else {
        if arg.contains([
            ' ', '\'', '>', '<', '~', '|', '&', ';', '*', '?', '#', '(', ')',
        ]) {
            return None;
        }
        arg
    };
    (files::safe_string(name) && name.starts_with('/') && name.ends_with("/ming"))
        .then(|| PathBuf::from(name))
}

fn digest(path: &Path, runner: bool, identity: &mut Sha256) -> Option<String> {
    let limit = if runner { 512 << 20 } else { 64 << 20 };
    let file = files::open(path, limit)?;
    let meta = file.metadata().ok()?;
    if runner {
        let mut magic = [0; 4];
        file.read_exact_at(&mut magic, 0).ok()?;
        if meta.mode() & 0o111 == 0 || magic != *b"\x7fELF" {
            return None;
        }
    }
    let mut sha = Sha256::new();
    if io::copy(&mut file.take(limit + 1), &mut sha).ok()? != meta.len()
        || files::stamp(&meta) != files::stamp(&path.symlink_metadata().ok()?)
    {
        return None;
    }
    let hash = sha.finalize();
    identity.update(format!("{:?}\0", files::stamp(&meta)));
    identity.update(hash);
    Some(format!("{hash:x}"))
}

// NSH loads bytecode from beside the ELF. Binding the runner alone would
// silently trust another program bundled with a copy of that runner.
fn inspect(path: &Path) -> Option<MingStatus> {
    let mut key = Sha256::new();
    key.update(b"neko.ming.local-pin.v1\0");
    key.update(path.as_os_str().as_encoded_bytes());
    key.update([0]);
    let sha256 = digest(path, true, &mut key)?;
    let nsh = path.parent()?.join("nsh");
    if nsh.try_exists().ok()? {
        digest(&nsh.join("app.json"), false, &mut key)?;
        digest(&nsh.join("bundle.nshc"), false, &mut key)?;
    }
    let identity = format!("{:x}", key.finalize());
    let saved = pin();
    Some(MingStatus {
        path: path.to_str()?.into(),
        sha256,
        trusted: managed(path) || saved.as_ref() == Some(&identity),
        pinned: saved.is_some(),
        identity,
    })
}

pub(super) fn manage(action: &str, expected: &str) -> Option<MingStatus> {
    let path = pin_path();
    if action == "forget" && path.try_exists().ok()? {
        files::text(&path)?;
        fs::remove_file(&path).ok()?;
    }
    let mut status = candidate()
        .and_then(|exe| inspect(&exe))
        .unwrap_or_else(|| MingStatus {
            pinned: pin().is_some(),
            ..Default::default()
        });
    match action {
        "inspect" | "forget" => {}
        "confirm" if !expected.is_empty() && expected == status.identity => {
            files::write(&path, expected, path.try_exists().ok()?)?;
            status.trusted = pin().as_deref() == Some(expected);
            status.pinned = status.trusted;
        }
        _ => return None,
    }
    Some(status)
}

#[derive(PartialEq, Eq)]
pub(crate) struct Peer {
    pid: i32,
    started: u64,
    path: PathBuf,
    exe: files::Stamp,
    pin: Option<String>,
}

impl Peer {
    // The socket may already be closed and the sender may have exited by
    // the time a large executable has been hashed. Match the original inode
    // and change time, never a new program that took over its name.
    pub(crate) fn verified(&self) -> bool {
        let trusted = match &self.pin {
            Some(pin) => {
                candidate().as_ref() == Some(&self.path)
                    && inspect(&self.path).is_some_and(|id| id.trusted && id.identity == *pin)
            }
            None => managed(&self.path),
        };
        trusted
            && self
                .path
                .symlink_metadata()
                .is_ok_and(|m| files::stamp(&m) == self.exe)
    }
}

fn start(pid: i32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

pub(crate) fn peer(pid: i32) -> Option<Peer> {
    let started = start(pid)?;
    let proc = format!("/proc/{pid}/exe");
    let meta = fs::metadata(&proc).ok()?;
    let path = fs::read_link(&proc).ok()?;
    let pin = if managed(&path) {
        None
    } else {
        if path.file_name()? != "ming" {
            return None;
        }
        Some(pin()?)
    };
    if start(pid)? != started
        || files::stamp(&meta) != files::stamp(&fs::metadata(&proc).ok()?)
        || files::stamp(&meta) != files::stamp(&path.symlink_metadata().ok()?)
    {
        return None;
    }
    Some(Peer {
        pid,
        started,
        path,
        exe: files::stamp(&meta),
        pin,
    })
}
