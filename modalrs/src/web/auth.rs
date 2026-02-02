use axum::{
    extract::FromRequestParts,
    http::{StatusCode, header::AUTHORIZATION, request::Parts},
};

pub struct ModalAuth {
    pub token_id: String,
    pub token_secret: String,
}

impl ModalAuth {
    /// Create ModalClient with these credentials
    pub async fn connect(&self) -> Result<modal_rs::ModalClient, modal_rs::Error> {
        modal_rs::ModalClient::connect_with_credentials(&self.token_id, &self.token_secret).await
    }
}

impl<S> FromRequestParts<S> for ModalAuth
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or((StatusCode::UNAUTHORIZED, "Missing Authorization header"))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or((StatusCode::UNAUTHORIZED, "Invalid Authorization format"))?;

        let (token_id, token_secret) = token.split_once(':').ok_or((
            StatusCode::UNAUTHORIZED,
            "Invalid token format (expected id:secret)",
        ))?;

        Ok(ModalAuth {
            token_id: token_id.to_string(),
            token_secret: token_secret.to_string(),
        })
    }
}
