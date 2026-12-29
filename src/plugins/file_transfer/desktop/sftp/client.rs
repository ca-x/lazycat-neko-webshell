use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;

use super::Result;
use crate::local::ssh;

const CONFIG: &str = "无法确认 SSH 配置";

fn system() -> Result<Command> {
    #[cfg(unix)]
    let mut cmd = Command::new("/usr/bin/ssh");
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = Command::new(ssh::system_ssh().map_err(|_| "找不到系统 SSH")?);
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd
    };
    cmd.env_remove("SSH_ASKPASS")
        .env("SSH_ASKPASS_REQUIRE", "never");
    Ok(cmd)
}

fn destination(cmd: &mut Command, target: &str, port: u16) {
    if port != 0 {
        cmd.arg("-p").arg(port.to_string());
    }
    cmd.args(["--", target]);
}

fn subsystem(cmd: &mut Command, target: &str, port: u16) {
    // Keep the PTY's OpenSSH configuration (HostName, User, Port, identities,
    // known_hosts, etc.). Pin the session options *before* ssh_config is read.
    // -s selects SessionType=subsystem, including on older Windows clients
    // that predate the corresponding configuration keyword.
    cmd.args([
        "-T",
        "-a",
        "-x",
        "-e",
        "none",
        "-oIgnoreUnknown=KnownHostsCommand,ForkAfterAuthentication,StdinNull",
        "-oRemoteCommand=none",
        "-oLocalCommand=none",
        "-oPermitLocalCommand=no",
        "-oKnownHostsCommand=none",
        "-oProxyCommand=none",
        "-oStdinNull=no",
        "-oForkAfterAuthentication=no",
        "-oBatchMode=yes",
        "-oPreferredAuthentications=publickey",
        "-oPasswordAuthentication=no",
        "-oKbdInteractiveAuthentication=no",
        "-oAddKeysToAgent=no",
        "-oStrictHostKeyChecking=yes",
        "-oNoHostAuthenticationForLocalhost=no",
        "-oVerifyHostKeyDNS=no",
        "-oUpdateHostKeys=no",
        "-oControlMaster=no",
        "-oControlPath=none",
        "-oControlPersist=no",
        "-oClearAllForwardings=yes",
        "-oTunnel=no",
        "-oConnectionAttempts=1",
        "-oConnectTimeout=15",
    ])
    .arg("-s");
    destination(cmd, target, port);
    cmd.arg("sftp");
}

pub(super) async fn prepare(target: &str, port: u16) -> Result<Command> {
    if !ssh::valid_target(target) {
        return Err("SSH 目标无效");
    }
    let mut terminal = system()?;
    destination(&mut terminal, target, port);
    let mut sftp = system()?;
    subsystem(&mut sftp, target, port);
    // Config may route a subsystem differently (e.g. Match sessiontype).
    // Refuse a mismatch rather than sending bytes to a different account.
    if endpoint(&terminal).await? != endpoint(&sftp).await? {
        return Err("SFTP 与终端的 SSH 目标不一致");
    }
    Ok(sftp)
}

// -G asks OpenSSH to evaluate its own configuration without connecting. The
// dump can contain private settings: bound it, never log it or pass it back
// as command-line arguments. Only compare the effective destination fields.
async fn endpoint(command: &Command) -> Result<[String; 4]> {
    const LIMIT: u64 = 64 * 1024;
    let mut child = system()?
        .arg("-G")
        .args(command.as_std().get_args())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "无法启动系统 SSH")?;
    let mut output = Vec::new();
    timeout(Duration::from_secs(5), async {
        child
            .stdout
            .take()
            .ok_or(CONFIG)?
            .take(LIMIT + 1)
            .read_to_end(&mut output)
            .await
            .map_err(|_| CONFIG)?;
        if output.len() > LIMIT as usize || !child.wait().await.map_err(|_| CONFIG)?.success() {
            return Err(CONFIG);
        }
        Ok(())
    })
    .await
    .map_err(|_| "读取 SSH 配置超时")??;
    let config = std::str::from_utf8(&output).map_err(|_| CONFIG)?;
    let field = |key: &str| {
        config
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .filter(|v| !v.is_empty())
    };
    // Proxy commands can invoke a shell. Never fall back to direct access to
    // the same host string (especially localhost) on a different network.
    if ["proxycommand ", "proxyjump "]
        .iter()
        .any(|key| field(key).is_some_and(|v| !v.eq_ignore_ascii_case("none")))
    {
        return Err("暂不支持经 SSH 代理传输文件");
    }
    Ok([
        field("hostname ").ok_or(CONFIG)?.to_owned(),
        field("user ").ok_or(CONFIG)?.to_owned(),
        field("port ").ok_or(CONFIG)?.to_owned(),
        field("hostkeyalias ").unwrap_or_default().to_owned(),
    ])
}

#[cfg(test)]
#[test]
fn preserves_ssh_destination_but_pins_subsystem_and_trust_policy() {
    for port in [0, 2222] {
        let mut cmd = system().unwrap();
        subsystem(&mut cmd, "ops@build_box", port);
        let args: Vec<_> = cmd
            .as_std()
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect();
        assert!(!args.contains(&"-F"));
        for option in [
            "-T",
            "-a",
            "-x",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oClearAllForwardings=yes",
            "-oRemoteCommand=none",
            "-oPermitLocalCommand=no",
            "-oControlPath=none",
            "-oProxyCommand=none",
        ] {
            assert!(args.contains(&option), "{option}");
        }
        if port == 0 {
            assert!(!args.contains(&"-p"));
            assert!(args.ends_with(&["-s", "--", "ops@build_box", "sftp"]));
        } else {
            assert!(args.ends_with(&["-s", "-p", "2222", "--", "ops@build_box", "sftp"]));
        }
    }
}
