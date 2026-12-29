use super::*;
use neko_remoted_protocol::FILE_CHUNK;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
};
use tempfile::TempDir;

struct Share {
    h: Harness,
    host: [u8; 32],
    home: TempDir,
    validation: Arc<Semaphore>,
}

impl Share {
    async fn new(permission: Permission) -> Result<Self> {
        let home = tempfile::tempdir()?;
        let validation = Arc::new(Semaphore::new(1));
        let h = Harness {
            access: Access::new()?,
            source: Source::prerecorded(&home, Arc::clone(&validation))?,
            viewer: Identity::generate()?,
            binding: TerminalBinding {
                device: [1; 16],
                lease: [2; 16],
            },
            mesh: false,
        };
        let (host, request) = h.pair().await?;
        h.access.decide(&request, Some(permission))?;
        assert_eq!(
            h.access.snapshot()["paired"]["files"],
            permission == Permission::Upload
        );
        Ok(Self {
            h,
            host,
            home,
            validation,
        })
    }

    fn inbox(&self) -> PathBuf {
        self.home.path().join("MingUploads")
    }

    async fn clean(&self) -> Result<()> {
        let stage = self.inbox().join(".neko-remoted-v1");
        timeout(Duration::from_secs(3), async {
            while fs::read_dir(&stage)?.next().is_some() {
                time::sleep(Duration::from_millis(10)).await;
            }
            Ok(())
        })
        .await?
    }

    async fn attach(&self) -> Result<(Client, JoinHandle<Result<()>>)> {
        self.h.attach_version(&self.host, true, true).await
    }
}

async fn reply(client: &mut Client) -> Result<Message> {
    // A cold helper can take longer than a ping on a loaded CI worker.
    timeout(IDLE, client.recv()).await?
}

async fn ready(client: &mut Client) -> Result<u64> {
    let lease = control(client, true).await?;
    assert!(matches!(reply(client).await?, Message::UploadReady { lease: n } if n == lease));
    Ok(lease)
}

fn digest(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn begin(lease: u64, id: u64, name: &str, data: &[u8]) -> Command {
    Command::UploadBegin {
        lease,
        id,
        name: name.into(),
        size: data.len() as u64,
        sha256: digest(data),
    }
}

async fn progress(client: &mut Client, request: Command, id: u64, offset: u64) -> Result<()> {
    client.send(request).await?;
    assert!(
        matches!(reply(client).await?, Message::UploadProgress { id: n, offset: o } if (n, o) == (id, offset))
    );
    Ok(())
}

async fn failed(client: &mut Client, request: Command, id: u64) -> Result<()> {
    client.send(request).await?;
    assert!(matches!(reply(client).await?, Message::UploadFailed { id: n } if n == id));
    Ok(())
}

async fn ping(client: &mut Client) -> Result<()> {
    client.send(Command::Ping {}).await?;
    assert!(matches!(
        timeout(Duration::from_secs(3), client.recv()).await??,
        Message::Pong {}
    ));
    Ok(())
}

#[tokio::test]
async fn only_nt2c_with_an_explicit_grant_and_safe_inbox_gets_ready() -> Result<()> {
    let share = Share::new(Permission::Operate).await?;
    let (mut client, task) = share.attach().await?;
    let lease = control(&mut client, true).await?;
    failed(&mut client, begin(lease, 1, "denied", b""), 1).await?;
    ping(&mut client).await?;
    assert!(!share.inbox().exists());
    share.h.access.revoke();
    task.await??;

    let share = Share::new(Permission::Upload).await?;
    let (mut legacy, task) = share.h.attach(&share.host, true).await?;
    let lease = control(&mut legacy, true).await?;
    // Even a stray new command must not elicit an NT2C record on NT1C.
    legacy.send(begin(lease, 1, "unnegotiated", b"")).await?;
    assert!(
        timeout(Duration::from_millis(150), legacy.recv())
            .await
            .is_err()
    );
    ping(&mut legacy).await?;
    assert!(!share.inbox().exists());
    drop(legacy);
    assert!(task.await?.is_err());

    let outside = share.home.path().join("other");
    fs::create_dir(&outside)?;
    symlink(&outside, share.inbox())?;
    let (mut client, task) = share.attach().await?;
    failed(&mut client, begin(0, 1, "denied", b""), 1).await?;
    let lease = control(&mut client, true).await?;
    assert!(
        timeout(Duration::from_millis(200), client.recv())
            .await
            .is_err()
    );
    failed(&mut client, begin(lease, 2, "denied", b""), 2).await?;
    ping(&mut client).await?;
    assert!(fs::read_dir(outside)?.next().is_none());
    share.h.access.revoke();
    task.await??;
    Ok(())
}

#[tokio::test]
async fn explicit_commit_checks_digest_and_never_clobbers() -> Result<()> {
    let share = Share::new(Permission::Upload).await?;
    let (mut client, task) = share.attach().await?;
    let lease = ready(&mut client).await?;
    let data = vec![0xff; FILE_CHUNK + 3];
    let name = "a '中文 $().bin";
    let target = share.inbox().join(name);
    failed(&mut client, begin(lease, 0, name, &data), 0).await?;
    progress(&mut client, begin(lease, 1, name, &data), 1, 0).await?;
    failed(&mut client, begin(lease, 2, "busy", b""), 2).await?;
    for (i, part) in data.chunks(FILE_CHUNK).enumerate() {
        let offset = (i * FILE_CHUNK) as u64;
        let request = Command::UploadChunk {
            lease,
            id: 1,
            offset,
            data: encode(part),
        };
        progress(&mut client, request, 1, offset + part.len() as u64).await?;
        assert!(!target.exists());
    }
    client.send(Command::UploadCommit { lease, id: 1 }).await?;
    assert!(
        matches!(reply(&mut client).await?, Message::UploadDone { id: 1, path, sha256 }
        if Path::new(&path) == target && sha256 == digest(&data))
    );
    assert_eq!(fs::read(&target)?, data);
    assert_eq!(target.metadata()?.permissions().mode() & 0o777, 0o600);
    assert_eq!(
        share.inbox().metadata()?.permissions().mode() & 0o777,
        0o700
    );
    failed(&mut client, begin(lease, 1, "replay", b""), 1).await?;
    progress(&mut client, begin(lease, 3, name, b""), 3, 0).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 3 }, 3).await?;
    assert_eq!(fs::read(&target)?, data);
    symlink(&target, share.inbox().join("alias"))?;
    progress(&mut client, begin(lease, 4, "alias", b""), 4, 0).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 4 }, 4).await?;
    assert_eq!(fs::read(&target)?, data);
    progress(&mut client, begin(lease, 5, "wrong-digest", b"a"), 5, 0).await?;
    let chunk = Command::UploadChunk {
        lease,
        id: 5,
        offset: 0,
        data: encode(b"b"),
    };
    progress(&mut client, chunk, 5, 1).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 5 }, 5).await?;
    assert!(!share.inbox().join("wrong-digest").exists());
    progress(&mut client, begin(lease, 6, "empty", b""), 6, 0).await?;
    client.send(Command::UploadCommit { lease, id: 6 }).await?;
    assert!(matches!(
        reply(&mut client).await?,
        Message::UploadDone { id: 6, .. }
    ));
    share.clean().await?;
    ping(&mut client).await?;
    share.h.access.revoke();
    task.await??;
    Ok(())
}

#[tokio::test]
async fn read_only_viewer_cannot_request_a_transfer() -> Result<()> {
    let share = Share::new(Permission::View).await?;
    let (mut client, task) = share.h.attach_version(&share.host, false, true).await?;
    failed(&mut client, begin(1, 1, "denied", b""), 1).await?;
    ping(&mut client).await?;
    assert!(!share.inbox().exists());
    share.h.access.revoke();
    task.await??;
    Ok(())
}

#[tokio::test]
async fn malformed_requests_cancel_only_the_file_and_input_still_works() -> Result<()> {
    let share = Share::new(Permission::Upload).await?;
    let (mut client, task) = share.attach().await?;
    let lease = ready(&mut client).await?;
    failed(&mut client, begin(lease, 1, "../outside", b""), 1).await?;
    failed(&mut client, begin(lease, 1, "retry", b""), 1).await?;
    for (id, offset, data) in [
        (2, u64::MAX, encode(b"a")),
        (3, 0, String::new()),
        (4, 0, "YQ==".into()),
        (5, 0, encode(b"ab")),
        (6, 0, encode(&vec![0; FILE_CHUNK + 1])),
    ] {
        progress(&mut client, begin(lease, id, "file", b"a"), id, 0).await?;
        let chunk = Command::UploadChunk {
            lease,
            id,
            offset,
            data,
        };
        failed(&mut client, chunk, id).await?;
        failed(&mut client, Command::UploadCommit { lease, id }, id).await?;
    }
    progress(&mut client, begin(lease, 7, "file", b"a"), 7, 0).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 7 }, 7).await?;
    progress(&mut client, begin(lease, 8, "file", b""), 8, 0).await?;
    failed(&mut client, Command::UploadCommit { lease: 0, id: 8 }, 8).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 8 }, 8).await?;
    progress(&mut client, begin(lease, 9, "file", b""), 9, 0).await?;
    client.send(Command::UploadCancel { lease, id: 9 }).await?;
    ping(&mut client).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 9 }, 9).await?;
    share.clean().await?;
    assert!(!share.home.path().join("outside").exists());
    assert!(!share.inbox().join("file").exists());
    // The prerecorded bridge emits a binary output frame on its first input.
    client
        .send(Command::Input {
            lease,
            data: encode(b"x"),
        })
        .await?;
    assert!(matches!(reply(&mut client).await?, Message::Screen(Frame {
        event: Event::Output { data }, ..
    }) if data == encode(b"still live")));
    share.h.access.revoke();
    task.await??;
    Ok(())
}

#[tokio::test]
async fn release_and_takeover_interrupt_validation_without_blocking_the_peer() -> Result<()> {
    let share = Share::new(Permission::Upload).await?;
    let (mut client, task) = share.attach().await?;
    let first = ready(&mut client).await?;
    progress(&mut client, begin(first, 1, "file", b""), 1, 0).await?;
    let blocked = share.validation.acquire().await?;
    client
        .send(Command::UploadCommit {
            lease: first,
            id: 1,
        })
        .await?;
    ping(&mut client).await?;
    assert_eq!(
        timeout(Duration::from_secs(3), control(&mut client, false)).await??,
        0
    );
    drop(blocked);
    share.clean().await?;
    let lease = ready(&mut client).await?;
    assert_ne!(lease, first);
    failed(&mut client, begin(lease, 1, "reused", b""), 1).await?;
    failed(&mut client, begin(first, 2, "stale", b""), 2).await?;
    progress(&mut client, begin(lease, 3, "file", b""), 3, 0).await?;
    let blocked = share.validation.acquire().await?;
    client.send(Command::UploadCommit { lease, id: 3 }).await?;
    ping(&mut client).await?;
    share.h.source.preempt()?;
    drop(blocked);
    assert!(matches!(
        reply(&mut client).await?,
        Message::Access {
            operate: true,
            lease: 0
        }
    ));
    share.clean().await?;
    assert!(!share.inbox().join("file").exists());
    ping(&mut client).await?;
    share.h.access.revoke();
    task.await??;
    Ok(())
}

#[tokio::test]
async fn disconnect_and_revocation_discard_parts_and_connection_state() -> Result<()> {
    let share = Share::new(Permission::Upload).await?;
    let (mut client, task) = share.attach().await?;
    let lease = ready(&mut client).await?;
    progress(&mut client, begin(lease, 1, "file", b"body"), 1, 0).await?;
    let chunk = Command::UploadChunk {
        lease,
        id: 1,
        offset: 0,
        data: encode(b"body"),
    };
    progress(&mut client, chunk, 1, 4).await?;
    drop(client);
    assert!(task.await?.is_err());
    share.clean().await?;
    let (mut client, task) = share.attach().await?;
    let lease = ready(&mut client).await?;
    failed(&mut client, Command::UploadCommit { lease, id: 1 }, 1).await?;
    progress(&mut client, begin(lease, 1, "file", b""), 1, 0).await?;
    let blocked = share.validation.acquire().await?;
    client.send(Command::UploadCommit { lease, id: 1 }).await?;
    ping(&mut client).await?;
    share.h.access.revoke();
    task.await??;
    drop(blocked);
    share.clean().await?;
    assert!(!share.inbox().join("file").exists());
    assert!(client.recv().await.is_err());
    Ok(())
}

#[tokio::test]
async fn revalidate_source_on_every_chunk_and_before_commit() -> Result<()> {
    for commit in [false, true] {
        let share = Share::new(Permission::Upload).await?;
        let (mut client, task) = share.attach().await?;
        let lease = ready(&mut client).await?;
        let body: &[u8] = if commit { b"" } else { b"a" };
        progress(&mut client, begin(lease, 1, "file", body), 1, 0).await?;
        share.validation.close();
        let request = if commit {
            Command::UploadCommit { lease, id: 1 }
        } else {
            Command::UploadChunk {
                lease,
                id: 1,
                offset: 0,
                data: encode(body),
            }
        };
        failed(&mut client, request, 1).await?;
        share.clean().await?;
        assert!(!share.inbox().join("file").exists());
        ping(&mut client).await?;
        share.h.access.revoke();
        task.await??;
    }
    Ok(())
}

#[tokio::test]
async fn replacing_the_inbox_does_not_redirect_a_lease() -> Result<()> {
    let share = Share::new(Permission::Upload).await?;
    let (mut client, task) = share.attach().await?;
    let lease = ready(&mut client).await?;
    progress(&mut client, begin(lease, 1, "file", b""), 1, 0).await?;
    let old = share.home.path().join("old");
    fs::rename(share.inbox(), &old)?;
    fs::create_dir(share.inbox())?;
    fs::set_permissions(share.inbox(), fs::Permissions::from_mode(0o700))?;
    failed(&mut client, Command::UploadCommit { lease, id: 1 }, 1).await?;
    failed(&mut client, begin(lease, 2, "file", b""), 2).await?;
    assert!(!old.join("file").exists());
    assert!(!share.inbox().join("file").exists());
    ping(&mut client).await?;
    share.h.access.revoke();
    task.await??;
    Ok(())
}
