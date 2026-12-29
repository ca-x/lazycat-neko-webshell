//! Only built-in desktop tools. Keep the same NSH declarations on mobile
//! without linking the desktop runtime there.
use nsh_core::prelude::module;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) mod desktop;

/// Local tools for this window. No terminal, target or command handles.
#[module]
pub struct DesktopPlugins;

#[module(name = "desktopPlugins")]
impl DesktopPlugins {
    /// Apply the complete list of enabled built-ins. An empty list drains the worker.
    pub async fn configure(enabled: Vec<String>) -> Result<(), String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return desktop::configure(enabled)
            .await
            .map_err(|err| err.to_string());

        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        if !enabled.is_empty() {
            Err("desktop plugins unavailable".into())
        } else {
            Ok(())
        }
    }

    /// Invoke a manifest ID with a JSON object and return its state as JSON.
    pub async fn invoke(plugin: String, action: String, payload: String) -> Result<String, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        return desktop::invoke(plugin, action, payload)
            .await
            .map_err(|err| err.to_string());

        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (plugin, action, payload);
            Err("desktop plugins unavailable".into())
        }
    }
}
