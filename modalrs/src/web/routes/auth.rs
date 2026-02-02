use axum::Json;
use serde::Serialize;

use crate::web::{auth::ModalAuth, error::ApiError};

#[derive(Serialize)]
pub struct ValidateResponse {
    valid: bool,
}

/// POST /api/auth/validate
pub async fn validate_token(auth: ModalAuth) -> Result<Json<ValidateResponse>, ApiError> {
    // Try to connect - if it succeeds, the token is valid
    let _client = auth.connect().await?;

    Ok(Json(ValidateResponse { valid: true }))
}
