//! Native file capabilities are bound to a mounted terminal. Neither TS nor
//! terminal output can nominate a local path to open, save, upload, or paste.
//! Browsing and downloads require a dedicated SSH slot, not a direct upload grant.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
#[path = "../../../../../src/plugins/file_transfer/desktop/slot.rs"]
mod slot;
#[cfg(target_os = "linux")]
pub(crate) use slot::Request;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) use slot::{Gate, Slot};

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
#[derive(Default, Clone)]
pub(crate) struct Slot;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
#[allow(dead_code)]
impl Slot {
    pub(crate) fn local() -> Self {
        Self
    }
    pub(crate) fn retire(&self) {}
    pub(crate) fn dispatch(
        &self,
        action: &str,
        argument: &str,
        _: impl FnOnce(&str) -> bool,
    ) -> String {
        self.call(action, argument)
    }
    pub(crate) fn call(&self, _: &str, _: &str) -> String {
        r#"{"phase":"disabled"}"#.into()
    }
}
