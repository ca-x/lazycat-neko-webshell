use portable_pty::CommandBuilder;
use std::io;

use super::sessions;

pub(crate) fn command(name: &str, create: bool) -> io::Result<CommandBuilder> {
    if !sessions::valid(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "无效的 Zellij 会话名称",
        ));
    }
    // Recheck at launch, not against the tool's potentially stale snapshot. Zellij
    // accepts prefixes and may resurrect an exited session even without --create.
    let (binary, listing) = sessions::snapshot()?;
    build(&binary, &listing, name, create)
}

fn build(
    binary: &std::path::Path,
    listing: &sessions::Listing,
    name: &str,
    create: bool,
) -> io::Result<CommandBuilder> {
    let existing = listing.sessions.iter().find(|s| s.name == name);
    let mut cmd = CommandBuilder::new(binary);
    if create {
        if existing.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Zellij 会话名称已被占用",
            ));
        }
        cmd.args(["--session", name]);
    } else {
        if !existing.is_some_and(|s| s.running) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "该 Zellij 会话已不在运行，请刷新列表",
            ));
        }
        cmd.args(["attach", "--", name]);
    }
    // Use the same local namespace as the probe, not an inherited enclosing session.
    for (key, _) in std::env::vars_os() {
        let bytes = key.as_encoded_bytes();
        if bytes.starts_with(b"ZELLIJ") || bytes.starts_with(b"LD_") || bytes.starts_with(b"DYLD_")
        {
            cmd.env_remove(key);
        }
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::OsString, path::Path};

    #[test]
    fn invalid_names_fail_before_discovery() {
        for name in [
            "",
            "-V",
            "--create",
            "a.b",
            "/tmp/a",
            "a b",
            "a\n",
            "a;id",
            "a\0",
            "中",
            &"a".repeat(65),
        ] {
            assert_eq!(
                command(name, false).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        assert!(sessions::valid(&"a".repeat(64)));
        assert!(sessions::valid("Dev_3-test"));
    }

    #[test]
    fn direct_argv_never_overwrites_or_upgrades_an_attach_to_create() {
        let binary = Path::new("/usr/bin/zellij");
        let listing = sessions::parse(
            Some(0),
            b"options [Created 1m ago] \nold [Created 2h ago] (EXITED - attach to resurrect)\n",
            b"",
        )
        .unwrap();
        let create = build(binary, &listing, "dev_2", true).unwrap();
        assert_eq!(
            create.get_argv(),
            &["/usr/bin/zellij", "--session", "dev_2"].map(OsString::from)
        );
        let attach = build(binary, &listing, "options", false).unwrap();
        assert_eq!(
            attach.get_argv(),
            &["/usr/bin/zellij", "attach", "--", "options"].map(OsString::from)
        );
        for name in ["options", "old"] {
            assert_eq!(
                build(binary, &listing, name, true).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
        for name in ["opt", "Options", "old", "unknown"] {
            assert_eq!(
                build(binary, &listing, name, false).unwrap_err().kind(),
                io::ErrorKind::NotFound
            );
        }
    }
}
