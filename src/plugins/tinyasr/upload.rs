//! Raw binary upload; keep model-sized bodies out of Connect RPC and voice uploads.
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use futures::StreamExt;
use neko_plugin::{InvokeRequest, TargetRequest};
use tokio::sync::Semaphore;

use super::{ID, model::PACKS};
use crate::state::AppState;
use crate::voice_input::asr_http_error;

static SLOT: Semaphore = Semaphore::const_new(1);
const BINARY: &str = "application/octet-stream";
type HttpError = (StatusCode, String);

async fn read_model(request: Request) -> Result<Vec<u8>, HttpError> {
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .is_none_or(|value| value != BINARY)
    {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "expected a binary model file".into(),
        ));
    }
    let limit = PACKS
        .iter()
        .map(|p| p.bytes.max(p.compressed_bytes))
        .max()
        .unwrap_or_default();
    let too_large = || {
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            "TinyASR model is too large".into(),
        )
    };
    let size = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse().ok())
        .unwrap_or(0);
    if size > limit {
        return Err(too_large());
    }
    let mut data = Vec::with_capacity(size);
    let mut stream = request.into_body().into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "model upload interrupted".to_owned(),
            )
        })?;
        if chunk.len() > limit - data.len() {
            return Err(too_large());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

pub(crate) async fn upload(
    State(state): State<Arc<AppState>>,
    request: Request,
) -> Result<([(header::HeaderName, &'static str); 1], Vec<u8>), HttpError> {
    state
        .plugin
        .require_asr_provider(ID)
        .map_err(asr_http_error)?;
    let _permit = SLOT.try_acquire().map_err(|_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            "another model upload is in progress".to_owned(),
        )
    })?;
    let payload = tokio::time::timeout(Duration::from_mins(4), read_model(request))
        .await
        .map_err(|_| {
            (
                StatusCode::REQUEST_TIMEOUT,
                "model upload timed out".to_owned(),
            )
        })??;
    let runtime = state.plugin.runtime(&state).await.map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "ASR plugin runtime is unavailable".to_owned(),
        )
    })?;
    // Runtime rechecks enablement after transfer and drains installation before disable.
    let reply = runtime
        .invoke(
            ID,
            InvokeRequest {
                operation: "upload".into(),
                content_type: BINARY.into(),
                target: TargetRequest::default(),
                payload,
            },
        )
        .await
        .map_err(asr_http_error)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], reply.payload))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    #[tokio::test]
    async fn upload_body_is_binary_and_bounded() {
        let body = |mime: &'static str, size: u64| {
            Request::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::CONTENT_LENGTH, size)
                .body(Body::from("abc"))
                .unwrap()
        };
        assert_eq!(
            read_model(body("text/plain", 3)).await.unwrap_err().0,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert_eq!(
            read_model(body(BINARY, 100_000_000)).await.unwrap_err().0,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(read_model(body(BINARY, 3)).await.unwrap(), b"abc");
    }
}
