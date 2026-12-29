//! The PTY runs the system client directly. Its config, agent, known hosts
//! and authentication prompts belong to OpenSSH, not the profile store.
use portable_pty::CommandBuilder;
use std::{io, net::IpAddr};

pub(super) fn command(target: &str, port: u16) -> io::Result<CommandBuilder> {
    if !valid_target(target) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid SSH target",
        ));
    }
    #[cfg(unix)]
    let mut cmd = CommandBuilder::new("/usr/bin/ssh");
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = CommandBuilder::new(system_ssh()?);
        // portable-pty tries PATHEXT substitutions even for an absolute path
        // if the file is missing. Never substitute another file for ssh.exe.
        cmd.env("PATHEXT", ".EXE");
        cmd
    };
    if port != 0 {
        cmd.arg("-p");
        cmd.arg(port.to_string());
    }
    cmd.args(["--", target]);
    Ok(cmd)
}

// Keep the editor's checks in sync, but never trust a caller or saved data.
pub(crate) fn valid_target(target: &str) -> bool {
    fn identifier(value: &str) -> bool {
        value.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
    }

    if target.len() > 64 + 1 + 253 {
        return false;
    }
    let host = match target.split_once('@') {
        Some((user, host)) if user.len() <= 64 && identifier(user) => host,
        Some(_) => return false,
        None => target,
    };
    // A colon only belongs to a bare IPv6 address, never a URL or host:port.
    // Don't treat malformed dotted IPv4 addresses as SSH aliases.
    if host.contains(':')
        || (host.contains('.') && host.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    {
        return host.parse::<IpAddr>().is_ok();
    }
    host.len() <= 253 && identifier(host)
}

#[cfg(windows)]
pub(crate) fn system_ssh() -> io::Result<std::path::PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    // Ask Windows directly, not the caller's SystemRoot or WINDIR.
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is writable for the supplied number of UTF-16 units.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    if len >= buffer.len() {
        return Err(io::Error::other("system directory too long"));
    }
    let dir = PathBuf::from(OsString::from_wide(&buffer[..len]));
    if !dir.is_absolute() {
        return Err(io::Error::other("invalid system directory"));
    }
    Ok(dir.join("OpenSSH").join("ssh.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_client_receives_only_port_and_one_destination() {
        let cmd = command("deploy.ops@build_box-2", 2222).unwrap();
        let argv = cmd.get_argv();
        #[cfg(unix)]
        assert_eq!(argv[0], "/usr/bin/ssh");
        #[cfg(windows)]
        {
            assert_eq!(argv[0], system_ssh().unwrap().as_os_str());
            assert_eq!(cmd.get_env("PATHEXT"), Some(std::ffi::OsStr::new(".EXE")));
        }
        assert_eq!(argv[1..], ["-p", "2222", "--", "deploy.ops@build_box-2"]);
        assert_eq!(
            command("host", u16::MAX).unwrap().get_argv()[1..],
            ["-p", "65535", "--", "host"]
        );
    }

    #[test]
    fn unspecified_port_keeps_the_system_configuration() {
        for target in [
            "dev",
            "_ops@host.example",
            "192.0.2.1",
            "ops@192.0.2.1",
            "::1",
            "ops@2001:db8::1",
            "::ffff:192.0.2.1",
            "1:2:3:4:5:6:7:8",
        ] {
            assert_eq!(command(target, 0).unwrap().get_argv()[1..], ["--", target]);
        }
    }

    #[test]
    fn rejects_options_commands_urls_and_malformed_destinations() {
        for target in [
            "",
            "-V",
            "--",
            "-oProxyCommand=cmd",
            "user@-p22",
            "-user@host",
            " host",
            "host ",
            "host id",
            "host\n",
            "host\r",
            "host\t",
            "host\0",
            "a\u{a0}b",
            "ssh://user@host",
            "user:password@host",
            "host:22",
            "host/path",
            "host\\path",
            "user@host@host",
            "user@",
            "@host",
            "user@.",
            "host..com",
            "ho;st",
            "h|s",
            "h&t",
            "ho`st",
            "$(id)",
            "user%h@host",
            "h*",
            "\"host\"",
            "主机",
            "1.2.3",
            "256.1.2.3",
            "01.2.3.4",
            "[::1]",
            "fe80::1%lo",
            ":::",
            "1::2::3",
            "a:b",
            "1:2:3:4:5:6:7:8:9",
            "::ffff:999.1.2.3",
            &"a".repeat(64),
            &"a.".repeat(160),
        ] {
            assert_eq!(
                command(target, 22).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{target:?}"
            );
        }
    }
}
