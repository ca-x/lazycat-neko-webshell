//! Read-only view of a server-owned terminal. No local PTY or reply path.

#[cfg(target_os = "linux")]
pub mod handoff;
mod observer;

use nsh_core::prelude::*;
use observer::{Grid, Observer};
use std::{cell::RefCell, rc::Rc};

/// Only the observer is available to the app, not Ghostty's local terminal or PTY.
#[native_module("neko-terminal-native")]
fn native(registry: &mut Registry) {
    registry.register::<SharedScreen>();
}

/// An individual mounted screen. All state, including any partial UTF-8 or
/// escape sequence, is discarded when its stream is replaced.
#[derive(Clone)]
pub struct SharedScreenApi {
    vt: Rc<RefCell<Option<Observer>>>,
    revision: Signal<u64>,
}

impl SharedScreenApi {
    fn invalidate(&self) {
        self.revision.update(|rev| *rev = rev.wrapping_add(1));
    }
}

#[methods]
impl SharedScreenApi {
    /// Begin a new stream at its authoritative grid. Invalid layouts clear the view.
    pub fn begin(&self, cols: u16, rows: u16) -> bool {
        let grid = Grid::new(cols, rows);
        self.vt
            .replace(grid.map(|grid| Observer::new(grid, dark())));
        self.invalidate();
        grid.is_some()
    }

    /// Apply an explicit layout record from the provider, never window dimensions.
    pub fn apply_layout(&self, cols: u16, rows: u16) -> bool {
        let Some(grid) = Grid::new(cols, rows) else {
            self.clear();
            return false;
        };
        let mut state = self.vt.borrow_mut();
        let Some(vt) = state.as_mut() else {
            return false;
        };
        vt.apply_layout(grid);
        drop(state);
        self.invalidate();
        true
    }

    /// Observe raw PTY bytes, replay or live, without any response channel.
    pub fn observe(&self, bytes: Vec<u8>) {
        if let Some(vt) = self.vt.borrow_mut().as_mut() {
            vt.observe(&bytes);
        }
        self.invalidate();
    }

    /// Forget the screen and scrollback on disconnect or revocation.
    pub fn clear(&self) {
        self.vt.replace(None);
        self.invalidate();
    }
}

/// Renders the shared grid at a local scale. Window layout never enters the VT.
#[component(methods = SharedScreenApi)]
pub fn SharedScreen(_props: (), cx: Scope<NoEvent>) -> impl IntoElement {
    let api = SharedScreenApi {
        vt: Rc::default(),
        revision: signal(0),
    };
    cx.methods(api.clone());
    let size = signal((0.0, 0.0));
    canvas(move || {
        let _ = api.revision.get();
        let (width, height) = size.get();
        let mut state = api.vt.borrow_mut();
        if width > 0.0
            && height > 0.0
            && let Some(vt) = state.as_mut()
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
    fn exports_only_the_read_only_screen() {
        let reg = super::registry();
        assert_eq!(reg.specifier(), Some("neko-terminal-native"));
        assert_eq!(reg.specs().len(), 1);
        assert_eq!(reg.specs()[0].export, "SharedScreen");
        assert!(reg.module_specs().is_empty());
        assert!(reg.class_specs().is_empty());
    }
}
