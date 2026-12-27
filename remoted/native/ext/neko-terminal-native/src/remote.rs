//! A remote panel is a separate endpoint. Its nested SharedScreen can only
//! observe; the panel's ref cannot inject output or select an address/lease.
use nsh_core::prelude::*;
use std::rc::Rc;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::offer;
#[cfg(target_os = "linux")]
mod stream;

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
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum Intent {
    Pair(String),
    Confirm,
    Forget,
    Connect,
    Control(bool),
    Line(String),
    Disconnect,
}

#[derive(Clone)]
pub struct RemoteTerminalApi(Rc<dyn Fn(Intent) -> bool>);

#[methods]
impl RemoteTerminalApi {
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

    /// Queue one complete line including Enter, only for the current grant.
    pub fn send_line(&self, text: String) -> bool {
        (self.0)(Intent::Line(text))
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
        linux::mount(cx, screen);
        crate::shared_screen().component_ref(&screen).flex_1()
    }
    #[cfg(not(target_os = "linux"))]
    {
        cx.methods(RemoteTerminalApi(Rc::new(|_| false)));
        spawn(async move { cx.emit(RemoteTerminalEvent::Status(RemoteStatus::default())) });
        view()
    }
}
