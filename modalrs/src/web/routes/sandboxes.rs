use axum::{
    Json,
    extract::{Path, State},
};
use serde::Serialize;
use std::sync::Arc;

use crate::web::{auth::ModalAuth, error::ApiError, state::AppState};

#[derive(Serialize)]
pub struct SandboxListItem {
    pub id: String,
    pub name: Option<String>,
    pub created_at: f64,
    pub status: String, // "running", "finished"
}

#[derive(Serialize)]
pub struct SandboxDetail {
    pub id: String,
    pub name: Option<String>,
    pub created_at: f64,
    pub tunnels: Vec<TunnelInfo>,
}

#[derive(Serialize)]
pub struct TunnelInfo {
    pub container_port: u32,
    pub host: String,
    pub port: u32,
}

/// GET /api/sandboxes
pub async fn list(
    auth: ModalAuth,
    State(_state): State<Arc<AppState>>,
) -> Result<Json<Vec<SandboxListItem>>, ApiError> {
    let mut client = auth.connect().await?;

    let sandboxes = client
        .sandboxes()
        .list(modal_rs::SandboxListOptions::default())
        .await?;

    let items: Vec<SandboxListItem> = sandboxes
        .into_iter()
        .map(|s| SandboxListItem {
            id: s.id,
            name: s.name,
            created_at: s.created_at,
            status: if s
                .task_info
                .as_ref()
                .map(|t| t.finished_at > 0.0)
                .unwrap_or(false)
            {
                "finished".to_string()
            } else {
                "running".to_string()
            },
        })
        .collect();

    Ok(Json(items))
}

/// GET /api/sandboxes/:id
pub async fn get(
    auth: ModalAuth,
    Path(sandbox_id): Path<String>,
) -> Result<Json<SandboxDetail>, ApiError> {
    let mut client = auth.connect().await?;
    let sandbox = client.sandboxes().from_id(&sandbox_id).await?;

    let tunnels = client
        .sandboxes()
        .tunnels(&sandbox, 2.0)
        .await
        .unwrap_or_default();

    let tunnel_info: Vec<TunnelInfo> = tunnels
        .values()
        .map(|t| TunnelInfo {
            container_port: t.container_port,
            host: t.host.clone(),
            port: t.port,
        })
        .collect();

    Ok(Json(SandboxDetail {
        id: sandbox_id,
        name: None,
        created_at: 0.0,
        tunnels: tunnel_info,
    }))
}

/// POST /api/sandboxes/:id/terminate
pub async fn terminate(
    auth: ModalAuth,
    Path(sandbox_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let mut client = auth.connect().await?;
    let sandbox = client.sandboxes().from_id(&sandbox_id).await?;
    sandbox.terminate(&mut client).await?;

    Ok(Json(serde_json::json!({ "success": true })))
}
