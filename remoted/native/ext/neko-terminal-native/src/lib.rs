//! Local system shells, replay observers and explicitly paired remote panels.
mod assets;
mod files;
mod local;
mod managed;

#[cfg(target_os = "linux")]
pub mod handoff;
mod observer;
mod plugins;
pub use plugins::DesktopPlugins;
mod protocol;
pub use protocol::DesktopProtocol;
mod remote;
mod session;

use nsh_core::prelude::*;
use observer::{Grid, Observer};
use session::Screen;
pub use session::{Subscription, Update};
use std::{cell::RefCell, rc::Rc};

/// No arbitrary command runner, raw VT or caller-selected remote bridge endpoint.
#[native_module("neko-terminal-native")]
fn native(registry: &mut Registry) {
    registry.register::<SharedScreen>();
    registry.register::<local::LocalTerminal>();
    registry.register::<managed::ManagedTerminal>();
    registry.module::<managed::ManagedSessions>();
    registry.register::<remote::RemoteTerminal>();
    registry.module::<DesktopProtocol>();
    registry.module::<DesktopPlugins>();
    assets::register(registry);
}

/// An individual mounted screen. All state, including any partial UTF-8 or
/// escape sequence, is discarded when its stream is replaced.
#[derive(Clone)]
pub struct SharedScreenApi {
    screen: Rc<RefCell<Screen>>,
    revision: Signal<u64>,
}

impl SharedScreenApi {
    fn invalidate(&self) {
        self.revision.update(|rev| *rev = rev.wrapping_add(1));
    }

    // Rust-only. Never let a TSX prop, URL or PTY byte assert authorization.
    pub fn subscribe(&self, stream: u64) -> Option<Subscription> {
        let token = self.screen.borrow_mut().subscribe(stream);
        self.invalidate();
        token
    }

    pub fn receive(&self, token: &Subscription, record: &[u8]) -> Update {
        let update = self.screen.borrow_mut().receive(token, record, dark());
        if update != Update::Stale {
            self.invalidate();
        }
        update
    }

    pub fn disconnect(&self, token: &Subscription) {
        if self.screen.borrow_mut().disconnect(token) {
            self.invalidate();
        }
    }
}

#[methods]
impl SharedScreenApi {
    /// Begin the bundled preview, never a remote stream.
    pub fn begin(&self, cols: u16, rows: u16) -> bool {
        let grid = Grid::new(cols, rows);
        let mut state = self.screen.borrow_mut();
        let Some(slot) = state.preview() else {
            return false;
        };
        *slot = grid.map(|grid| Observer::new(grid, dark()));
        drop(state);
        self.invalidate();
        grid.is_some()
    }

    /// Apply an explicit layout record from the provider, never window dimensions.
    pub fn apply_layout(&self, cols: u16, rows: u16) -> bool {
        let Some(grid) = Grid::new(cols, rows) else {
            self.clear();
            return false;
        };
        let mut state = self.screen.borrow_mut();
        let Some(Some(vt)) = state.preview() else {
            return false;
        };
        vt.apply_layout(grid);
        drop(state);
        self.invalidate();
        true
    }

    /// Observe raw PTY bytes, replay or live, without any response channel.
    pub fn observe(&self, bytes: Vec<u8>) {
        if let Some(Some(vt)) = self.screen.borrow_mut().preview() {
            vt.observe(&bytes);
        }
        self.invalidate();
    }

    /// Clear a local preview. Remote teardown requires the correct subscription.
    pub fn clear(&self) {
        if let Some(slot) = self.screen.borrow_mut().preview() {
            *slot = None;
        }
        self.invalidate();
    }
}

/// Renders the shared grid at a local scale. Window layout never enters the VT.
#[component(methods = SharedScreenApi)]
pub fn SharedScreen(_props: (), cx: Scope<NoEvent>) -> impl IntoElement {
    let api = SharedScreenApi {
        screen: Rc::default(),
        revision: signal(0),
    };
    cx.methods(api.clone());
    let size = signal((0.0, 0.0));
    canvas(move || {
        let _ = api.revision.get();
        let (width, height) = size.get();
        let mut state = api.screen.borrow_mut();
        if width > 0.0
            && height > 0.0
            && let Some(vt) = state.vt()
        {
            return vt.paint(width, height, dark());
        }
        Painter::default()
    })
    .flex_1()
    .on_layout(move |bounds: &Bounds<Points>| {
        let next = (bounds.size.width.0, bounds.size.height.0);
        if size.get_untracked() != next {
            size.set(next);
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn exports_separate_views_without_script_or_shell_apis() {
        let reg = super::registry();
        assert_eq!(reg.specifier(), Some("neko-terminal-native"));
        assert_eq!(
            reg.specs()
                .iter()
                .map(|s| s.export.as_str())
                .collect::<Vec<_>>(),
            [
                "LocalTerminal",
                "ManagedTerminal",
                "RemoteTerminal",
                "SharedScreen"
            ]
        );
        let modules = reg.module_specs();
        assert_eq!(modules.len(), 3);
        assert_eq!(modules[0].name, "DesktopProtocol");
        assert_eq!(
            modules[0]
                .functions
                .iter()
                .map(|f| f.name)
                .collect::<Vec<_>>(),
            ["association", "ming", "launch"]
        );
        assert_eq!(modules[1].name, "desktopPlugins");
        assert_eq!(
            modules[1]
                .functions
                .iter()
                .map(|f| f.name)
                .collect::<Vec<_>>(),
            ["configure", "invoke"]
        );
        assert_eq!(modules[2].name, "managedSessions");
        assert_eq!(
            modules[2]
                .functions
                .iter()
                .map(|f| f.name)
                .collect::<Vec<_>>(),
            ["edit", "list"]
        );
        assert!(reg.class_specs().is_empty());
    }
}
