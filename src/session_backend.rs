use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::lightos;
use crate::lightos_admin;
use crate::ssh_backend;
use crate::state::AppState;
use crate::tty_init::lightos_features_enabled;
use crate::validation::validate_selector;

#[derive(Debug, Deserialize)]
pub struct SessionBackendsQuery {
    name: String,
}

#[derive(Debug, Serialize)]
pub struct SessionBackendsState {
    selector: String,
    backends: Vec<SessionBackendInfo>,
}

#[derive(Debug, Serialize)]
pub struct SessionBackendInfo {
    id: &'static str,
    label: &'static str,
    available: bool,
    supports_terminal_transfer: bool,
    lightos_only: bool,
}

pub async fn get_session_backends(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<SessionBackendsQuery>,
) -> Result<Json<SessionBackendsState>, SessionBackendsError> {
    let selector = query.name.trim();
    if lightos_admin::is_client_selector(selector) {
        crate::client_terminal::authorize_client(&headers, selector)
            .await
            .map_err(|error| SessionBackendsError {
                status: error.status,
                message: error.to_string(),
            })?;
        return Ok(Json(SessionBackendsState {
            selector: selector.to_owned(),
            backends: remote_client_backends()
                .into_iter()
                .filter(|backend| {
                    backend.id != "herdr" || state.plugin.require_enabled("herdr").is_ok()
                })
                .collect(),
        }));
    }
    validate_selector(selector).map_err(|err| SessionBackendsError {
        status: StatusCode::BAD_REQUEST,
        message: err.message.unwrap_or_else(|| "invalid selector".to_owned()),
    })?;

    if ssh_backend::is_ssh_selector(selector) {
        ssh_backend::load_enabled_profile(&state.database(), selector).map_err(|err| {
            SessionBackendsError {
                status: StatusCode::FORBIDDEN,
                message: err
                    .message
                    .unwrap_or_else(|| "SSH profile is not available".to_owned()),
            }
        })?;
        return Ok(Json(SessionBackendsState {
            selector: selector.to_owned(),
            backends: vec![SessionBackendInfo {
                id: "ssh",
                label: "SSH",
                available: true,
                supports_terminal_transfer: true,
                lightos_only: false,
            }],
        }));
    }

    if !lightos_features_enabled() {
        return Err(SessionBackendsError {
            status: StatusCode::NOT_FOUND,
            message: "LightOS integration is disabled".to_owned(),
        });
    }

    lightos::authorize_selector(selector, true)
        .await
        .map_err(|err| SessionBackendsError {
            status: StatusCode::FORBIDDEN,
            message: err
                .message
                .unwrap_or_else(|| "selector is not authorized".to_owned()),
        })?;

    let mut backends = vec![SessionBackendInfo {
        id: "webshell",
        label: "WebShell native",
        available: true,
        supports_terminal_transfer: true,
        lightos_only: true,
    }];
    let login = append_hc_backend(&mut backends, selector).await?;
    let runtime = state
        .plugin
        .runtime(&state)
        .await
        .map_err(|err| SessionBackendsError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: err.to_string(),
        })?;
    for id in ["herdr", "rex", "zellij"] {
        let Some(label) = runtime.terminal_backend(id).await else {
            continue;
        };
        let available = if id == "rex" {
            crate::plugins::rex::socket::available(&state, selector, &login).await
        } else {
            lightos::target_command_available(selector, id)
                .await
                .unwrap_or(false)
        };
        if !available {
            continue;
        }
        backends.push(SessionBackendInfo {
            id,
            label,
            available: true,
            supports_terminal_transfer: false,
            lightos_only: true,
        });
    }

    Ok(Json(SessionBackendsState {
        selector: selector.to_owned(),
        backends,
    }))
}

async fn append_hc_backend(
    backends: &mut Vec<SessionBackendInfo>,
    selector: &str,
) -> Result<String, SessionBackendsError> {
    let login_user = lightos::login_user_for_selector(selector, true)
        .await
        .map_err(|error| SessionBackendsError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: error.to_string(),
        })?;
    if crate::hc::target::available(selector, &login_user)
        .await
        .map_err(|error| SessionBackendsError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: error.to_string(),
        })?
    {
        backends.push(SessionBackendInfo {
            id: "hc",
            label: "HC",
            available: true,
            supports_terminal_transfer: false,
            lightos_only: true,
        });
    }
    Ok(login_user)
}

fn remote_client_backends() -> Vec<SessionBackendInfo> {
    vec![
        SessionBackendInfo {
            id: "webshell",
            label: "WebShell native",
            available: true,
            supports_terminal_transfer: false,
            lightos_only: false,
        },
        SessionBackendInfo {
            id: "herdr",
            label: "Herdr",
            available: true,
            supports_terminal_transfer: false,
            lightos_only: false,
        },
    ]
}

#[derive(Debug)]
pub struct SessionBackendsError {
    status: StatusCode,
    message: String,
}

impl IntoResponse for SessionBackendsError {
    fn into_response(self) -> Response {
        (self.status, self.message).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::remote_client_backends;

    #[test]
    fn remote_clients_advertise_native_webshell_and_herdr() {
        let backends = remote_client_backends();
        assert_eq!(
            backends
                .iter()
                .map(|backend| backend.id)
                .collect::<Vec<_>>(),
            vec!["webshell", "herdr"]
        );
        assert!(backends.iter().all(|backend| !backend.lightos_only));
    }
}
