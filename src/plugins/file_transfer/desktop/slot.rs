//! A file choice belongs to exactly one mounted terminal and one enable period.
//! JS receives display data and an opaque ticket, never upload bytes or a local
//! pathname it can feed back to the host. Only explicit confirmation reads data.
use nsh_core::{
    file_dialog::OpenDialog,
    prelude::{FileDropEvent, pick_paths, spawn},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

mod browser;
mod paths;
mod queue;
mod sftp;
use paths::{dialect, printable, quote};
use queue::{MAX_FILES, Uploads};

const LIMIT: u64 = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

// Synchronous native ref methods can run outside a Tokio context. Use the
// same executor that owns this surface's Rutis worker for all transfer jobs.
#[derive(Clone)]
pub(crate) struct Gate {
    enabled: watch::Sender<bool>,
    runtime: tokio::runtime::Handle,
}
struct Permit {
    enabled: watch::Receiver<bool>,
    runtime: tokio::runtime::Handle,
}
impl Gate {
    pub(crate) fn new() -> Self {
        Self {
            enabled: watch::Sender::default(),
            runtime: tokio::runtime::Handle::current(),
        }
    }
    pub(crate) fn set(&self, enabled: bool) {
        self.enabled
            .send_if_modified(|old| std::mem::replace(old, enabled) != enabled);
    }
    fn permit(&self) -> Option<Permit> {
        let permit = self.enabled.subscribe();
        let enabled = *permit.borrow();
        enabled.then(|| Permit {
            enabled: permit,
            runtime: self.runtime.clone(),
        })
    }
}

#[derive(Clone)]
enum Target {
    Local,
    Ssh(String, u16),
    #[cfg(target_os = "linux")]
    Direct(u64, async_channel::Sender<Request>),
}

struct Choice {
    name: String,
    size: u64,
    file: File,
}

enum State {
    Picking,
    Listing,
    Listed(sftp::Listing),
    Working,
    Preview(String),
    Created,
    Download(queue::Downloads),
    Saved(Vec<String>),
    Selected(Vec<Choice>),
    Uploading(Uploads),
    Failed(Value),
    Ready(Vec<String>),
    Error(&'static str),
    Idle,
}

struct Job {
    ticket: String,
    permit: Permit,
    stop: watch::Sender<bool>,
    state: Mutex<State>,
}

impl Job {
    fn new(permit: Permit) -> Self {
        Self {
            ticket: uuid::Uuid::new_v4().to_string(),
            permit,
            stop: watch::Sender::default(),
            state: Mutex::new(State::Picking),
        }
    }
    fn active(&self) -> bool {
        !*self.stop.borrow() && matches!(self.permit.enabled.has_changed(), Ok(false))
    }
    async fn cancelled(&self) {
        let mut permit = self.permit.enabled.clone();
        let mut stop = self.stop.subscribe();
        if self.active() {
            tokio::select! { _ = permit.changed() => (), _ = stop.changed() => () }
        }
    }
    fn cancel(&self) {
        self.stop.send_replace(true);
        *self.state.lock().unwrap() = State::Idle;
    }
    fn view(&self, shell: &str) -> Value {
        let mut value = match &*self.state.lock().unwrap() {
            State::Idle => json!({"phase":"idle"}),
            State::Picking => json!({"phase":"picking"}),
            State::Listing => json!({"phase":"listing"}),
            State::Listed(listing) => json!({"phase":"listed","listing":listing}),
            State::Working => json!({"phase":"working"}),
            State::Preview(text) => json!({"phase":"preview","text":text}),
            State::Created => json!({"phase":"created"}),
            State::Download(batch) => batch.view(None),
            State::Saved(names) => json!({"phase":"saved","name":names[0],"saved":names}),
            State::Selected(files) => queue::selected(files),
            State::Uploading(batch) => batch.view(None),
            State::Failed(value) => value.clone(),
            State::Ready(paths) => {
                json!({"phase":"ready","path":(paths.len()==1).then(|| &paths[0]), "paths":paths,"quoted":queue::arguments(paths,shell),"shell":shell})
            }
            State::Error(error) => error_view(error),
        };
        value["ticket"] = json!(self.ticket);
        value
    }
}

#[cfg(target_os = "linux")]
pub(crate) struct Request {
    pub lease: u64,
    pub name: String,
    pub bytes: Vec<u8>,
    pub digest: String,
    index: usize,
    job: Arc<Job>,
}
#[cfg(target_os = "linux")]
impl Request {
    pub fn active(&self) -> bool {
        self.job.active()
    }
    pub async fn cancelled(&self) {
        self.job.cancelled().await
    }
    pub fn progress(&self, offset: u64) {
        self.job.progress(self.index, offset)
    }
    pub fn complete(&self, path: Result<String>) {
        self.job.complete(self.index, path)
    }
}

#[derive(Default)]
struct Owner {
    target: Option<Target>,
    job: Option<Arc<Job>>,
    // The directory picker can coexist with a pending upload selection.
    browser: Option<Arc<Job>>,
    detail: Option<Arc<Job>>,
}
impl Owner {
    fn close_browser(&mut self) {
        if let Some(detail) = self.detail.take() {
            detail.cancel();
        }
        if let Some(listing) = self.browser.take() {
            listing.cancel()
        }
    }
    fn clear(&mut self) {
        self.close_browser();
        if let Some(job) = self.job.take() {
            job.cancel()
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.clear()
    }
}

#[derive(Default, Clone)]
pub(crate) struct Slot(Rc<RefCell<Owner>>);

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Options {
    ticket: String,
    directory: String,
    entry: String,
    entries: Vec<String>,
    shell: String,
}

fn error_view(message: &str) -> Value {
    json!({"phase":"error","message":message})
}

impl Slot {
    pub(crate) fn local() -> Self {
        Self::new(Target::Local)
    }
    pub(crate) fn ssh(host: String, port: u16) -> Self {
        Self::new(Target::Ssh(host, port))
    }
    fn new(target: Target) -> Self {
        Self(Rc::new(RefCell::new(Owner {
            target: Some(target),
            job: None,
            browser: None,
            detail: None,
        })))
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn authorize(&self, lease: u64, sender: async_channel::Sender<Request>) {
        self.retire();
        self.0.borrow_mut().target = Some(Target::Direct(lease, sender));
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn offered(&self) -> bool {
        matches!(self.0.borrow().target, Some(Target::Direct(..)))
    }
    pub(crate) fn retire(&self) {
        let mut owner = self.0.borrow_mut();
        owner.target = None;
        owner.clear();
    }
    pub(crate) fn call(&self, action: &str, argument: &str) -> String {
        self.dispatch(action, argument, |_| false)
    }
    pub(crate) fn dispatch(
        &self,
        action: &str,
        argument: &str,
        insert: impl FnOnce(&str) -> bool,
    ) -> String {
        if argument.len() > 64 * 1024 {
            return error_view("文件操作参数过长").to_string();
        }
        let Ok(options) = serde_json::from_str::<Options>(argument) else {
            return error_view("无效的文件操作").to_string();
        };
        self.run(action, options, insert)
            .unwrap_or_else(error_view)
            .to_string()
    }
    fn run(
        &self,
        action: &str,
        options: Options,
        insert: impl FnOnce(&str) -> bool,
    ) -> Result<Value> {
        let mut owner = self.0.borrow_mut();
        let target = owner
            .target
            .clone()
            .ok_or("当前终端未开放文件上传，请检查远端版本和授权")?;
        let local = matches!(target, Target::Local);
        let shell = if options.shell.is_empty() {
            dialect(local)
        } else {
            &options.shell
        };
        if owner.job.as_ref().is_some_and(|job| !job.active()) {
            owner.clear()
        }
        if owner.browser.as_ref().is_some_and(|job| !job.active()) {
            owner.close_browser();
        }
        if action == "cancel" {
            if owner
                .detail
                .as_ref()
                .is_some_and(|job| options.ticket == job.ticket)
            {
                owner.detail.take().unwrap().cancel();
            }
            if owner
                .browser
                .as_ref()
                .is_some_and(|job| options.ticket == job.ticket)
            {
                owner.close_browser();
            }
            if owner
                .job
                .as_ref()
                .is_some_and(|job| options.ticket == job.ticket)
            {
                owner.clear()
            }
            return Ok(json!({"phase":"idle"}));
        }
        let permit = permit()?;
        if matches!(
            action,
            "browse"
                | "listing"
                | "download"
                | "useRemote"
                | "useDirectory"
                | "preview"
                | "mkdir"
                | "detail"
        ) {
            let Target::Ssh(host, port) = target else {
                return Err("仅 SSH 终端支持浏览远端文件");
            };
            return owner.browse(action, &options, shell, permit, host, port);
        }
        if action == "pick" {
            owner.clear();
            let job = Arc::new(Job::new(permit));
            owner.job = Some(job.clone());
            let dialog = OpenDialog::files().multiple(true).title(if local {
                "引用本机文件"
            } else {
                "选择要上传的文件"
            });
            let answer = pick_paths(dialog);
            spawn(async move {
                let choice = answer.await.map_err(|_| "无法打开系统文件选择器");
                choose(job, local, choice).await;
            });
        }
        let Some(job) = &owner.job else {
            if action == "state" && options.ticket.is_empty() {
                return Ok(json!({"phase":"idle"}));
            }
            return Err("文件选择已失效，请重新选择");
        };
        match action {
            "pick" => (),
            "state" if options.ticket.is_empty() || options.ticket == job.ticket => (),
            _ if options.ticket != job.ticket => return Err("文件选择已变化，请重新确认"),
            "upload" if !local => {
                if owner.browser.is_some() {
                    return Err("请先关闭目录浏览");
                }
                if !matches!(target, Target::Ssh(..)) && !options.directory.is_empty() {
                    return Err("目标目录由共享端指定");
                }
                let mut state = job.state.lock().unwrap();
                if matches!(*state, State::Selected(_)) {
                    let State::Selected(choice) = std::mem::replace(&mut *state, State::Idle)
                    else {
                        unreachable!()
                    };
                    *state =
                        State::Uploading(Uploads::start(job, choice, target, options.directory));
                }
            }
            "reference" => {
                if !matches!(*job.state.lock().unwrap(), State::Ready(_)) || !job.active() {
                    return Err("路径尚未就绪");
                }
            }
            "insert" => {
                let mut state = job.state.lock().unwrap();
                let State::Ready(path) = &*state else {
                    return Err("路径尚未就绪");
                };
                let text = queue::arguments(path, shell).ok_or("当前 Shell 无法安全引用此路径")?;
                if !job.active() || !insert(&text) {
                    return Err("路径未插入，请检查当前终端");
                }
                *state = State::Idle;
            }
            _ => return Err("无效的文件操作"),
        }
        Ok(job.view(shell))
    }
    pub(crate) fn dropped(&self, event: &FileDropEvent) -> bool {
        let mut owner = self.0.borrow_mut();
        let (Some(target), Ok(permit)) = (&owner.target, permit()) else {
            return false;
        };
        let local = matches!(target, Target::Local);
        let paths = if !event.links.is_empty() || !event.files.is_empty() || event.uris.is_empty() {
            Err("请拖入本机文件")
        } else if event.uris.len() > MAX_FILES {
            Err("一次最多选择 32 个文件")
        } else {
            event
                .uris
                .iter()
                .map(|uri| paths::dropped(uri).ok_or("请拖入本机文件"))
                .collect::<Result<Vec<_>>>()
                .map(Some)
        };
        owner.clear();
        let job = Arc::new(Job::new(permit));
        owner.job = Some(job.clone());
        spawn(choose(job, local, paths));
        true
    }
}

fn permit() -> Result<Permit> {
    crate::plugins::desktop::file_gate()
        .and_then(|gate| gate.permit())
        .ok_or("请先在设置中开启文件传输")
}

async fn choose(job: Arc<Job>, local: bool, choice: Result<Option<Vec<PathBuf>>>) {
    if !job.active() {
        return;
    }
    let next = match choice {
        Ok(None) => State::Idle,
        Ok(Some(paths)) => tokio::task::spawn_blocking(move || inspect(&paths, local))
            .await
            .unwrap_or(Err("无法打开文件"))
            .unwrap_or_else(State::Error),
        Err(message) => State::Error(message),
    };
    let mut state = job.state.lock().unwrap();
    if job.active() && matches!(*state, State::Picking) {
        *state = next
    }
}

fn inspect(paths: &[PathBuf], local: bool) -> Result<State> {
    if paths.is_empty() {
        return Ok(State::Idle);
    }
    if paths.len() > MAX_FILES {
        return Err("一次最多选择 32 个文件");
    }
    if local {
        return paths
            .iter()
            .map(|path| {
                let text = file_path(path)?;
                if !path.is_file() {
                    return Err("请选择普通文件");
                }
                Ok(text.to_owned())
            })
            .collect::<Result<_>>()
            .map(State::Ready);
    }
    let mut names = std::collections::HashSet::new();
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let file = inspect_upload(path)?;
        if !names.insert(file.name.clone()) {
            return Err("选择中有同名文件，请分开上传");
        }
        files.push(file);
    }
    Ok(State::Selected(files))
}
fn file_path(path: &Path) -> Result<&str> {
    path.to_str()
        .filter(|s| path.is_absolute() && printable(s))
        .ok_or("不支持此文件路径")
}
fn inspect_upload(path: &Path) -> Result<Choice> {
    file_path(path)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| sftp::valid_name(s) && *s != ".neko-remoted-v1")
        .ok_or("此文件名不能用于远端")?;
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("请选择普通文件，不支持目录和链接");
    }
    let file = options.open(path).map_err(|_| "无法打开文件")?;
    let meta = file.metadata().map_err(|_| "无法读取文件信息")?;
    if !meta.is_file() {
        return Err("请选择普通文件");
    }
    if meta.len() > LIMIT {
        return Err("文件超过 64 MiB 上传上限");
    }
    Ok(Choice {
        name: name.to_owned(),
        size: meta.len(),
        file,
    })
}

async fn upload(job: Arc<Job>, index: usize, target: Target, choice: Choice, directory: String) {
    tokio::select! {
        biased;
        _ = job.cancelled() => (),
        result = send(&job, index, target, choice, &directory) => if let Some(result) = result.transpose() {job.complete(index,result)},
    }
}

async fn send(
    job: &Arc<Job>,
    index: usize,
    target: Target,
    choice: Choice,
    directory: &str,
) -> Result<Option<String>> {
    let Choice { file, name, size } = choice;
    let bytes = tokio::task::spawn_blocking(move || {
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(size + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "文件读取失败")?;
        if bytes.len() as u64 != size {
            return Err("文件大小已变化，请重新选择");
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| "文件读取失败")??;
    if !job.active() {
        return Ok(None);
    }
    match target {
        Target::Local => Err("本机路径无需上传"),
        Target::Ssh(host, port) => sftp::upload(&host, port, directory, &name, &bytes, |offset| {
            job.progress(index, offset)
        })
        .await
        .map(Some),
        #[cfg(target_os = "linux")]
        Target::Direct(lease, queue) => {
            use sha2::{Digest, Sha256};
            if !directory.is_empty() {
                return Err("目标目录由共享端指定");
            }
            let digest = tokio::task::spawn_blocking(move || {
                (format!("{:x}", Sha256::digest(&bytes)), bytes)
            })
            .await
            .map_err(|_| "文件校验失败")?;
            if !job.active() {
                return Ok(None);
            }
            queue
                .try_send(Request {
                    lease,
                    index,
                    name,
                    bytes: digest.1,
                    digest: digest.0,
                    job: job.clone(),
                })
                .map_err(|_| "上传连接已失效或繁忙")?;
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "slot_tests.rs"]
mod tests;
