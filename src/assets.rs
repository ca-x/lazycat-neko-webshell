use axum::body::Body;
use axum::extract::Path;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, EXPIRES, PRAGMA};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use headers::{ETag, HeaderMapExt as _, IfNoneMatch};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::embedded_frontend::{EmbeddedAsset, FRONTEND_ASSETS};

pub fn security_header(
    name: HeaderName,
    value: &'static str,
) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
}

pub async fn index() -> Response {
    match embedded_asset("index.html") {
        Some(asset) => {
            no_store(([(CONTENT_TYPE, "text/html; charset=utf-8")], asset.bytes).into_response())
        }
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            "frontend assets are not embedded; run npm run build before cargo build",
        )
            .into_response(),
    }
}

fn no_store(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate, max-age=0"),
    );
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(EXPIRES, HeaderValue::from_static("0"));
    response
}

pub async fn frontend_asset(Path(path): Path<String>, headers: HeaderMap) -> Response {
    serve_asset(&format!("assets/{path}"), &headers)
}

pub async fn frontend_font(Path(path): Path<String>, headers: HeaderMap) -> Response {
    serve_asset(&format!("fonts/{path}"), &headers)
}

pub async fn frontend_license(Path(path): Path<String>, headers: HeaderMap) -> Response {
    serve_asset(&format!("licenses/{path}"), &headers)
}

pub async fn frontend_icon(headers: HeaderMap) -> Response {
    serve_asset("icon.png", &headers)
}

fn embedded_asset(path: &str) -> Option<&'static EmbeddedAsset> {
    FRONTEND_ASSETS
        .binary_search_by_key(&path, |asset| asset.path)
        .ok()
        .map(|index| &FRONTEND_ASSETS[index])
}

fn serve_asset(path: &str, headers: &HeaderMap) -> Response {
    embedded_asset(path).map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |asset| asset_response(asset, headers),
    )
}

fn asset_response(asset: &EmbeddedAsset, headers: &HeaderMap) -> Response {
    let etag: ETag = asset
        .etag
        .parse()
        .expect("build-generated quoted SHA-256 ETag");
    let mut response = if headers
        .typed_get::<IfNoneMatch>()
        .is_some_and(|condition| !condition.precondition_passes(&etag))
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let content_type = mime_guess::from_path(asset.path).first_or_octet_stream();
        let mut response = Response::new(Body::from(asset.bytes));
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_str(content_type.essence_str()).expect("valid MIME type"),
        );
        response
    };
    let cache_control = if asset.path.starts_with("assets/") {
        // Vite includes a content hash in bundle filenames.
        "public, max-age=31536000, immutable"
    } else {
        "public, no-cache"
    };
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(cache_control));
    response.headers_mut().typed_insert(etag);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header::{ETAG, IF_NONE_MATCH};
    use http_body::Body as _;

    #[test]
    fn stable_urls_revalidate_and_reuse_the_body_only_on_a_match() {
        let font = EmbeddedAsset {
            path: "fonts/mono.ttf",
            bytes: b"font",
            etag: "\"current\"",
        };
        for (condition, status) in [
            ("W/\"current\"", StatusCode::NOT_MODIFIED),
            ("\"old\", \"current\"", StatusCode::NOT_MODIFIED),
            ("*", StatusCode::NOT_MODIFIED),
            ("\"old\"", StatusCode::OK),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(IF_NONE_MATCH, HeaderValue::from_static(condition));
            let response = asset_response(&font, &headers);
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()[ETAG], font.etag);
            assert_eq!(response.headers()[CACHE_CONTROL], "public, no-cache");
            assert_eq!(
                response.body().is_end_stream(),
                status == StatusCode::NOT_MODIFIED
            );
        }
        let bundle = EmbeddedAsset {
            path: "assets/index-v1.js",
            ..font
        };
        assert_eq!(
            asset_response(&bundle, &HeaderMap::new()).headers()[CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
    }
}
