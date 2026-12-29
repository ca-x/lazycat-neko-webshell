//! A fixed, login-owned inbox. The viewer never supplies shell text, a path,
//! a helper action or a transfer token. One process owns one staged file.
use super::Source;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdout, Command},
    time::timeout,
};

// Import the same fd-scoped Files implementation without starting its general
// purpose request loop. Only inbox.py reads this process's stdin.
const SCRIPT: &str = concat!(
    "__name__ = 'ming_upload'\n",
    include_str!("../../../remoted/files_helper.py"),
    "\n",
    include_str!("inbox.py")
);

impl Source {
    fn inbox_command(&self) -> Result<Command> {
        let target = &self.target;
        ensure!(target.login != "root");
        // The login bootstrap clears the environment, resolves passwd, switches
        // uid/gid/groups, then supplies the expected UID and GID as $1 and $2.
        let script = format!(
            r#"set -eu
[ "$1" != 0 ] && [ "$2" != 0 ] && [ "$(id -u)" = "$1" ] && [ "$(id -g)" = "$2" ] || exit 126
exec python3 -I -S -B -u -c '{}' "$1" "$2""#,
            SCRIPT.replace('\'', "'\\''")
        );
        #[cfg(test)]
        if let Some(agent) = &self.local {
            return agent.inbox_command(&script);
        }
        crate::hc::target::target_command(&target.selector, &target.login, &script)
    }
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(in crate::plugins::ming_terminal) struct Root {
    device: u64,
    inode: u64,
    uid: u32,
    pub(in crate::plugins::ming_terminal) path: String,
}

pub(in crate::plugins::ming_terminal) struct Inbox {
    child: Option<Child>,
    output: BufReader<ChildStdout>,
}

impl Inbox {
    pub(in crate::plugins::ming_terminal) async fn open(source: &Source) -> Result<(Self, Root)> {
        let mut child = source
            .inbox_command()?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let output = BufReader::new(child.stdout.take().context("missing inbox stdout")?);
        let mut inbox = Self {
            child: Some(child),
            output,
        };
        let root: Root = inbox.read().await?;
        ensure!(
            root.uid != 0
                && root.path.starts_with('/')
                && root.path.ends_with("/MingUploads")
                && root.path.len() <= 4096
                && !root.path.chars().any(char::is_control)
                && !root.path[1..]
                    .split('/')
                    .any(|part| matches!(part, "" | "." | ".."))
        );
        Ok((inbox, root))
    }

    async fn read<T: DeserializeOwned>(&mut self) -> Result<T> {
        let mut line = Vec::new();
        (&mut self.output)
            .take(32769)
            .read_until(b'\n', &mut line)
            .await?;
        ensure!(line.len() <= 32768 && line.last() == Some(&b'\n'));
        Ok(serde_json::from_slice(&line)?)
    }

    async fn write<T: DeserializeOwned>(&mut self, mut line: String) -> Result<T> {
        ensure!(line.len() < 65536 && !line.contains('\n'));
        line.push('\n');
        let child = self.child.as_mut().context("inbox closed")?;
        let stdin = child.stdin.as_mut().context("missing inbox stdin")?;
        stdin.write_all(line.as_bytes()).await?;
        self.read().await
    }

    pub(in crate::plugins::ming_terminal) async fn begin(
        &mut self,
        name: &str,
        size: u64,
        sha256: &str,
    ) -> Result<()> {
        let header = json!({"name": name, "size": size, "sha256": sha256});
        let offset: u64 = self.write(header.to_string()).await?;
        ensure!(offset == 0);
        Ok(())
    }

    pub(in crate::plugins::ming_terminal) async fn chunk(&mut self, data: String) -> Result<u64> {
        self.write(data).await
    }

    pub(in crate::plugins::ming_terminal) async fn commit(mut self) -> Result<String> {
        self.write("commit".into()).await
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // Send EOF synchronously, even when the peer task is aborted. Let
            // Files.close unlink the part before killing a wedged transport.
            child.stdin.take();
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    let _ = timeout(Duration::from_secs(2), child.wait()).await;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, sync::Arc};
    use tokio::sync::Semaphore;

    #[tokio::test]
    async fn no_privileged_login_or_shared_inbox() -> Result<()> {
        let home = tempfile::tempdir()?;
        let mut source = Source::prerecorded(&home, Arc::new(Semaphore::new(1)))?;
        let path = home.path().join("MingUploads");
        fs::create_dir(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        assert!(
            timeout(Duration::from_secs(12), Inbox::open(&source))
                .await?
                .is_err()
        );
        assert!(fs::read_dir(&path)?.next().is_none());
        source.target.login = "root".into();
        assert!(source.inbox_command().is_err());
        Ok(())
    }
}
