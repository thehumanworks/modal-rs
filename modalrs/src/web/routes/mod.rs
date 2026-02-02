pub mod auth;
pub mod sandboxes;

use axum::http::StatusCode;
use tower_http::services::ServeDir;

pub fn static_files(frontend_dir: Option<&str>) -> axum::routing::MethodRouter {
    let dir = frontend_dir.unwrap_or("web/dist");

    axum::routing::get_service(
        ServeDir::new(dir)
            .append_index_html_on_directories(true)
            .fallback(ServeDir::new(dir).append_index_html_on_directories(true)),
    )
    .handle_error(|_| async { StatusCode::NOT_FOUND })
}
