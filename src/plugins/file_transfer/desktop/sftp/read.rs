// Browsing does not grant an arbitrary remote path to the download action.
// Select one ordinary file from a pane-bound listing, then check it again on
// the independent read-only connection. Do not follow listed symlinks.
use serde::Serialize;
use std::collections::HashSet;
use tokio::io::{AsyncWrite, AsyncWriteExt};

use super::super::LIMIT;
use super::{
    BLOCK, Command, Duration, Result, Session, TIMED_OUT, client, printable, timeout, valid_name,
    wire::Attrs,
};

const MAX_NAMES: usize = 2048;
const CHANGED: &str = "远端文件已变化或不是普通文件，请刷新目录";

#[derive(Debug, Serialize)]
pub struct Listing {
    pub directory: String,
    entries: Vec<Entry>,
    skipped: usize,
    truncated: bool,
}

#[derive(Debug, Serialize)]
struct Entry {
    name: String,
    folder: bool,
    size: Option<u64>,
    #[serde(skip)]
    modified: Option<u32>,
}

pub struct RemoteFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    modified: Option<u32>,
}

impl Listing {
    #[cfg(all(test, unix))]
    pub async fn local_fixture(root: &std::path::Path) -> Option<Self> {
        let command = super::test_server(root)?;
        Some(list(command(), ".").await.unwrap())
    }

    pub fn file(&self, name: &str) -> Result<RemoteFile> {
        let entry = self
            .entries
            .iter()
            .find(|e| !e.folder && e.name == name)
            .ok_or("文件不在当前目录列表中，请刷新")?;
        Ok(RemoteFile {
            name: entry.name.clone(),
            path: format!("{}/{}", self.directory.trim_end_matches('/'), entry.name),
            size: entry.size.ok_or(CHANGED)?,
            modified: entry.modified,
        })
    }
}

pub async fn browse(host: &str, port: u16, directory: &str) -> Result<Listing> {
    let directory = if directory.is_empty() { "." } else { directory };
    if !printable(directory) {
        return Err("远端目录无效");
    }
    let cmd = client::prepare(host, port).await?;
    timeout(Duration::from_secs(60), list(cmd, directory))
        .await
        .map_err(|_| TIMED_OUT)?
}

async fn list(mut command: Command, directory: &str) -> Result<Listing> {
    let mut session = Session::start(&mut command).await?;
    let directory = session.realpath(directory).await?;
    let handle = session.open_dir(&directory).await?;
    let mut listing = Listing {
        directory,
        entries: vec![],
        skipped: 0,
        truncated: false,
    };
    let mut names = HashSet::new();
    let mut count = 0;
    'read: while let Some(rows) = session.read_dir(&handle).await? {
        for (name, attrs) in rows {
            // Include skipped names in the bound so that even a hostile
            // directory cannot keep us polling empty or duplicate batches.
            count += 1;
            if count > MAX_NAMES {
                listing.truncated = true;
                break 'read;
            }
            if matches!(name.as_str(), "." | "..") {
                continue;
            }
            let kind = attrs.mode.unwrap_or_default() & 0o170000;
            if !valid_name(&name)
                || listing.directory.trim_end_matches('/').len() + name.len() + 1 > 4096
                || !(kind == 0o040000 || (kind == 0o100000 && attrs.size.is_some()))
                || !names.insert(name.clone())
            {
                listing.skipped += 1;
                continue;
            }
            listing.entries.push(Entry {
                name,
                folder: kind == 0o040000,
                size: attrs.size,
                modified: attrs.modified,
            });
        }
    }
    session.close(&handle).await?;
    session.finish().await;
    listing
        .entries
        .sort_unstable_by(|a, b| b.folder.cmp(&a.folder).then(a.name.cmp(&b.name)));
    Ok(listing)
}

impl RemoteFile {
    fn check(&self, attrs: Attrs) -> Result<()> {
        if attrs.mode.unwrap_or_default() & 0o170000 != 0o100000
            || attrs.size != Some(self.size)
            || self.modified.is_some() && self.modified != attrs.modified
        {
            return Err(CHANGED);
        }
        Ok(())
    }
}

pub async fn download(
    host: &str,
    port: u16,
    file: &RemoteFile,
    out: &mut (impl AsyncWrite + Unpin),
    progress: impl FnMut(u64),
) -> Result<()> {
    let cmd = client::prepare(host, port).await?;
    timeout(Duration::from_mins(15), receive(cmd, file, out, progress))
        .await
        .map_err(|_| TIMED_OUT)?
}

async fn receive(
    mut cmd: Command,
    file: &RemoteFile,
    out: &mut (impl AsyncWrite + Unpin),
    mut progress: impl FnMut(u64),
) -> Result<()> {
    if file.size > LIMIT {
        return Err("文件超过 64 MiB 下载上限");
    }
    let mut session = Session::start(&mut cmd).await?;
    let root = file.path.rsplit_once('/').ok_or(CHANGED)?.0;
    let parent = if root.is_empty() { "/" } else { root };
    if session.realpath(parent).await? != parent {
        return Err(CHANGED);
    }
    file.check(session.lstat(&file.path).await?)?;
    let handle = session.open_read(&file.path).await?;
    file.check(session.fstat(&handle).await?)?;
    let mut offset = 0;
    while offset < file.size {
        let len = (file.size - offset).min(BLOCK as u64) as u32;
        let bytes = session.read(&handle, offset, len).await?.ok_or(CHANGED)?;
        out.write_all(&bytes)
            .await
            .map_err(|_| "写入本机临时文件失败")?;
        offset += bytes.len() as u64;
        progress(offset);
    }
    // Reaching the advertised size is not evidence of EOF, even for size 0.
    if session.read(&handle, offset, 1).await?.is_some() {
        return Err(CHANGED);
    }
    file.check(session.fstat(&handle).await?)?;
    file.check(session.lstat(&file.path).await?)?;
    session.close(&handle).await?;
    session.finish().await;
    Ok(())
}

include!("operations.rs");

#[cfg(all(test, unix))]
mod tests {
    use super::super::test_server;
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[tokio::test]
    async fn openssh_lists_only_usable_names_and_reads_exact_bytes_including_empty_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let Some(command) = test_server(root) else {
            return;
        };
        let name = "a '蓝 图.bin";
        let bytes: Vec<u8> = (0..2 * BLOCK + 13).map(|n| n as u8).collect();
        fs::create_dir(root.join("z 文件夹")).unwrap();
        fs::write(root.join(name), &bytes).unwrap();
        fs::write(root.join("empty"), []).unwrap();
        fs::write(root.join("line\nbreak"), []).unwrap();
        symlink(name, root.join("alias")).unwrap();
        let listing = list(command(), ".").await.unwrap();
        assert_eq!(
            listing
                .entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["z 文件夹", name, "empty"]
        );
        assert!(!listing.truncated);
        assert_eq!(listing.skipped, 2);
        for bad in ["z 文件夹", "alias", "../empty", "/empty", "line\nbreak"] {
            assert!(listing.file(bad).is_err());
        }
        let file = listing.file(name).unwrap();
        assert_eq!(
            std::path::Path::new(&file.path),
            root.canonicalize().unwrap().join(name)
        );
        let mut progress = Vec::new();
        let mut out = Vec::new();
        receive(command(), &file, &mut out, |n| progress.push(n))
            .await
            .unwrap();
        assert_eq!(out, bytes);
        assert_eq!(
            progress,
            [BLOCK as u64, 2 * BLOCK as u64, bytes.len() as u64]
        );
        out.clear();
        receive(
            command(),
            &listing.file("empty").unwrap(),
            &mut out,
            |_| panic!(),
        )
        .await
        .unwrap();
        assert!(out.is_empty());
    }

    #[tokio::test]
    async fn openssh_rejects_oversized_replaced_and_growing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let Some(command) = test_server(root) else {
            return;
        };
        let path = root.join("data");
        fs::write(&path, b"one").unwrap();
        fs::File::create(root.join("large"))
            .unwrap()
            .set_len(LIMIT + 1)
            .unwrap();
        let listing = list(command(), ".").await.unwrap();
        let file = listing.file("data").unwrap();
        let mut out = Vec::new();
        assert!(
            receive(
                command(),
                &listing.file("large").unwrap(),
                &mut out,
                |_| panic!()
            )
            .await
            .is_err()
        );
        fs::rename(&path, root.join("other")).unwrap();
        symlink("other", &path).unwrap();
        assert_eq!(
            receive(command(), &file, &mut out, |_| panic!()).await,
            Err(CHANGED)
        );
        fs::remove_file(&path).unwrap();
        fs::rename(root.join("other"), &path).unwrap();
        // After receiving all advertised bytes, require EOF and a final stat.
        let result = receive(command(), &file, &mut out, |_| {
            fs::write(&path, b"one more").unwrap()
        })
        .await;
        assert_eq!(result, Err(CHANGED));
        assert_eq!(out, b"one");
        assert_eq!(
            receive(command(), &file, &mut out, |_| panic!()).await,
            Err(CHANGED)
        );
    }
}
