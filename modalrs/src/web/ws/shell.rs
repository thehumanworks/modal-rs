use axum::{
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};

use crate::io::InputBatcher;
use crate::web::{error::ApiError, state::AppState};

/// Coalescing interval for batching stdout/stderr (targeting ~120fps)
const COALESCE_INTERVAL_MS: u64 = 8;
/// Initial buffer capacity for coalesced output
const COALESCE_BUFFER_CAPACITY: usize = 4096;
/// Input batching threshold (bytes)
const INPUT_BATCH_THRESHOLD: usize = 4096;
/// Input batching flush delay (ms)
const INPUT_FLUSH_DELAY_MS: u64 = 3;
/// Keepalive ping interval (seconds) - 15s is safe for most proxies/load balancers
const PING_INTERVAL_SECS: u64 = 15;

#[derive(Deserialize)]
pub struct ShellQuery {
    /// Modal token in format "token_id:token_secret"
    token: String,
    /// Initial terminal columns
    cols: Option<u32>,
    /// Initial terminal rows
    rows: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
enum ControlMessage {
    #[serde(rename = "resize")]
    Resize { cols: u32, rows: u32 },
    #[serde(rename = "exit")]
    Exit { code: i32, signal: Option<i32> },
    #[serde(rename = "error")]
    Error { message: String },
    #[serde(rename = "ping")]
    Ping { timestamp: u64 },
    #[serde(rename = "pong")]
    Pong { timestamp: u64 },
}

/// WebSocket upgrade handler
pub async fn handler(
    ws: WebSocketUpgrade,
    Path(sandbox_id): Path<String>,
    Query(query): Query<ShellQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<Response, ApiError> {
    // Parse token
    let (token_id, token_secret) = query
        .token
        .split_once(':')
        .ok_or_else(|| ApiError::BadRequest("Invalid token format".to_string()))?;

    let token_id = token_id.to_string();
    let token_secret = token_secret.to_string();
    let cols = query.cols.unwrap_or(80);
    let rows = query.rows.unwrap_or(24);

    Ok(ws.on_upgrade(move |socket| {
        handle_socket(
            socket,
            sandbox_id,
            token_id,
            token_secret,
            cols,
            rows,
            state,
        )
    }))
}

async fn handle_socket(
    socket: WebSocket,
    sandbox_id: String,
    token_id: String,
    token_secret: String,
    cols: u32,
    rows: u32,
    state: Arc<AppState>,
) {
    // Track active session
    {
        let mut sessions = state.active_sessions.write().await;
        *sessions.entry(sandbox_id.clone()).or_insert(0) += 1;
    }

    // Run shell session
    if let Err(e) = run_shell_session(
        socket,
        &sandbox_id,
        &token_id,
        &token_secret,
        cols,
        rows,
        &state,
    )
    .await
    {
        eprintln!("Shell session error for {}: {}", sandbox_id, e);
    }

    // Remove session tracking
    {
        let mut sessions = state.active_sessions.write().await;
        if let Some(count) = sessions.get_mut(&sandbox_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                sessions.remove(&sandbox_id);
            }
        }
    }
}

async fn run_shell_session(
    socket: WebSocket,
    sandbox_id: &str,
    token_id: &str,
    token_secret: &str,
    cols: u32,
    rows: u32,
    state: &Arc<AppState>,
) -> anyhow::Result<()> {
    // Get or create cached Modal client (connection pooling)
    let mut client = state
        .get_or_create_modal_client(token_id, token_secret)
        .await?;
    let sandbox = client.sandboxes().from_id(sandbox_id).await?;

    // Configure PTY
    let pty =
        modal_rs::SandboxPtyInfo::shell(rows, cols).with_env_term("xterm-256color".to_string());

    let options =
        modal_rs::SandboxExecOptions::new(vec!["/bin/bash".to_string()]).with_pty_info(pty);

    // Start exec stream
    let mut exec = client.sandboxes().exec_stream(&sandbox, options).await?;

    let mut stdout_rx = exec
        .take_stdout()
        .ok_or_else(|| anyhow::anyhow!("No stdout"))?;
    let mut stderr_rx = exec
        .take_stderr()
        .ok_or_else(|| anyhow::anyhow!("No stderr"))?;
    let wait_handle = exec
        .take_wait()
        .ok_or_else(|| anyhow::anyhow!("No wait handle"))?;

    // Split WebSocket
    let (mut ws_tx, mut ws_rx) = socket.split();

    // Channel for outgoing messages
    let (out_tx, mut out_rx) = mpsc::channel::<Message>(32);

    // Task: Forward stdout to WebSocket with coalescing (binary frames)
    let out_tx_stdout = out_tx.clone();
    let stdout_task = tokio::spawn(async move {
        let mut buffer = Vec::with_capacity(COALESCE_BUFFER_CAPACITY);
        let mut interval = tokio::time::interval(Duration::from_millis(COALESCE_INTERVAL_MS));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                biased;
                chunk = stdout_rx.recv() => {
                    match chunk {
                        Some(Ok(data)) if !data.is_empty() => buffer.extend_from_slice(&data),
                        Some(Ok(_)) => {} // empty data, skip
                        Some(Err(e)) => {
                            // Send error to client before breaking
                            let error_msg = ControlMessage::Error {
                                message: format!("stdout error: {}", e),
                            };
                            if let Ok(json) = serde_json::to_string(&error_msg) {
                                let _ = out_tx_stdout.send(Message::Text(json.into())).await;
                            }
                            break;
                        }
                        None => break, // channel closed
                    }
                }
                _ = interval.tick() => {
                    if !buffer.is_empty() {
                        let data = std::mem::replace(&mut buffer, Vec::with_capacity(COALESCE_BUFFER_CAPACITY));
                        if out_tx_stdout.send(Message::Binary(data.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
        // Flush remaining data
        if !buffer.is_empty() {
            let _ = out_tx_stdout.send(Message::Binary(buffer.into())).await;
        }
    });

    // Task: Forward stderr to WebSocket with coalescing (binary frames)
    let out_tx_stderr = out_tx.clone();
    let stderr_task = tokio::spawn(async move {
        let mut buffer = Vec::with_capacity(COALESCE_BUFFER_CAPACITY);
        let mut interval = tokio::time::interval(Duration::from_millis(COALESCE_INTERVAL_MS));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                biased;
                chunk = stderr_rx.recv() => {
                    match chunk {
                        Some(Ok(data)) if !data.is_empty() => buffer.extend_from_slice(&data),
                        Some(Ok(_)) => {}
                        Some(Err(e)) => {
                            // Send error to client before breaking
                            let error_msg = ControlMessage::Error {
                                message: format!("stderr error: {}", e),
                            };
                            if let Ok(json) = serde_json::to_string(&error_msg) {
                                let _ = out_tx_stderr.send(Message::Text(json.into())).await;
                            }
                            break;
                        }
                        None => break,
                    }
                }
                _ = interval.tick() => {
                    if !buffer.is_empty() {
                        let data = std::mem::replace(&mut buffer, Vec::with_capacity(COALESCE_BUFFER_CAPACITY));
                        if out_tx_stderr.send(Message::Binary(data.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
        // Flush remaining data
        if !buffer.is_empty() {
            let _ = out_tx_stderr.send(Message::Binary(buffer.into())).await;
        }
    });

    // Task: Send queued messages to WebSocket
    let send_task = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    // Task: Send keepalive pings (non-blocking)
    let out_tx_ping = out_tx.clone();
    let ping_task = tokio::spawn(async move {
        // Small delay before first ping to let connection stabilize
        tokio::time::sleep(Duration::from_secs(1)).await;

        let mut interval = tokio::time::interval(Duration::from_secs(PING_INTERVAL_SECS));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            interval.tick().await;
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let ping_msg = ControlMessage::Ping { timestamp };
            if let Ok(json) = serde_json::to_string(&ping_msg) {
                // Non-blocking: if channel is full, skip ping (connection is active anyway)
                match out_tx_ping.try_send(Message::Text(json.into())) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {} // Channel busy, skip
                    Err(mpsc::error::TrySendError::Closed(_)) => break,
                }
            }
        }
    });

    // Task: Process WebSocket input with batching
    let out_tx_recv = out_tx.clone();
    let recv_task = tokio::spawn(async move {
        let mut batcher = InputBatcher::new(INPUT_BATCH_THRESHOLD);
        let mut timer_active = false;
        let timer = tokio::time::sleep(Duration::from_secs(3600));
        tokio::pin!(timer);
        let flush_delay = Duration::from_millis(INPUT_FLUSH_DELAY_MS);

        loop {
            tokio::select! {
                biased;
                // Flush timer fires
                _ = &mut timer, if timer_active => {
                    if !batcher.is_empty() {
                        let data = batcher.take();
                        if let Err(e) = exec.write_stdin(&data).await {
                            let error_msg = ControlMessage::Error {
                                message: format!("stdin write error: {}", e),
                            };
                            if let Ok(json) = serde_json::to_string(&error_msg) {
                                let _ = out_tx_recv.send(Message::Text(json.into())).await;
                            }
                            break;
                        }
                    }
                    timer_active = false;
                }
                // WebSocket message arrives
                msg = ws_rx.next() => {
                    match msg {
                        Some(Ok(Message::Binary(data))) => {
                            // Terminal input -> batched stdin
                            if batcher.push(&data) {
                                let data = batcher.take();
                                if let Err(e) = exec.write_stdin(&data).await {
                                    let error_msg = ControlMessage::Error {
                                        message: format!("stdin write error: {}", e),
                                    };
                                    if let Ok(json) = serde_json::to_string(&error_msg) {
                                        let _ = out_tx_recv.send(Message::Text(json.into())).await;
                                    }
                                    break;
                                }
                                timer_active = false;
                            } else if !timer_active {
                                timer.as_mut().reset(Instant::now() + flush_delay);
                                timer_active = true;
                            }
                        }
                        Some(Ok(Message::Text(text))) => {
                            // Control message (JSON)
                            if let Ok(ctrl) = serde_json::from_str::<ControlMessage>(&text) {
                                match ctrl {
                                    ControlMessage::Resize { cols: _, rows: _ } => {
                                        // NOTE: Modal API does not support runtime PTY resize.
                                        // PTY dimensions are set only at exec start via SandboxPtyInfo.
                                    }
                                    ControlMessage::Pong { timestamp: _ } => {
                                        // Client responded to ping - connection is alive
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => break,
                        Some(Err(_)) | Some(Ok(_)) => {}
                    }
                }
            }
        }

        // Flush remaining buffered input
        if !batcher.is_empty() {
            let data = batcher.take();
            let _ = exec.write_stdin(&data).await;
        }
        exec.close_stdin().await.ok();
    });

    // Wait for exit
    let exit_result = wait_handle.await;

    // Send exit message
    if let Ok(Ok(status)) = exit_result {
        let exit_msg = match status {
            modal_rs::SandboxExecExitStatus::Code(code) => {
                ControlMessage::Exit { code, signal: None }
            }
            modal_rs::SandboxExecExitStatus::Signal(sig) => ControlMessage::Exit {
                code: -1,
                signal: Some(sig),
            },
        };
        let _ = out_tx
            .send(Message::Text(
                serde_json::to_string(&exit_msg).unwrap().into(),
            ))
            .await;
    }

    // Cleanup
    drop(out_tx);
    stdout_task.abort();
    stderr_task.abort();
    recv_task.abort();
    ping_task.abort();
    let _ = send_task.await;

    Ok(())
}
