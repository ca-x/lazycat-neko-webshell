use nix::{libc, unistd::geteuid};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub(super) fn safe_string(value: &str) -> bool {
    value.len() <= 1024 && !value.contains(['"', '`', '\\', '$', '%'])
        && !value.chars().any(|c| {
            c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
}

// Permit a private hierarchy under /tmp, never a file directly in the shared
// directory. Reject links, aliases and directories writable by another user.
pub(super) fn checked(path: &Path, system: bool) -> Option<Metadata> {
    if !path.is_absolute() || path.canonicalize().ok()?.as_os_str() != path.as_os_str() {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    for p in path.ancestors() {
        let m = p.symlink_metadata().ok()?;
        let sticky = !system
            && m.is_dir()
            && m.uid() == 0
            && m.mode() & 0o1000 != 0
            && p != path
            && Some(p) != path.parent().filter(|_| meta.is_file());
        if m.is_symlink()
            || (m.uid() != 0 && (system || m.uid() != geteuid().as_raw()))
            || (m.mode() & 0o022 != 0 && !sticky)
        {
            return None;
        }
    }
    Some(meta)
}

pub(super) type Stamp = (u64, u64, u64, i64, i64);

pub(super) fn stamp(meta: &Metadata) -> Stamp {
    (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

pub(super) fn open(path: &Path, limit: u64) -> Option<File> {
    let meta = checked(path, false)?;
    if !meta.is_file() || meta.mode() & 0o6000 != 0 || meta.len() > limit {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    (stamp(&meta) == stamp(&file.metadata().ok()?)).then_some(file)
}

pub(super) fn text(path: &Path) -> Option<String> {
    read_text(path, 8192)
}

pub(super) fn read_text(path: &Path, limit: u64) -> Option<String> {
    let mut value = String::new();
    open(path, limit)?
        .take(limit + 1)
        .read_to_string(&mut value)
        .ok()?;
    (value.len() as u64 <= limit && !value.contains('\0')).then_some(value)
}

pub(super) fn write(path: &Path, content: &str, replace: bool) -> Option<()> {
    let parent = path.parent()?;
    let mut missing = Vec::new();
    for dir in parent.ancestors() {
        match dir.symlink_metadata() {
            Ok(_) => {
                if !checked(dir, false)?.is_dir() {
                    return None;
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing.push(dir),
            Err(_) => return None,
        }
    }
    for dir in missing.into_iter().rev() {
        fs::create_dir(dir).ok()?;
        checked(dir, false)?;
    }
    if replace
        && (!checked(path, false)?.is_file()
            || path.symlink_metadata().ok()?.uid() != geteuid().as_raw())
    {
        return None;
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent).ok()?;
    tmp.write_all(content.as_bytes()).ok()?;
    if replace {
        tmp.persist(path).ok()?;
    } else {
        tmp.persist_noclobber(path).ok()?;
    }
    Some(())
}
