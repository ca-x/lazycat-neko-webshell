//! One batch, one pane/lease ticket. Only the head is read, and only after
//! explicit confirmation. A failure stops the batch (no retry or fallback).
use super::{Choice, Job, Result, State, Target, printable, quote, upload};
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Arc};

pub(super) const MAX_FILES: usize = 32;

pub(super) fn arguments(paths: &[String], shell: &str) -> Option<String> {
    let text = paths
        .iter()
        .map(|path| quote(path, shell))
        .collect::<Option<Vec<_>>>()?
        .join(" ");
    (!text.is_empty() && text.len() <= 4095).then_some(text)
}

pub(super) fn selected(files: &[Choice]) -> Value {
    let entries: Vec<_> = files
        .iter()
        .map(|item| json!({"name":item.name,"size":item.size}))
        .collect();
    json!({"phase":"selected","name":files[0].name,"size":files[0].size,"items":entries})
}

pub(super) struct Uploads {
    pending: VecDeque<Choice>,
    committed: Vec<String>,
    name: String,
    size: u64,
    confirmed: u64,
    target: Target,
    directory: String,
}

impl Uploads {
    pub(super) fn start(
        job: &Arc<Job>,
        files: Vec<Choice>,
        target: Target,
        directory: String,
    ) -> Self {
        let mut batch = Self {
            pending: files.into(),
            committed: vec![],
            name: String::new(),
            size: 0,
            confirmed: 0,
            target,
            directory,
        };
        batch.next(job);
        batch
    }
    fn next(&mut self, job: &Arc<Job>) {
        let file = self.pending.pop_front().expect("non-empty upload queue");
        self.name = file.name.clone();
        self.size = file.size;
        self.confirmed = 0;
        job.permit.runtime.spawn(upload(
            job.clone(),
            self.committed.len(),
            self.target.clone(),
            file,
            self.directory.clone(),
        ));
    }
    pub(super) fn view(&self, error: Option<&str>) -> Value {
        let mut items: Vec<_> = self
            .committed
            .iter()
            .map(|path| json!({"path":path}))
            .collect();
        items.push(json!({"name":self.name,"size":self.size}));
        items.extend(
            self.pending
                .iter()
                .map(|file| json!({"name":file.name,"size":file.size})),
        );
        json!({"phase":if error.is_some() {"error"} else {"uploading"}, "name":self.name, "size":self.size,
               "confirmed":self.confirmed,"items":items,"index":self.committed.len(),"message":error})
    }
}

impl Job {
    pub(super) fn progress(&self, index: usize, offset: u64) {
        match &mut *self.state.lock().unwrap() {
            State::Uploading(batch) if batch.committed.len() == index => batch.confirmed = offset,
            State::Download(batch) => batch.confirmed = Some(offset),
            _ => (),
        }
    }
    pub(super) fn complete(self: &Arc<Self>, index: usize, result: Result<String>) {
        let mut state = self.state.lock().unwrap();
        let State::Uploading(batch) = &mut *state else {
            return;
        };
        if !self.active() || index != batch.committed.len() {
            return;
        }
        let error = match result {
            Ok(path) if path.starts_with('/') && printable(&path) => {
                batch.committed.push(path);
                if batch.pending.is_empty() {
                    *state = State::Ready(std::mem::take(&mut batch.committed));
                } else {
                    batch.next(self);
                }
                return;
            }
            Ok(_) => "远端返回的路径不可用，请在目标目录核对文件",
            Err(message) => message,
        };
        // Drop all remaining descriptors immediately, retaining display data only.
        *state = State::Failed(batch.view(Some(error)));
    }
}

#[derive(Clone)]
pub(super) struct Downloads {
    files: Vec<(String, u64)>,
    pub saved: Vec<String>,
    confirmed: Option<u64>,
}
impl Downloads {
    pub(super) fn new(files: &[super::sftp::RemoteFile]) -> Self {
        Self {
            files: files
                .iter()
                .map(|file| (file.name.clone(), file.size))
                .collect(),
            saved: vec![],
            confirmed: None,
        }
    }
    pub(super) fn view(&self, error: Option<&str>) -> Value {
        let index = self.saved.len();
        let (name, size) = &self.files[index];
        let items: Vec<_> = self
            .files
            .iter()
            .enumerate()
            .map(|(i, (name, size))| json!({"name":name,"size":size,"saved":self.saved.get(i)}))
            .collect();
        let phase = if error.is_some() {
            "error"
        } else if self.confirmed.is_none() {
            "saving"
        } else {
            "downloading"
        };
        json!({"phase":phase,"name":name,"size":size,"confirmed":self.confirmed,"items":items,"index":index,"message":error})
    }
}
