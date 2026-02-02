use axum::{
    Router,
    routing::{get, post},
};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use super::{routes, state::AppState, ws};
use crate::commands::web::WebArgs;

pub async fn start(args: WebArgs) -> anyhow::Result<()> {
    let state = Arc::new(AppState::new());

    let api_routes = Router::new()
        // Auth
        .route("/api/auth/validate", post(routes::auth::validate_token))
        // Sandboxes
        .route("/api/sandboxes", get(routes::sandboxes::list))
        .route("/api/sandboxes/{id}", get(routes::sandboxes::get))
        .route(
            "/api/sandboxes/{id}/terminate",
            post(routes::sandboxes::terminate),
        )
        // WebSocket shell
        .route("/api/sandboxes/{id}/shell", get(ws::shell::handler));

    let app = Router::new()
        .merge(api_routes)
        // Serve static frontend files at root
        .fallback_service(routes::static_files(args.frontend_dir.as_deref()))
        .layer(CorsLayer::permissive()) // Tighten for production
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", args.bind, args.port).parse()?;
    println!("Web UI available at http://{}", addr);

    if args.open {
        let _ = open::that(format!("http://{}", addr));
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
