use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Cached Modal client keyed by token credentials
#[derive(Clone)]
pub struct CachedModalClient {
    pub client: modal_rs::ModalClient,
    /// Last used timestamp for potential cleanup
    pub last_used: std::time::Instant,
}

/// Shared application state
pub struct AppState {
    /// Active WebSocket sessions (sandbox_id -> session count)
    pub active_sessions: RwLock<HashMap<String, usize>>,
    /// Cached Modal clients (token_hash -> client)
    /// Key is hash of token_id to avoid storing secrets in map keys
    modal_clients: RwLock<HashMap<u64, CachedModalClient>>,
    /// Whether local config credentials may be served to the web UI.
    allow_local_config: bool,
}

impl AppState {
    pub fn new(allow_local_config: bool) -> Self {
        Self {
            active_sessions: RwLock::new(HashMap::new()),
            modal_clients: RwLock::new(HashMap::new()),
            allow_local_config,
        }
    }

    /// Add a session for a sandbox
    #[allow(dead_code)]
    pub async fn add_session(&self, sandbox_id: &str) {
        let mut sessions = self.active_sessions.write().await;
        *sessions.entry(sandbox_id.to_string()).or_insert(0) += 1;
    }

    /// Remove a session for a sandbox
    #[allow(dead_code)]
    pub async fn remove_session(&self, sandbox_id: &str) {
        let mut sessions = self.active_sessions.write().await;
        if let Some(count) = sessions.get_mut(sandbox_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                sessions.remove(sandbox_id);
            }
        }
    }

    /// Get the session count for a sandbox
    #[allow(dead_code)]
    pub async fn session_count(&self, sandbox_id: &str) -> usize {
        let sessions = self.active_sessions.read().await;
        sessions.get(sandbox_id).copied().unwrap_or(0)
    }

    pub fn allow_local_config(&self) -> bool {
        self.allow_local_config
    }

    /// Get or create a cached Modal client for the given credentials.
    ///
    /// The client is cached by token_id hash to avoid repeated connection overhead.
    /// ModalClient is Clone-friendly (wraps a tonic Channel which is cheap to clone).
    pub async fn get_or_create_modal_client(
        self: &Arc<Self>,
        token_id: &str,
        token_secret: &str,
    ) -> Result<modal_rs::ModalClient, modal_rs::Error> {
        use std::hash::{Hash, Hasher};

        // Hash the token_id for cache key (don't store raw credentials in keys)
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        token_id.hash(&mut hasher);
        token_secret.hash(&mut hasher);
        let key = hasher.finish();

        // Check cache first (read lock)
        {
            let clients = self.modal_clients.read().await;
            if let Some(cached) = clients.get(&key) {
                return Ok(cached.client.clone());
            }
        }

        // Create new client (outside lock to avoid holding during async connect)
        let client =
            modal_rs::ModalClient::connect_with_credentials(token_id, token_secret).await?;

        // Store in cache (write lock)
        {
            let mut clients = self.modal_clients.write().await;
            // Double-check in case another task created it while we were connecting
            if let Some(cached) = clients.get(&key) {
                return Ok(cached.client.clone());
            }
            clients.insert(
                key,
                CachedModalClient {
                    client: client.clone(),
                    last_used: std::time::Instant::now(),
                },
            );
        }

        Ok(client)
    }

    /// Remove stale clients that haven't been used recently.
    /// Call periodically to prevent unbounded cache growth.
    #[allow(dead_code)]
    pub async fn cleanup_stale_clients(&self, max_age: std::time::Duration) {
        let mut clients = self.modal_clients.write().await;
        let now = std::time::Instant::now();
        clients.retain(|_, cached| now.duration_since(cached.last_used) < max_age);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_add_and_remove_session() {
        let state = AppState::new(false);

        // Initially no sessions
        assert_eq!(state.session_count("sb-123").await, 0);

        // Add a session
        state.add_session("sb-123").await;
        assert_eq!(state.session_count("sb-123").await, 1);

        // Add another session for same sandbox
        state.add_session("sb-123").await;
        assert_eq!(state.session_count("sb-123").await, 2);

        // Add session for different sandbox
        state.add_session("sb-456").await;
        assert_eq!(state.session_count("sb-456").await, 1);
        assert_eq!(state.session_count("sb-123").await, 2);

        // Remove a session
        state.remove_session("sb-123").await;
        assert_eq!(state.session_count("sb-123").await, 1);

        // Remove last session - should be cleaned up
        state.remove_session("sb-123").await;
        assert_eq!(state.session_count("sb-123").await, 0);

        // Removing non-existent session is safe
        state.remove_session("sb-999").await;
        assert_eq!(state.session_count("sb-999").await, 0);
    }

    #[tokio::test]
    async fn test_default_creates_empty_state() {
        let state = AppState::default();
        let sessions = state.active_sessions.read().await;
        assert!(sessions.is_empty());
    }
}
