use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use std::sync::Arc;

use crate::web::{auth::ModalAuth, error::ApiError, state::AppState};

#[derive(Serialize)]
pub struct ValidateResponse {
    valid: bool,
}

#[derive(Serialize)]
pub struct LocalConfigResponse {
    token_id: String,
    token_secret: String,
    source: &'static str,
}

/// POST /api/auth/validate
pub async fn validate_token(auth: ModalAuth) -> Result<Json<ValidateResponse>, ApiError> {
    // Try to connect - if it succeeds, the token is valid
    let _client = auth.connect().await?;

    Ok(Json(ValidateResponse { valid: true }))
}

/// GET /api/auth/local-config
pub async fn local_config(State(state): State<Arc<AppState>>) -> Result<Response, ApiError> {
    if !state.allow_local_config() {
        return Err(ApiError::Forbidden(
            "Local config access is only available on loopback binds".to_string(),
        ));
    }

    match modal_rs::config::read_modal_config() {
        Ok(config) => Ok(Json(LocalConfigResponse {
            token_id: config.token_id,
            token_secret: config.token_secret,
            source: "modal.toml",
        })
        .into_response()),
        Err(modal_rs::Error::Config(_)) => Ok(StatusCode::NO_CONTENT.into_response()),
        Err(err) => {
            eprintln!("Failed to read Modal config for web UI: {}", err);
            Err(ApiError::Internal(
                "Failed to read local Modal config".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, http::Request, routing::get};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use tower::ServiceExt;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        previous: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.previous {
                std::env::set_var(self.key, value);
            } else {
                std::env::remove_var(self.key);
            }
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("modalrs-{name}-{nanos}.toml"))
    }

    fn app_with_state(state: Arc<AppState>) -> Router {
        Router::new()
            .route("/api/auth/local-config", get(local_config))
            .with_state(state)
    }

    #[tokio::test]
    async fn local_config_is_forbidden_when_disabled() {
        let state = Arc::new(AppState::new(false));
        let response = app_with_state(state)
            .oneshot(
                Request::builder()
                    .uri("/api/auth/local-config")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn local_config_returns_no_content_when_missing() {
        let _guard = ENV_LOCK.lock().unwrap();
        let config_path = temp_path("missing");
        let _env = EnvGuard::set("MODAL_CONFIG_PATH", &config_path.to_string_lossy());

        let state = Arc::new(AppState::new(true));
        let response = app_with_state(state)
            .oneshot(
                Request::builder()
                    .uri("/api/auth/local-config")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn local_config_returns_credentials() {
        let _guard = ENV_LOCK.lock().unwrap();
        let config_path = temp_path("valid");
        std::fs::write(
            &config_path,
            r#"
[default]
token_id = "id_local"
token_secret = "secret_local"
"#,
        )
        .expect("write config");
        let _env = EnvGuard::set("MODAL_CONFIG_PATH", &config_path.to_string_lossy());

        let state = Arc::new(AppState::new(true));
        let response = app_with_state(state)
            .oneshot(
                Request::builder()
                    .uri("/api/auth/local-config")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("read body");
        let parsed: LocalConfigResponse =
            serde_json::from_slice(&body).expect("parse json");
        assert_eq!(parsed.token_id, "id_local");
        assert_eq!(parsed.token_secret, "secret_local");
        assert_eq!(parsed.source, "modal.toml");
    }
}
