// A separate, non-interactive subsystem. No PTY, shell, batch script or local
// file name ever participates in the SSH command line.
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use uuid::Uuid;

use super::paths::printable;

mod client {
    include!("sftp/client.rs");
}
mod wire {
    include!("sftp/wire.rs");
}

mod read {
    include!("sftp/read.rs");
}
pub(super) use read::{Listing, RemoteFile, browse, download};

use wire::Session;

type Result<T> = std::result::Result<T, &'static str>;
const CANCELLED: &str = "上传已取消";
const TIMED_OUT: &str = "SFTP 操作超时";
const BLOCK: usize = 32 * 1024;

pub(crate) async fn upload(
    target: &str,
    port: u16,
    directory: &str,
    name: &str,
    data: &[u8],
    progress: impl FnMut(u64),
) -> Result<String> {
    let directory = validate(directory, name)?;
    let command = client::prepare(target, port).await?;
    transfer(command, directory, name, data, progress).await
}

fn validate<'a>(directory: &'a str, name: &str) -> Result<&'a str> {
    let directory = if directory.is_empty() { "." } else { directory };
    if !printable(directory) {
        return Err("远端目录无效");
    }
    if !valid_name(name) {
        return Err("文件名无效");
    }
    Ok(directory)
}

pub(super) fn valid_name(name: &str) -> bool {
    printable(name)
        && !name.trim().is_empty()
        && !matches!(name, "." | "..")
        && name.len() <= 255
        && !name.contains(['/', '\\', ':'])
}

// Each request for the next block acknowledges the previous one. None is an
// explicit EOF; dropping either channel is cancellation, never permission to
// commit a prefix. The worker owns only one block, not a copy of the file.
type Blocks = mpsc::Sender<(u64, oneshot::Sender<Option<Vec<u8>>>)>;

async fn transfer(
    mut cmd: Command,
    directory: &str,
    name: &str,
    data: &[u8],
    mut progress: impl FnMut(u64),
) -> Result<String> {
    let mut session = Session::start(&mut cmd).await?;
    let path = session.realpath(directory).await?;
    let dir = path.trim_end_matches('/');
    let destination = format!("{dir}/{name}");
    let temp = format!("{dir}/.neko-{}.part", Uuid::new_v4());
    if !printable(&destination) || !printable(&temp) {
        return Err("远端路径过长");
    }

    // From exclusive OPEN on, cancellation must not tear a frame in half or
    // lose an in-flight HANDLE. Let the worker finish that one bounded exchange
    // and clean up on the same connection, even if upload() is dropped.
    let (blocks, mut requests) = mpsc::channel(1);
    let worker = tokio::spawn(async move {
        if blocks.is_closed() {
            return Err(CANCELLED);
        }
        let handle = session.open(&temp).await?;
        let written = timeout(
            Duration::from_mins(15),
            write_blocks(&mut session, &handle, &blocks),
        )
        .await
        .unwrap_or(Err(TIMED_OUT));
        let closed = session.close(&handle).await;
        let result = match written.and(closed) {
            Ok(()) if blocks.is_closed() => Err(CANCELLED),
            Ok(()) => session.rename(&temp, &destination).await,
            Err(error) => Err(error),
        };
        if result.is_err() {
            // Only a confirmed exclusive OPEN gives us a path we may remove.
            // A lost RENAME reply is ambiguous: never remove the final name.
            let _ = timeout(Duration::from_secs(10), async {
                if session.connected() {
                    let _ = session.remove(&temp).await;
                }
                if !session.connected()
                    && let Ok(mut retry) = Session::start(&mut cmd).await
                {
                    let _ = retry.remove(&temp).await;
                    retry.finish().await;
                }
            })
            .await;
        }
        session.finish().await;
        result.map(|()| destination)
    });

    let mut chunks = data.chunks(BLOCK);
    while let Some((written, next)) = requests.recv().await {
        if written != 0 || data.is_empty() {
            progress(written);
        }
        if next.send(chunks.next().map(<[u8]>::to_vec)).is_err() {
            break;
        }
    }
    worker.await.map_err(|_| "SFTP 上传中断")?
}

async fn write_blocks(session: &mut Session, handle: &[u8], blocks: &Blocks) -> Result<()> {
    let mut offset = 0;
    loop {
        let (next, block) = oneshot::channel();
        blocks.send((offset, next)).await.map_err(|_| CANCELLED)?;
        let Some(data) = block.await.map_err(|_| CANCELLED)? else {
            return Ok(());
        };
        if blocks.is_closed() {
            return Err(CANCELLED);
        }
        session.write(handle, offset, &data).await?;
        offset += data.len() as u64;
    }
}

// Exercise the real OpenSSH subsystem over pipes. No client configuration,
// host, credentials or network are involved, even on a developer's machine.
#[cfg(all(test, unix))]
fn test_server(directory: &std::path::Path) -> Option<impl Fn() -> Command + '_> {
    let server = [
        "/usr/lib/openssh/sftp-server",
        "/usr/lib/ssh/sftp-server",
        "/usr/libexec/openssh/sftp-server",
        "/usr/libexec/sftp-server",
    ]
    .into_iter()
    .find(|path| std::path::Path::new(path).is_file())?;
    Some(move || {
        let mut command = Command::new(server);
        command.env_clear().current_dir(directory);
        command
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_single_printable_leaf_names_are_accepted() {
        for name in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a\0b",
            "a\nb",
            "a\u{202e}b",
            &"z".repeat(256),
        ] {
            assert!(validate("", name).is_err());
        }
        assert_eq!(validate("", "file"), Ok("."));
        assert_eq!(validate("dir /a", " file"), Ok("dir /a"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn openssh_subsystem_commits_without_clobbering() {
        use std::{fs, path::Path};

        let dir = tempfile::tempdir().unwrap();
        let Some(command) = test_server(dir.path()) else {
            return;
        };
        let name = "a '$(literal) 文件";
        let body = vec![0xff; BLOCK + 1];
        let mut progress = Vec::new();
        let path = transfer(command(), ".", name, &body, |n| progress.push(n))
            .await
            .unwrap();
        assert_eq!(
            Path::new(&path),
            dir.path().canonicalize().unwrap().join(name)
        );
        assert_eq!(progress, [BLOCK as u64, body.len() as u64]);
        assert!(
            transfer(command(), ".", name, b"other", |_| {})
                .await
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), body);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
