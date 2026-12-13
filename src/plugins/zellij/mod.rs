use neko_plugin::{PluginError, Resources, RuntimePlugin};
use std::sync::Arc;

struct Zellij;

impl RuntimePlugin for Zellij {
    fn id(&self) -> &'static str {
        "zellij"
    }
    fn terminal_backend(&self) -> Option<&'static str> {
        Some("zellij")
    }
}

#[allow(clippy::unnecessary_wraps)]
pub fn register(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Zellij))
}

pub fn launch_script(selector: &str) -> String {
    let suffix: String = selector
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    format!(
        r#"if ! command -v zellij >/dev/null 2>&1 || ! zellij --version >/dev/null 2>&1; then
  echo "zellij is not installed in this instance."
  exit 127
fi
exec zellij attach --create 'webshell-{suffix}'"#
    )
}
