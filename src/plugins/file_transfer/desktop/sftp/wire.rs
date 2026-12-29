// SFTP v3 only. One outstanding request, one bounded response. Never treat
// server-supplied text (including STATUS messages) as a user-facing error.
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::timeout;

use super::{Result, TIMED_OUT, printable};

const INIT: u8 = 1;
const VERSION: u8 = 2;
const OPEN: u8 = 3;
const CLOSE: u8 = 4;
const READ: u8 = 5;
const WRITE: u8 = 6;
const LSTAT: u8 = 7;
const FSTAT: u8 = 8;
const OPENDIR: u8 = 11;
const READDIR: u8 = 12;
const REMOVE: u8 = 13;
const MKDIR: u8 = 14;
const REALPATH: u8 = 16;
const RENAME: u8 = 18;
const STATUS: u8 = 101;
const HANDLE: u8 = 102;
const DATA: u8 = 103;
const NAME: u8 = 104;
const ATTRS: u8 = 105;

const INVALID: &str = "SFTP 响应无效";
const DISCONNECTED: &str = "SFTP 连接中断";
const LOGIN: &str = "SFTP 连接失败，请检查主机密钥和免密登录";
const MAX_PACKET: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Attrs {
    pub size: Option<u64>,
    pub mode: Option<u32>,
    pub modified: Option<u32>,
}

fn handle(fields: &mut Fields<'_>) -> Result<Vec<u8>> {
    let bytes = fields.string()?;
    if !(1..=256).contains(&bytes.len()) {
        return Err(INVALID);
    }
    Ok(bytes.to_vec())
}

pub(super) struct Session {
    child: Option<Child>,
    id: u32,
}

impl Session {
    pub(super) async fn start(cmd: &mut Command) -> Result<Self> {
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "无法启动系统 SSH")?;
        let mut session = Self {
            child: Some(child),
            id: 0,
        };
        session
            .request(Packet::new(INIT), VERSION, LOGIN, |fields| {
                // VERSION can advertise extension name/data pairs. Use none.
                while !fields.0.is_empty() {
                    fields.string()?;
                    fields.string()?;
                }
                Ok(())
            })
            .await
            .map_err(|err| if err == DISCONNECTED { LOGIN } else { err })?;
        Ok(session)
    }

    pub(super) fn connected(&self) -> bool {
        self.child.is_some()
    }

    // wait() closes the input pipe. Reap a cooperating client normally;
    // kill_on_drop remains the fallback. Only RENAME's reply decides success.
    pub(super) async fn finish(self) {
        if let Some(mut child) = self.child {
            let _ = timeout(Duration::from_secs(1), child.wait()).await;
        }
    }

    pub(super) async fn realpath(&mut self, directory: &str) -> Result<String> {
        let mut packet = Packet::new(REALPATH);
        packet.string(directory.as_bytes());
        self.request(packet, NAME, "找不到远端目录或无权限", |fields| {
            if fields.number()? != 1 {
                return Err(INVALID);
            }
            let path = std::str::from_utf8(fields.string()?).map_err(|_| INVALID)?;
            if !printable(path)
                || !path.starts_with('/')
                || path.contains('\\')
                || path.contains("//")
                || path.split('/').any(|part| matches!(part, "." | ".."))
            {
                return Err("远端目录不是有效的绝对路径");
            }
            fields.string()?; // longname
            fields.attrs()?;
            Ok(path.to_owned())
        })
        .await
    }

    pub(super) async fn mkdir(&mut self, path: &str) -> Result<()> {
        // v3 MKDIR is exclusive: no shell, parent creation, chmod or overwrite.
        let mut packet = Packet::new(MKDIR);
        packet.string(path.as_bytes());
        packet.number(0x04); // ATTR_PERMISSIONS
        packet.number(0o700);
        let result = self
            .status(packet, "无法创建目录，目标已存在或无权限")
            .await;
        if !self.connected() {
            return Err("未确认创建结果，请刷新目录核对");
        }
        result
    }

    pub(super) async fn open(&mut self, temp: &str) -> Result<Vec<u8>> {
        let mut packet = Packet::new(OPEN);
        packet.string(temp.as_bytes());
        packet.number(0x02 | 0x08 | 0x20); // WRITE | CREAT | EXCL, never TRUNC
        packet.number(0x04); // ATTR_PERMISSIONS
        packet.number(0o600);
        self.request(packet, HANDLE, "无法创建远端临时文件", handle)
            .await
    }

    pub(super) async fn write(&mut self, handle: &[u8], offset: u64, data: &[u8]) -> Result<()> {
        let mut packet = Packet::new(WRITE);
        packet.string(handle);
        packet.0.extend_from_slice(&offset.to_be_bytes());
        packet.string(data);
        self.status(packet, "写入远端文件失败").await
    }

    pub(super) async fn close(&mut self, handle: &[u8]) -> Result<()> {
        let mut packet = Packet::new(CLOSE);
        packet.string(handle);
        self.status(packet, "关闭远端文件失败").await
    }

    pub(super) async fn rename(&mut self, temp: &str, destination: &str) -> Result<()> {
        // Plain v3 RENAME must fail on an existing destination. In particular,
        // do not use posix-rename@openssh.com, which replaces it.
        let mut packet = Packet::new(RENAME);
        packet.string(temp.as_bytes());
        packet.string(destination.as_bytes());
        let result = self.status(packet, "无法提交，目标已存在或无权限").await;
        if !self.connected() {
            return Err("未确认上传结果，请检查远端文件");
        }
        result
    }

    pub(super) async fn remove(&mut self, temp: &str) -> Result<()> {
        let mut packet = Packet::new(REMOVE);
        packet.string(temp.as_bytes());
        self.status(packet, "远端临时文件清理失败").await
    }

    async fn status(&mut self, packet: Packet, error: &'static str) -> Result<()> {
        self.request(packet, STATUS, error, |_| Ok(())).await
    }

    async fn request<T>(
        &mut self,
        packet: Packet,
        expected: u8,
        error: &'static str,
        parse: fn(&mut Fields<'_>) -> Result<T>,
    ) -> Result<T> {
        self.request_or_eof(packet, expected, error, parse)
            .await?
            .ok_or(INVALID)
    }

    async fn request_or_eof<T>(
        &mut self,
        mut packet: Packet,
        expected: u8,
        error: &'static str,
        parse: fn(&mut Fields<'_>) -> Result<T>,
    ) -> Result<Option<T>> {
        let kind = packet.0[4];
        // A cancelled, partial or malformed exchange retires the entire pipe.
        // Restore it only after validating a complete response, including on
        // a well-formed, nonzero STATUS (so CLOSE/REMOVE can still follow).
        let mut child = self.child.take().ok_or(DISCONNECTED)?;
        let id = if expected == VERSION {
            3 // INIT and VERSION carry the protocol version instead of an id
        } else {
            self.id = self.id.checked_add(1).ok_or(INVALID)?;
            self.id
        };
        let request = packet.finish(id)?;
        let response = timeout(Duration::from_secs(30), exchange(&mut child, request, kind))
            .await
            .map_err(|_| TIMED_OUT)??;
        let mut fields = Fields(&response[1..]);
        if fields.number()? != id {
            return Err(INVALID);
        }
        if response[0] == STATUS {
            let code = fields.number()?;
            fields.string()?; // error text
            fields.string()?; // language tag
            if code > 8 || !fields.0.is_empty() {
                return Err(INVALID);
            }
            if code == 1 && matches!(kind, READDIR | READ) {
                // SSH_FX_EOF
                self.child = Some(child);
                return Ok(None);
            }
            if code != 0 {
                self.child = Some(child);
                return Err(error);
            }
        }
        if response[0] != expected {
            return Err(INVALID);
        }
        let value = parse(&mut fields)?;
        if !fields.0.is_empty() {
            return Err(INVALID);
        }
        self.child = Some(child);
        Ok(Some(value))
    }
}

async fn exchange(child: &mut Child, request: &[u8], kind: u8) -> Result<Vec<u8>> {
    let input = child.stdin.as_mut().ok_or(DISCONNECTED)?;
    let output = child.stdout.as_mut().ok_or(DISCONNECTED)?;
    input.write_all(request).await.map_err(|_| DISCONNECTED)?;
    input.flush().await.map_err(|_| DISCONNECTED)?;
    let len = output.read_u32().await.map_err(|_| DISCONNECTED)? as usize;
    // READDIR may batch many long file names in one NAME packet.
    let max = if kind == READDIR {
        256 * 1024
    } else {
        MAX_PACKET
    };
    if !(5..=max).contains(&len) {
        return Err(INVALID);
    }
    let mut buf = vec![0; len];
    output
        .read_exact(&mut buf)
        .await
        .map_err(|_| DISCONNECTED)?;
    Ok(buf)
}

struct Packet(Vec<u8>);

impl Packet {
    fn new(kind: u8) -> Self {
        // Reserve the length and request id (or protocol version).
        Self(vec![0, 0, 0, 0, kind, 0, 0, 0, 0])
    }

    fn number(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_be_bytes());
    }

    fn string(&mut self, bytes: &[u8]) {
        self.number(bytes.len() as u32);
        self.0.extend_from_slice(bytes);
    }

    fn finish(&mut self, id: u32) -> Result<&[u8]> {
        let len = self.0.len() - 4;
        if len > MAX_PACKET {
            return Err("SFTP 请求过长");
        }
        self.0[..4].copy_from_slice(&(len as u32).to_be_bytes());
        self.0[5..9].copy_from_slice(&id.to_be_bytes());
        Ok(&self.0)
    }
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let (bytes, tail) = self.0.split_at_checked(len).ok_or(INVALID)?;
        self.0 = tail;
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().map_err(|_| INVALID)?,
        ))
    }

    fn string(&mut self) -> Result<&'a [u8]> {
        let len = self.number()? as usize;
        self.take(len)
    }

    fn attrs(&mut self) -> Result<Attrs> {
        let flags = self.number()?;
        if flags & !0x8000_000f != 0 {
            return Err(INVALID);
        }
        // Size, uid/gid, permissions, atime/mtime, then extension pairs.
        let mut attrs = Attrs::default();
        if flags & 1 != 0 {
            attrs.size = Some(u64::from_be_bytes(
                self.take(8)?.try_into().map_err(|_| INVALID)?,
            ));
        }
        if flags & 2 != 0 {
            self.take(8)?;
        }
        if flags & 4 != 0 {
            attrs.mode = Some(self.number()?);
        }
        if flags & 8 != 0 {
            self.number()?;
            attrs.modified = Some(self.number()?);
        }
        if flags & 0x8000_0000 != 0 {
            let count = self.number()? as usize;
            if count > self.0.len() / 8 {
                return Err(INVALID);
            }
            for _ in 0..count {
                self.string()?;
                self.string()?;
            }
        }
        Ok(attrs)
    }
}

impl Session {
    pub(super) async fn open_dir(&mut self, path: &str) -> Result<Vec<u8>> {
        let mut packet = Packet::new(OPENDIR);
        packet.string(path.as_bytes());
        self.request(packet, HANDLE, "无法打开远端目录，请检查路径和权限", handle)
            .await
    }

    pub(super) async fn read_dir(&mut self, dir: &[u8]) -> Result<Option<Vec<(String, Attrs)>>> {
        let mut packet = Packet::new(READDIR);
        packet.string(dir);
        self.request_or_eof(packet, NAME, "读取远端目录失败", decode_names)
            .await
    }

    pub(super) async fn open_read(&mut self, path: &str) -> Result<Vec<u8>> {
        let mut packet = Packet::new(OPEN);
        packet.string(path.as_bytes());
        packet.number(1); // READ only
        packet.number(0);
        self.request(packet, HANDLE, "无法打开远端文件", handle)
            .await
    }

    pub(super) async fn lstat(&mut self, path: &str) -> Result<Attrs> {
        let mut packet = Packet::new(LSTAT);
        packet.string(path.as_bytes());
        self.request(packet, ATTRS, "无法读取远端文件信息", |f| {
            f.attrs()
        })
        .await
    }

    pub(super) async fn fstat(&mut self, file: &[u8]) -> Result<Attrs> {
        let mut packet = Packet::new(FSTAT);
        packet.string(file);
        self.request(packet, ATTRS, "无法核对远端文件信息", |f| {
            f.attrs()
        })
        .await
    }

    pub(super) async fn read(
        &mut self,
        file: &[u8],
        offset: u64,
        len: u32,
    ) -> Result<Option<Vec<u8>>> {
        let mut packet = Packet::new(READ);
        packet.string(file);
        packet.0.extend_from_slice(&offset.to_be_bytes());
        packet.number(len);
        let block = self
            .request_or_eof(packet, DATA, "读取远端文件失败", |f| {
                Ok(f.string()?.to_vec())
            })
            .await?;
        if block
            .as_ref()
            .is_some_and(|b| b.is_empty() || b.len() > len as usize)
        {
            return Err(INVALID);
        }
        Ok(block)
    }
}

fn decode_names(fields: &mut Fields<'_>) -> Result<Vec<(String, Attrs)>> {
    let count = fields.number()? as usize;
    if count == 0 || count > fields.0.len() / 12 || count > 4096 {
        return Err(INVALID);
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        // A non-UTF-8 name is not a path we can present or round-trip. Never
        // substitute a lossy spelling which could open a different file.
        let name = std::str::from_utf8(fields.string()?).unwrap_or_default();
        fields.string()?; // longname is free-form text, not type information
        rows.push((name.to_owned(), fields.attrs()?));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_batches_reject_invalid_counts_and_attributes_without_rewriting_bad_names() {
        for count in [0_u32, 1, u32::MAX] {
            assert!(decode_names(&mut Fields(&count.to_be_bytes())).is_err());
        }
        let mut packet = Packet(Vec::new());
        packet.number(1);
        packet.string(b"bad\xff");
        packet.string(b"arbitrary bytes");
        for flags in [1_u32, 2, 4, 8, 16, 0x8000_0000] {
            let mut broken = packet.0.clone();
            broken.extend(flags.to_be_bytes());
            assert!(decode_names(&mut Fields(&broken)).is_err());
        }
        packet.number(4);
        packet.number(0o100644);
        let rows = decode_names(&mut Fields(&packet.0)).unwrap();
        assert_eq!(rows[0].0, ""); // skipped rather than lossy UTF-8
        assert_eq!(rows[0].1.mode, Some(0o100644));
    }
}
