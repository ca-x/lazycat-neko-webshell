//! One stop-and-wait upload on this attachment. No paths, capabilities or
//! bytes migrate to a subsequent lease. A progress frame is not a commit.
use crate::files::Request;
use neko_direct::{Command, Message};
use neko_remoted_protocol::{FILE_CHUNK, encode};
use tokio::time::{Duration, Instant, sleep_until};

struct Active {
    file: Request,
    sent: usize,
    acknowledged: bool,
    committing: bool,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Upload {
    id: u64,
    active: Option<Active>,
}
const TIMEOUT: Duration = Duration::from_secs(30);

impl Upload {
    pub(super) fn reset(&mut self) {
        self.active = None;
    }
    pub(super) fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn can_send(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| a.acknowledged || !a.file.active() || a.deadline <= Instant::now())
    }
    pub(super) fn begin(&mut self, file: Request, lease: u64) -> Option<Command> {
        if lease == 0 || file.lease != lease || !file.active() || self.busy() {
            return None;
        }
        self.id = self.id.checked_add(1)?;
        let cmd = Command::UploadBegin {
            lease,
            id: self.id,
            name: file.name.clone(),
            size: file.bytes.len() as u64,
            sha256: file.digest.clone(),
        };
        self.active = Some(Active {
            file,
            sent: 0,
            acknowledged: false,
            committing: false,
            deadline: Instant::now() + TIMEOUT,
        });
        Some(cmd)
    }
    pub(super) async fn ready(&self) {
        let Some(active) = self.active.as_ref() else {
            return std::future::pending().await;
        };
        if !active.acknowledged {
            tokio::select! { _ = active.file.cancelled() => (), _ = sleep_until(active.deadline) => () }
        }
    }
    pub(super) fn next(&mut self, lease: u64) -> Option<Command> {
        let active = self.active.as_mut()?;
        if lease == 0 || active.file.lease != lease {
            self.reset();
            return None;
        }
        let id = self.id;
        if !active.file.active() || Instant::now() >= active.deadline {
            active.file.complete(Err("远端未确认，请核对目标文件"));
            self.reset();
            return Some(Command::UploadCancel { lease, id });
        }
        if !active.acknowledged || active.committing {
            return None;
        }
        active.acknowledged = false;
        active.deadline = Instant::now() + TIMEOUT;
        let offset = active.sent;
        if offset == active.file.bytes.len() {
            active.committing = true;
            Some(Command::UploadCommit { lease, id })
        } else {
            active.sent = (offset + FILE_CHUNK).min(active.file.bytes.len());
            let data = encode(&active.file.bytes[offset..active.sent]);
            Some(Command::UploadChunk {
                lease,
                id,
                offset: offset as u64,
                data,
            })
        }
    }
    pub(super) fn receive(&mut self, msg: Message) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let result = match msg {
            Message::UploadProgress { id, offset } if id == self.id => {
                if active.committing || active.acknowledged || offset != active.sent as u64 {
                    active
                        .file
                        .complete(Err("远端确认的偏移不匹配，已停止上传"));
                    active.deadline = Instant::now(); // cancel before sending any further bytes
                    return;
                }
                active.acknowledged = true;
                active.file.progress(offset);
                return;
            }
            Message::UploadDone { id, path, sha256 } if id == self.id => {
                if active.committing
                    && sha256 == active.file.digest
                    && inbox_path(&path, &active.file.name)
                {
                    Ok(path)
                } else {
                    Err("上传结果校验失败，请检查远端文件")
                }
            }
            Message::UploadFailed { id } if id == self.id => {
                Err("上传失败，请检查目录权限或同名文件")
            }
            _ => return, // late acknowledgement for an already retired upload
        };
        active.file.complete(result);
        self.reset();
    }
}

// The owner can name its login home, but only a canonical path in its
// dedicated inbox can be presented as the result of this particular upload.
fn inbox_path(path: &str, name: &str) -> bool {
    let Some(relative) = path.strip_prefix('/') else {
        return false;
    };
    let mut components = relative.rsplit('/');
    components.next() == Some(name)
        && components.next() == Some("MingUploads")
        && components.all(|part| !matches!(part, "" | "." | ".."))
}

#[cfg(test)]
#[test]
fn committed_path_must_match_the_inbox_and_original_basename() {
    assert!(inbox_path("/home/a/MingUploads/a b", "a b"));
    for path in [
        "MingUploads/a",
        "/home/a/a",
        "/home/a/MingUploads/b",
        "/../MingUploads/a",
        "//MingUploads/a",
        "/home/./MingUploads/a",
    ] {
        assert!(!inbox_path(path, "a"), "{path}");
    }
}
