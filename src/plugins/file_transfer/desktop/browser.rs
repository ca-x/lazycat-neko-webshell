//! SSH-only, pane-scoped directory and save dialogs. A remote entry is looked
//! up in a completed listing. Only the OS picker can choose a local filename.
use super::{
    Job, LIMIT, MAX_FILES, Options, Owner, Path, PathBuf, Permit, Result, State, printable,
    queue::Downloads, sftp,
};
use nsh_core::{
    file_dialog::SaveDialog,
    prelude::{pick_save_path, spawn},
};
use serde_json::Value;
use std::sync::Arc;
use tempfile::{NamedTempFile, TempPath};
use tokio::io::AsyncWriteExt;

const STALE: &str = "远端目录已变化，请刷新";
const EXISTS: &str = "本机已有同名文件，请另选保存位置";

impl Owner {
    pub(super) fn browse(
        &mut self,
        action: &str,
        opts: &Options,
        shell: &str,
        permit: Permit,
        host: String,
        port: u16,
    ) -> Result<Value> {
        if action == "browse" {
            if self.job.as_ref().is_some_and(|job| {
                matches!(
                    *job.state.lock().unwrap(),
                    State::Picking | State::Uploading(_) | State::Download(_)
                )
            }) {
                return Err("请先完成当前文件操作");
            }
            let job = Arc::new(Job::new(permit));
            *job.state.lock().unwrap() = State::Listing;
            self.close_browser();
            self.browser = Some(job.clone());
            let directory = opts.directory.clone();
            let worker = job.clone();
            job.permit.runtime.spawn(async move {
                tokio::select! {
                    biased;
                    _ = worker.cancelled() => (),
                    result = sftp::browse(&host, port, &directory) => worker.replace(result.map(State::Listed)),
                }
            });
            return Ok(job.view(shell));
        }
        if action == "detail" {
            let detail = self
                .detail
                .as_ref()
                .filter(|job| job.ticket == opts.ticket && job.active())
                .ok_or(STALE)?;
            return Ok(detail.view(shell));
        }
        let listing = self
            .browser
            .as_ref()
            .filter(|b| b.ticket == opts.ticket && b.active())
            .ok_or(STALE)?;
        // Only navigation accepts a remote path. Every other operation
        // resolves against the server-canonical listing of this pane.
        if !opts.directory.is_empty()
            || (!opts.entries.is_empty() && !matches!(action, "download" | "useRemote"))
            || (action == "useDirectory" && !opts.entry.is_empty())
        {
            return Err("无效的目录操作");
        }
        if action == "listing" {
            return Ok(listing.view(shell));
        }
        if self
            .detail
            .as_ref()
            .is_some_and(|job| matches!(*job.state.lock().unwrap(), State::Working))
        {
            return Err("请先完成当前目录操作");
        }
        if matches!(action, "mkdir" | "preview") {
            let source = listing.clone();
            let operation = match &*listing.state.lock().unwrap() {
                State::Listed(rows) if action == "mkdir" => rows.mkdir(&opts.entry)?,
                State::Listed(rows) => rows.preview(&opts.entry)?,
                _ => return Err(STALE),
            };
            let job = Arc::new(Job::new(permit));
            job.replace(Ok(State::Working));
            if let Some(old) = self.detail.replace(job.clone()) {
                old.cancel();
            }
            let worker = job.clone();
            job.permit.runtime.spawn(async move {
                tokio::select! {
                    biased;
                    _ = worker.cancelled() => (),
                    result = operation.run(&host, port) => worker.replace(result.map(|text| match text {
                        Some(text) => State::Preview(text),
                        None => {
                            // The old directory snapshot must not authorize a
                            // second operation after changing its contents.
                            source.replace(Err(STALE));
                            State::Created
                        },
                    })),
                }
            });
            return Ok(job.view(shell));
        }
        let (files, directory) = {
            let state = listing.state.lock().unwrap();
            let State::Listed(rows) = &*state else {
                return Err(STALE);
            };
            let files = if action == "useDirectory" {
                vec![]
            } else if opts.entries.is_empty() {
                vec![rows.file(&opts.entry)?]
            } else {
                if opts.entries.len() > MAX_FILES || !opts.entry.is_empty() {
                    return Err("一次最多选择 32 个文件");
                }
                let mut seen = std::collections::HashSet::new();
                opts.entries
                    .iter()
                    .map(|name| {
                        if !seen.insert(name) {
                            return Err("不能重复选择文件");
                        }
                        rows.file(name)
                    })
                    .collect::<Result<Vec<_>>>()?
            };
            (files, rows.directory.clone())
        };
        if self.job.as_ref().is_some_and(|job| {
            matches!(
                *job.state.lock().unwrap(),
                State::Selected(_) | State::Uploading(_)
            )
        }) {
            return Err("请先完成或取消上传");
        }
        if action == "download" && files.iter().any(|f| f.size > LIMIT) {
            return Err("文件超过 64 MiB 下载上限");
        }
        self.clear();
        let job = Arc::new(Job::new(permit));
        self.job = Some(job.clone());
        if action == "useDirectory" {
            job.replace(Ok(State::Ready(vec![directory])));
        } else if action == "useRemote" {
            job.replace(Ok(State::Ready(
                files.into_iter().map(|file| file.path).collect(),
            )));
        } else {
            let batch = Downloads::new(&files);
            job.replace(Ok(State::Download(batch.clone())));
            spawn(download_queue(job.clone(), host, port, files, batch));
        }
        Ok(job.view(shell))
    }
}

impl Job {
    fn replace(&self, next: Result<State>) {
        let mut state = self.state.lock().unwrap();
        if self.active() {
            *state = next.unwrap_or_else(State::Error);
        }
    }
}

fn suggested_name(name: &str) -> &str {
    // A remote leaf is only a suggestion, never a directory or device name.
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    if !sftp::valid_name(name)
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.contains(['<', '>', '"', '|', '?', '*'])
        || matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p)
                .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_numeric))
        })
    {
        "download.bin"
    } else {
        name
    }
}

// Save each file to a separate native picker result. Do not derive any
// sibling destinations from the first choice or open dialogs after retirement.
async fn download_queue(
    job: Arc<Job>,
    host: String,
    port: u16,
    files: Vec<sftp::RemoteFile>,
    mut batch: Downloads,
) {
    for file in files {
        if !job.active() {
            return;
        }
        job.replace(Ok(State::Download(batch.clone())));
        let dialog = SaveDialog::new()
            .title("下载到本机（不覆盖已有文件）")
            .file_name(suggested_name(&file.name));
        let answer = pick_save_path(dialog).await;
        if !job.active() {
            return;
        }
        let result = match answer {
            Ok(Some(path)) => {
                let worker = job.clone();
                let host = host.clone();
                job.progress(0, 0);
                job.permit
                    .runtime
                    .spawn(async move {
                        tokio::select! {
                            biased;
                            _ = worker.cancelled() => Err("下载已取消"),
                            result = save(&worker, &host, port, file, path) => result,
                        }
                    })
                    .await
                    .unwrap_or(Err("下载中断"))
            }
            Ok(None) => {
                if batch.saved.is_empty() {
                    job.replace(Ok(State::Idle));
                    return;
                }
                Err("已停止下载，之前保存的文件不受影响")
            }
            Err(_) => Err("无法打开系统保存对话框"),
        };
        match result {
            Ok(name) => batch.saved.push(name),
            Err(error) => {
                job.replace(Ok(State::Failed(batch.view(Some(error)))));
                return;
            }
        }
    }
    job.replace(Ok(State::Saved(batch.saved)));
}

async fn save(
    job: &Job,
    host: &str,
    port: u16,
    file: sftp::RemoteFile,
    path: PathBuf,
) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| printable(s))
        .ok_or("本机文件名无效")?
        .to_owned();
    let (path, temp) = tokio::task::spawn_blocking(move || temporary(path))
        .await
        .map_err(|_| "无法准备下载")??;
    let (handle, temp) = temp.into_parts();
    let mut out = tokio::fs::File::from_std(handle);
    if !job.active() {
        return Err("下载已取消");
    }
    sftp::download(host, port, &file, &mut out, |n| job.progress(0, n)).await?;
    out.flush().await.map_err(|_| "写入下载文件失败")?;
    out.sync_all().await.map_err(|_| "无法保存下载文件")?;
    drop(out);
    commit(job, temp, &path)?;
    Ok(name)
}

fn temporary(path: PathBuf) -> Result<(PathBuf, NamedTempFile)> {
    let text = path
        .to_str()
        .filter(|p| path.is_absolute() && printable(p))
        .ok_or("本机保存路径无效")?;
    if text.starts_with("//") || text.starts_with(r"\\") {
        return Err("请选择本机保存目录");
    }
    #[cfg(windows)]
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_none_or(|n| n.contains(':'))
    {
        return Err("本机文件名无效");
    }
    match path.symlink_metadata() {
        Ok(_) => return Err(EXISTS),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(_) => return Err("无法检查本机保存位置"),
    }
    let temp = NamedTempFile::new_in(path.parent().ok_or("本机保存路径无效")?)
        .map_err(|_| "无法在本机保存目录创建临时文件")?;
    Ok((path, temp))
}

fn commit(job: &Job, temp: TempPath, path: &Path) -> Result<()> {
    if !job.active() {
        return Err("下载已取消");
    }
    // Never delete or replace a destination created while we were downloading.
    temp.persist_noclobber(path)
        .map_err(|e| match e.error.kind() {
            std::io::ErrorKind::AlreadyExists => EXISTS,
            _ => "无法提交下载文件，请检查目录权限",
        })
}

#[cfg(test)]
mod tests {
    use super::super::Gate;
    use super::*;
    use std::fs;

    #[test]
    fn suggestions_are_portable_leaf_names_not_hidden_paths_or_devices() {
        for name in [
            "../file", "C:file", "a\\b", "a\nb", "a?", "file. ", ".profile", "NUL.txt", "CoM1.txt",
            "lpt²",
        ] {
            assert_eq!(suggested_name(name), "download.bin", "{name:?}");
        }
        assert_eq!(suggested_name("蓝 图.bin"), "蓝 图.bin");
        assert!(temporary(PathBuf::from("relative.bin")).is_err());
    }

    #[tokio::test]
    async fn only_an_active_job_can_publish_a_new_local_name() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("saved file.bin");
        let gate = Gate::new();
        gate.set(true);
        for cancel in [true, false] {
            let job = Job::new(gate.permit().unwrap());
            let (_, temp) = temporary(target.clone()).unwrap();
            if cancel {
                job.cancel();
            } else {
                gate.set(false);
                gate.set(true);
            }
            assert_eq!(
                commit(&job, temp.into_temp_path(), &target),
                Err("下载已取消")
            );
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
        let job = Job::new(gate.permit().unwrap());
        let (_, first) = temporary(target.clone()).unwrap();
        let (_, second) = temporary(target.clone()).unwrap();
        fs::write(first.path(), b"first").unwrap();
        commit(&job, first.into_temp_path(), &target).unwrap();
        assert_eq!(commit(&job, second.into_temp_path(), &target), Err(EXISTS));
        assert_eq!(temporary(target.clone()).unwrap_err(), EXISTS);
        assert_eq!(fs::read(&target).unwrap(), b"first");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
