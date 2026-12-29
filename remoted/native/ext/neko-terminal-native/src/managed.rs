//! One attachment per mount. Managed PTYs have their own reply authority;
//! neither their byte stream nor backend operations are exposed to TSX.
use crate::remote::input::Input as UserInput;
use nsh_core::prelude::*;
use std::rc::Rc;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod driver;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod hc;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod herdr;

#[derive(Clone, Debug, PartialEq, Eq, JsObject)]
pub struct Session {
    pub id: String,
    pub label: String,
    /// Stable ID plus the sanitized display name. Empty for standalone hc sessions.
    pub workspace: String,
    pub tab: String,
    /// A snapshot guard, not the attachment ID. Empty for read-only listings.
    pub revision: String,
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
enum Input {
    Data(Vec<u8>),
    Resize(u16, u16),
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
enum Event {
    Created(String),
    Grid(u16, u16),
    Snapshot(Vec<u8>),
    Bytes(Vec<u8>),
    Exit(u32),
}

/// Discover existing sessions, without creating or attaching one.
#[module]
pub struct ManagedSessions;

#[module(name = "managedSessions")]
impl ManagedSessions {
    /// Mutate the exact Herdr object selected from a recent list. No generic RPC.
    pub async fn edit(
        id: String,
        revision: String,
        action: String,
        value: String,
    ) -> Result<String, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            let root = nsh_core::data_dir().ok_or("无法访问应用数据目录。")?;
            return herdr::edit(&root, &id, &revision, &action, &value)
                .await
                .map_err(|_| {
                    "无法确认修改。请刷新并核对 Herdr 工作区，操作不会自动重试。".to_owned()
                });
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (id, revision, action, value);
            Err("此平台不支持 Herdr。".to_owned())
        }
    }

    /// List attachable sessions of this local backend without creating one.
    pub async fn list(backend: String) -> Result<Vec<Session>, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return driver::list(&backend).await.map_err(String::from);

        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = backend;
            Ok(Vec::new())
        }
    }
}

#[derive(Clone, Copy, PartialEq, Props)]
pub struct ManagedTerminalProps {
    /// "hc" or "herdr". A different target needs a new mount.
    pub backend: Prop<SharedString>,
    /// Omit to create once. A supplied ID only ever attaches.
    pub session_id: Prop<Option<SharedString>>,
    /// Only the active pane may receive terminal input.
    pub selected: Prop<bool>,
    /// Font size in logical pixels.
    #[prop(default = 14.0)]
    pub font_size: Prop<f32>,
    /// A Ghostty color patch, not a path or terminal data.
    pub palette: Prop<Option<SharedString>>,
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
#[derive(Event)]
pub enum ManagedTerminalEvent {
    /// Only the backend can advertise a grid.
    #[args(cols, rows)]
    Grid(u32, u32),
    /// Opaque backend identity, for focusing this pane on later attachments.
    #[args(id)]
    Created(String),
    /// The managed stream is ready for input.
    Started,
    /// The managed process reported its exit status.
    #[args(code)]
    Exited(u32),
    /// The session could not start or its connection was lost.
    #[args(message)]
    Failed(String),
    /// The file plugin received a drop on this pane.
    FileDropped,
}

#[derive(Clone)]
pub struct ManagedTerminalApi {
    send: Rc<dyn Fn(UserInput) -> bool>,
    files: crate::files::Slot,
}

#[methods]
impl ManagedTerminalApi {
    /// Send a supported key to this live session.
    pub fn send_key(&self, key: String) -> bool {
        UserInput::key(&key).is_some_and(|input| (self.send)(input))
    }

    /// Send one line with a final return.
    pub fn send_line(&self, text: String) -> bool {
        UserInput::text(text, true).is_some_and(|input| (self.send)(input))
    }

    /// Send plain text without a final return.
    pub fn send_text(&self, text: String) -> bool {
        UserInput::text(text, false).is_some_and(|input| (self.send)(input))
    }

    /// Handle a file plugin action scoped to this pane.
    pub fn file(&self, action: String, argument: String) -> String {
        self.files.call(&action, &argument)
    }
}

/// Render a single managed session. No reconnect or fallback shell.
#[component(methods = ManagedTerminalApi)]
pub fn ManagedTerminal(
    props: ManagedTerminalProps,
    cx: Scope<ManagedTerminalEvent>,
) -> impl IntoElement {
    let files = crate::files::Slot::local();
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if is_desktop() {
        return driver::mount(props, cx, files).into_element();
    }
    let _ = props;
    files.retire();
    cx.methods(ManagedTerminalApi {
        send: Rc::new(|_| false),
        files,
    });
    view().into_element()
}
