pub mod auth;
pub mod sandboxes;

use axum::{
    Router,
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use include_dir::{Dir, include_dir};
use mime_guess::MimeGuess;
use tower_http::services::ServeDir;

static WEB_DIST: Dir = include_dir!("$CARGO_MANIFEST_DIR/web/dist");

pub fn static_files(frontend_dir: Option<&str>) -> Router {
    if let Some(dir) = frontend_dir {
        return Router::new().fallback_service(
            axum::routing::get_service(
                ServeDir::new(dir)
                    .append_index_html_on_directories(true)
                    .fallback(ServeDir::new(dir).append_index_html_on_directories(true)),
            )
            .handle_error(|_| async { StatusCode::NOT_FOUND }),
        );
    }

    Router::new().fallback(get(serve_embedded))
}

fn embedded_response(path: &str) -> Option<Response> {
    let file = WEB_DIST.get_file(path)?;
    let mime = MimeGuess::from_path(path).first_or_octet_stream();
    let mut response = Response::new(Body::from(file.contents().to_vec()));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        mime.as_ref()
            .parse()
            .unwrap_or_else(|_| header::HeaderValue::from_static("application/octet-stream")),
    );
    Some(response)
}

async fn serve_embedded(uri: Uri) -> Response {
    let mut path = uri.path().trim_start_matches('/').to_string();
    if path.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if path.is_empty() {
        path = "index.html".to_string();
    }
    if path.ends_with('/') {
        path.push_str("index.html");
    }

    embedded_response(&path)
        .or_else(|| embedded_response("index.html"))
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn embedded_index_serves_html() {
        let app = static_files(None);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        assert!(content_type.starts_with("text/html"));
    }

    #[tokio::test]
    async fn embedded_fallback_serves_index() {
        let app = static_files(None);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/nonexistent/route")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        assert!(content_type.starts_with("text/html"));
    }
}
