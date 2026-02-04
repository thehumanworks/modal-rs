use axum::{
    Json,
    extract::ConnectInfo,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

use crate::web::{auth::ModalAuth, error::ApiError};

#[derive(Serialize)]
pub struct ValidateResponse {
    valid: bool,
}

#[derive(Serialize, Deserialize)]
pub struct LocalConfigResponse {
    token_id: String,
    token_secret: String,
    source: String,
}

/// POST /api/auth/validate
pub async fn validate_token(auth: ModalAuth) -> Result<Json<ValidateResponse>, ApiError> {
    // Try to connect - if it succeeds, the token is valid
    let _client = auth.connect().await?;

    Ok(Json(ValidateResponse { valid: true }))
}

/// GET /api/auth/local-config
pub async fn local_config(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Result<Response, ApiError> {
    if !addr.ip().is_loopback() {
        return Err(ApiError::Forbidden(
            "Local config access is only available from loopback".to_string(),
        ));
    }

    match modal_rs::config::read_modal_config() {
        Ok(config) => Ok(Json(LocalConfigResponse {
            token_id: config.token_id,
            token_secret: config.token_secret,
            source: "modal.toml".to_string(),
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
    use axum::response::IntoResponse;
    use std::path::PathBuf;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        previous: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            unsafe {
                std::env::set_var(key, value);
            }
            Self { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.previous {
                unsafe {
                    std::env::set_var(self.key, value);
                }
            } else {
                unsafe {
                    std::env::remove_var(self.key);
                }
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

    #[tokio::test]
    async fn local_config_is_forbidden_when_disabled() {
        let result = local_config(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 1234)))).await;
        let response = result.unwrap_err().into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn local_config_returns_no_content_when_missing() {
        let _guard = ENV_LOCK.lock().unwrap();
        let config_path = temp_path("missing");
        let _env_config = EnvGuard::set("MODAL_CONFIG_PATH", &config_path.to_string_lossy());
        let _env_token_id = EnvGuard::set("MODAL_TOKEN_ID", "");
        let _env_token_secret = EnvGuard::set("MODAL_TOKEN_SECRET", "");
        let _env_profile = EnvGuard::set("MODAL_PROFILE", "");

        let response = local_config(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1234))))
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
        let _env_config = EnvGuard::set("MODAL_CONFIG_PATH", &config_path.to_string_lossy());
        let _env_token_id = EnvGuard::set("MODAL_TOKEN_ID", "");
        let _env_token_secret = EnvGuard::set("MODAL_TOKEN_SECRET", "");
        let _env_profile = EnvGuard::set("MODAL_PROFILE", "");

        let response = local_config(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1234))))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("read body");
        let parsed: LocalConfigResponse = serde_json::from_slice(&body).expect("parse json");
        assert_eq!(parsed.token_id, "id_local");
        assert_eq!(parsed.token_secret, "secret_local");
        assert_eq!(parsed.source, "modal.toml");
    }
}
