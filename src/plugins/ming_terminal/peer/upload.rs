//! Stop-and-wait uploads. The peer select loop owns (and can drop) the only
//! outstanding operation; helper I/O never waits in a PTY request handler.
use super::{Attached, Command, Grant, Message, Permission, Source};
use crate::plugins::ming_terminal::source::{Inbox, Root};
use anyhow::{Result, ensure};
use futures::future::BoxFuture;
use neko_remoted_protocol::{FILE_CHUNK, decode};
use std::{
    future::{pending, poll_fn},
    task::Poll,
    time::Duration,
};
use tokio::time::timeout;

const MAX_FILE: u64 = 64 * 1024 * 1024;
const OPERATION: Duration = Duration::from_secs(12);

fn valid_header(name: &str, size: u64, sha256: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 255
        && !matches!(name, "." | ".." | ".neko-remoted-v1")
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
        && size <= MAX_FILE
        && sha256.len() == 64
        && sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone)]
struct Permit {
    number: u64,
    grant: Grant,
    source: Source,
    controller: String,
}

impl Permit {
    fn current(&self) -> bool {
        self.number != 0
            && self.grant.permission == Permission::Upload
            && self.grant.operate()
            && self.source.controlled_by(&self.controller)
    }

    // The owner may revoke the pairing and local input may take control while
    // deployment, login and pinned pane validation is in progress.
    async fn validate(&self) -> Result<()> {
        ensure!(self.current());
        self.source.validate().await?;
        ensure!(self.current());
        Ok(())
    }
}

struct Transfer {
    inbox: Inbox,
    name: String,
    size: u64,
    offset: u64,
    sha256: String,
}

impl Transfer {
    async fn chunk(mut self, permit: Permit, offset: u64, data: String) -> Result<Reply> {
        let count = decode(&data, FILE_CHUNK)?.len() as u64;
        ensure!(offset == self.offset && count > 0 && count <= self.size - offset);
        permit.validate().await?;
        self.offset = self.inbox.chunk(data).await?;
        ensure!(self.offset == offset + count);
        Ok(Reply::Progress(self))
    }

    async fn commit(self, permit: Permit, root: Root) -> Result<Reply> {
        ensure!(self.offset == self.size);
        permit.validate().await?;
        let sha256 = self.inbox.commit().await?;
        ensure!(sha256 == self.sha256);
        Ok(Reply::Done {
            path: format!("{}/{}", root.path, self.name),
            sha256,
        })
    }
}

enum Reply {
    Ready(Inbox, Root),
    Progress(Transfer),
    Done { path: String, sha256: String },
}

enum Phase {
    Idle(Option<Inbox>),
    Active(u64, Transfer),
    Busy(u64, BoxFuture<'static, Result<Reply>>),
}

impl Phase {
    fn busy(id: u64, job: impl Future<Output = Result<Reply>> + Send + 'static) -> Self {
        Self::Busy(id, Box::pin(async move { timeout(OPERATION, job).await? }))
    }

    fn owns(&self, id: u64) -> bool {
        id != 0 && matches!(self, Self::Active(n, _) | Self::Busy(n, _) if *n == id)
    }
}

struct Lease {
    permit: Permit,
    root: Option<Root>,
    phase: Phase,
}

impl Lease {
    fn new(permit: Permit) -> Self {
        let probe = permit.clone();
        // Zero is reserved internally for probing the login and pinned inbox.
        let phase = Phase::busy(0, async move {
            probe.validate().await?;
            let (inbox, root) = Inbox::open(&probe.source).await?;
            probe.validate().await?;
            Ok(Reply::Ready(inbox, root))
        });
        Self {
            permit,
            root: None,
            phase,
        }
    }

    fn submit(&mut self, id: u64, command: Command) -> Result<()> {
        let Some(root) = self.root.clone() else {
            anyhow::bail!("inbox unavailable")
        };
        let permit = self.permit.clone();
        if let Command::UploadBegin {
            name, size, sha256, ..
        } = command
        {
            ensure!(valid_header(&name, size, &sha256));
            let Phase::Idle(inbox) = &mut self.phase else {
                anyhow::bail!("upload busy")
            };
            let inbox = inbox.take();
            self.phase = Phase::busy(id, async move {
                permit.validate().await?;
                let mut inbox = if let Some(inbox) = inbox {
                    inbox
                } else {
                    let (inbox, current) = Inbox::open(&permit.source).await?;
                    ensure!(current == root);
                    permit.validate().await?;
                    inbox
                };
                inbox.begin(&name, size, &sha256).await?;
                Ok(Reply::Progress(Transfer {
                    inbox,
                    name,
                    size,
                    offset: 0,
                    sha256,
                }))
            });
            return Ok(());
        }
        ensure!(self.phase.owns(id));
        let phase = std::mem::replace(&mut self.phase, Phase::Idle(None));
        if matches!(command, Command::UploadCancel { .. }) {
            return Ok(()); // Drop even an in-flight operation, closing stdin.
        }
        let Phase::Active(_, transfer) = phase else {
            anyhow::bail!("await upload progress")
        };
        self.phase = match command {
            Command::UploadChunk { offset, data, .. } => {
                Phase::busy(id, transfer.chunk(permit, offset, data))
            }
            Command::UploadCommit { .. } => Phase::busy(id, transfer.commit(permit, root)),
            _ => anyhow::bail!("expected upload request"),
        };
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Uploads {
    // Connection scoped: releasing control never makes an id reusable.
    last: u64,
    lease: Option<Lease>,
}

impl Uploads {
    pub(super) fn acquire(&mut self, number: u64, pane: &Attached, grant: &Grant) {
        self.release();
        if grant.permission == Permission::Upload
            && grant.operate()
            && pane.controls()
            && let Some((source, controller)) = pane.controller()
        {
            self.lease = Some(Lease::new(Permit {
                number,
                grant: grant.clone(),
                source,
                controller,
            }));
        }
    }

    pub(super) fn release(&mut self) {
        self.lease = None;
    }

    pub(super) fn request(&mut self, command: Command) -> Option<Message> {
        let (claimed, id) = match &command {
            Command::UploadBegin { lease, id, .. }
            | Command::UploadChunk { lease, id, .. }
            | Command::UploadCommit { lease, id }
            | Command::UploadCancel { lease, id } => (*lease, *id),
            _ => return None,
        };
        let failed = Some(Message::UploadFailed { id });
        let begin = matches!(command, Command::UploadBegin { .. });
        let fresh = id > self.last;
        if begin && fresh {
            self.last = id;
        }
        let Some(lease) = &mut self.lease else {
            return failed;
        };
        if !lease.permit.current() {
            self.release();
            return failed;
        }
        if id == 0
            || claimed != lease.permit.number
            || (begin && !fresh)
            || lease.submit(id, command).is_err()
        {
            if lease.phase.owns(id) {
                lease.phase = Phase::Idle(None);
            }
            return failed;
        }
        None
    }

    pub(super) async fn next(&mut self) -> Option<Message> {
        let Some(lease) = &mut self.lease else {
            return pending().await;
        };
        let Phase::Busy(id, job) = &mut lease.phase else {
            return pending().await;
        };
        let id = *id;
        // A local takeover can also occur while the helper pipe is blocked.
        // Don't resume a pending write on the old lease, even before the tick.
        let reply = poll_fn(|cx| {
            if !lease.permit.current() {
                return Poll::Ready(None);
            }
            job.as_mut().poll(cx).map(Some)
        })
        .await;
        lease.phase = Phase::Idle(None);
        let Some(reply) = reply.filter(|_| lease.permit.current()) else {
            self.release();
            return None;
        };
        match reply {
            Ok(Reply::Ready(inbox, root)) => {
                lease.root = Some(root);
                lease.phase = Phase::Idle(Some(inbox));
                Some(Message::UploadReady {
                    lease: lease.permit.number,
                })
            }
            Ok(Reply::Progress(transfer)) => {
                let offset = transfer.offset;
                lease.phase = Phase::Active(id, transfer);
                Some(Message::UploadProgress { id, offset })
            }
            Ok(Reply::Done { path, sha256 }) => Some(Message::UploadDone { id, path, sha256 }),
            Err(_) if id == 0 => {
                self.release();
                None
            }
            Err(_) => Some(Message::UploadFailed { id }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_FILE, valid_header};

    #[test]
    fn one_bounded_basename_and_lowercase_digest() {
        let hex = "0123456789abcdef".repeat(4);
        assert!(valid_header("数据.bin", 0, &hex));
        assert!(valid_header(&"x".repeat(255), MAX_FILE, &hex));
        assert!(!valid_header("x", MAX_FILE + 1, &hex));
        for invalid in [
            "",
            "  ",
            ".",
            "..",
            ".neko-remoted-v1",
            "/x",
            "a/b",
            "a\\b",
            "a\0",
            "a\r\nb",
            "a\x7f",
            "a\u{85}",
            &"数".repeat(86),
        ] {
            assert!(!valid_header(invalid, 0, &hex), "{invalid:?}");
        }
        for invalid in [
            &hex[..63],
            &hex.to_uppercase(),
            &"g".repeat(64),
            &"a".repeat(65),
        ] {
            assert!(!valid_header("x", 0, invalid));
        }
    }
}
