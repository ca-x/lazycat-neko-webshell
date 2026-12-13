use crate::{herdr, state::AppState};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use neko_plugin::{PluginError, Resources, RuntimePlugin};
use std::sync::Arc;

async fn enabled(State(state): State<Arc<AppState>>, request: Request, next: Next) -> Response {
    if let Err(error) = state.plugin.require_enabled("herdr") {
        return (StatusCode::FORBIDDEN, error.to_string()).into_response();
    }
    next.run(request).await
}

pub(crate) fn routes(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/ws/herdr", get(herdr::herdr_ws))
        .route(
            "/api/herdr",
            get(herdr::get_herdr_state).post(herdr::post_herdr_action),
        )
        .route("/api/herdr/runtime", get(herdr::get_herdr_runtime_status))
        .route(
            "/api/herdr/machines",
            get(herdr::machines::list).post(herdr::machines::mutate),
        )
        .route("/api/herdr/machines/setup", get(herdr::machines::setup))
        .route("/api/herdr/handoff", post(herdr::post_herdr_handoff))
        .route("/api/herdr/socket", post(herdr::post_herdr_socket))
        .route(
            "/api/herdr/lazycat-notification",
            post(crate::herdr_notifications::post_herdr_lazycat_notification)
                .layer(DefaultBodyLimit::max(4 * 1024)),
        )
        .route(
            "/api/herdr/output-sequence",
            post(herdr::post_herdr_output_sequence),
        )
        .route_layer(middleware::from_fn_with_state(state, enabled))
}

struct Herdr;

impl RuntimePlugin for Herdr {
    fn id(&self) -> &'static str {
        "herdr"
    }
    fn terminal_backend(&self) -> Option<&'static str> {
        Some("Herdr")
    }
}

#[allow(clippy::unnecessary_wraps)]
pub fn register(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(Herdr))
}

pub fn launch_script() -> &'static str {
    r#"unset HERDR_ENV
if [ -n "${HOME:-}" ] && [ -x "$HOME/.local/bin/herdr" ]; then
  exec "$HOME/.local/bin/herdr"
fi
if [ -n "${HOME:-}" ] && [ -x "$HOME/bin/herdr" ]; then
  exec "$HOME/bin/herdr"
fi
if command -v herdr >/dev/null 2>&1; then
  exec herdr
fi
  echo "Herdr is not installed in this instance."
  exit 127
"#
}
