//! A remote panel is a separate endpoint. Its nested SharedScreen can only
//! observe; the panel's ref cannot inject output or select an address/lease.
use input::Input;
use nsh_core::prelude::*;
use std::rc::Rc;

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod input;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::offer;
#[cfg(target_os = "linux")]
mod stream;
#[cfg(target_os = "linux")]
mod upload;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, PropEnum)]
pub enum RemotePhase {
    #[default]
    Missing,
    Unpaired,
    Pairing,
    Verify,
    Ready,
    Connecting,
    Replay,
    View,
    Available,
    Requesting,
    Control,
    Releasing,
}

#[derive(Clone, Default, JsObject)]
pub struct RemoteStatus {
    pub phase: RemotePhase,
    pub files_ready: bool,
    pub target: String,
    pub viewer: String,
    pub host: String,
    pub notice: String,
}

#[derive(Event)]
pub enum RemoteTerminalEvent {
    /// Replacement presentation state; no routes, credentials or control tokens.
    #[args(event)]
    Status(RemoteStatus),
    /// A file was dropped during an authorized upload lease.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    FileDropped,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum Intent {
    Pair(String),
    Confirm,
    Forget,
    Connect,
    Control(bool),
    Input(Input),
    Disconnect,
}

#[derive(Clone)]
pub struct RemoteTerminalApi(Rc<dyn Fn(Intent) -> bool>, crate::files::Slot);

#[methods]
impl RemoteTerminalApi {
    /// A pick or upload is scoped to the current, server-approved control lease.
    pub fn file(&self, action: String, argument: String) -> String {
        self.1.call(&action, &argument)
    }

    /// Exchange the invitation for two fingerprints, not access.
    pub fn pair(&self, code: String) {
        (self.0)(Intent::Pair(code));
    }

    /// Remember the displayed pair in memory, without connecting.
    pub fn confirm(&self) {
        (self.0)(Intent::Confirm);
    }

    /// Discard the candidate or forget this panel's confirmed pairing.
    pub fn forget(&self) {
        (self.0)(Intent::Forget);
    }

    /// Request observation of the owner's authorized pane.
    pub fn connect(&self) {
        (self.0)(Intent::Connect);
    }

    /// Explicitly request or relinquish control of the attached pane.
    pub fn control(&self, take: bool) {
        (self.0)(Intent::Control(take));
    }

    /// Queue printable text as-is, without an implicit Enter.
    pub fn send_text(&self, text: String) -> bool {
        Input::text(text, false).is_some_and(|input| (self.0)(Intent::Input(input)))
    }

    /// Queue a named terminal key, never an arbitrary escape sequence.
    pub fn send_key(&self, key: String) -> bool {
        Input::key(&key).is_some_and(|input| (self.0)(Intent::Input(input)))
    }

    /// Queue one complete line including Enter, only for the current grant.
    pub fn send_line(&self, text: String) -> bool {
        Input::text(text, true).is_some_and(|input| (self.0)(Intent::Input(input)))
    }

    /// Stop the pending operation or drop the attachment and its screen.
    pub fn disconnect(&self) {
        (self.0)(Intent::Disconnect);
    }
}

/// Mounting snapshots the last valid handoff, never dials or takes control.
#[component(methods = RemoteTerminalApi)]
pub fn RemoteTerminal(_props: (), cx: Scope<RemoteTerminalEvent>) -> impl IntoElement {
    #[cfg(target_os = "linux")]
    {
        let screen = component_ref::<crate::SharedScreen>();
        let files = linux::mount(cx, screen);
        view()
            .flex_1()
            .child(crate::shared_screen().component_ref(&screen).flex_1())
            .on_file_drop(move |event: &FileDropEvent| {
                if files.dropped(event) {
                    cx.emit(RemoteTerminalEvent::FileDropped);
                }
            })
    }
    #[cfg(not(target_os = "linux"))]
    {
        cx.methods(RemoteTerminalApi(Rc::new(|_| false), Default::default()));
        spawn(async move { cx.emit(RemoteTerminalEvent::Status(RemoteStatus::default())) });
        view()
    }
}
