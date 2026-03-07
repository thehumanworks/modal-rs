//! Modal auth and token-flow APIs.

use prost_types::Timestamp;

use crate::api::{
    AuthTokenGetRequest, ServiceUserIdentity, TokenFlowCreateRequest, TokenFlowCreateResponse,
    TokenFlowWaitRequest, TokenFlowWaitResponse, TokenInfoGetRequest, TokenInfoGetResponse,
    UserIdentity, token_info_get_response,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// Credentials that can be used with [`ModalClient::connect_with_credentials`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModalCredentials {
    /// Modal token ID.
    pub token_id: String,
    /// Modal token secret.
    pub token_secret: String,
}

/// Options for creating a server-driven token flow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenFlowCreateOptions {
    /// Optional analytics source for the auth flow.
    pub utm_source: Option<String>,
    /// Optional localhost callback port to advertise to the server.
    pub localhost_port: Option<u16>,
    /// Optional post-auth redirect URL.
    pub next_url: Option<String>,
}

impl TokenFlowCreateOptions {
    /// Set the UTM source value.
    pub fn with_utm_source(mut self, utm_source: impl Into<String>) -> Self {
        self.utm_source = Some(utm_source.into());
        self
    }

    /// Set the localhost callback port.
    pub fn with_localhost_port(mut self, localhost_port: u16) -> Self {
        self.localhost_port = Some(localhost_port);
        self
    }

    /// Set the post-auth redirect URL.
    pub fn with_next_url(mut self, next_url: impl Into<String>) -> Self {
        self.next_url = Some(next_url.into());
        self
    }
}

/// Token-flow state returned by `TokenFlowCreate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenFlow {
    /// Server-issued token flow ID.
    pub id: String,
    /// Browser URL for completing the flow.
    pub web_url: String,
    /// Short user-facing code, when provided.
    pub code: String,
    /// Secret required to wait on the flow.
    pub wait_secret: String,
}

/// Outcome of waiting for a token flow to complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenFlowWaitResult {
    /// Credentials returned by the flow when it completed successfully.
    pub credentials: Option<ModalCredentials>,
    /// Whether the wait request timed out without receiving credentials.
    pub timed_out: bool,
    /// Workspace username attached to the completed flow, when present.
    pub workspace_username: Option<String>,
}

/// User identity attached to a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserIdentityInfo {
    /// Modal user ID.
    pub user_id: String,
    /// Modal username.
    pub username: String,
}

/// Service-user identity attached to a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceUserIdentityInfo {
    /// Modal service-user ID.
    pub service_user_id: String,
    /// Modal service-user name.
    pub service_user_name: String,
    /// The user who created the service user, when present.
    pub created_by: Option<UserIdentityInfo>,
}

/// Identity variants returned by token introspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenInfoIdentity {
    /// Human user credentials.
    User(UserIdentityInfo),
    /// Service-user credentials.
    ServiceUser(ServiceUserIdentityInfo),
}

/// Token metadata returned by `TokenInfoGet`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    /// Token ID associated with the current credentials.
    pub token_id: String,
    /// Workspace ID tied to the token.
    pub workspace_id: String,
    /// Workspace name tied to the token, when present.
    pub workspace_name: Option<String>,
    /// Identity bound to the token.
    pub identity: Option<TokenInfoIdentity>,
    /// Creation timestamp, when present.
    pub created_at: Option<Timestamp>,
    /// Expiration timestamp, when present.
    pub expires_at: Option<Timestamp>,
}

/// Namespaced auth operations for `ModalClient`.
pub struct AuthService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> AuthService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Fetch the current short-lived auth token for web/session flows.
    pub async fn auth_token(&mut self) -> Result<String> {
        let response = self
            .client
            .inner_mut()
            .auth_token_get(AuthTokenGetRequest {})
            .await?
            .into_inner();

        Ok(response.token)
    }

    /// Start a browser/device-style token flow.
    pub async fn create_token_flow(
        &mut self,
        options: TokenFlowCreateOptions,
    ) -> Result<TokenFlow> {
        let response = self
            .client
            .inner_mut()
            .token_flow_create(token_flow_create_request(options))
            .await?
            .into_inner();

        Ok(token_flow_from_response(&response))
    }

    /// Wait for a token flow to complete.
    pub async fn wait_token_flow(
        &mut self,
        token_flow: &TokenFlow,
        timeout_secs: f32,
    ) -> Result<TokenFlowWaitResult> {
        let response = self
            .client
            .inner_mut()
            .token_flow_wait(token_flow_wait_request(token_flow, timeout_secs)?)
            .await?
            .into_inner();

        Ok(token_flow_wait_result_from_response(&response))
    }

    /// Inspect metadata about the current credentials.
    pub async fn token_info(&mut self) -> Result<TokenInfo> {
        let response = self
            .client
            .inner_mut()
            .token_info_get(TokenInfoGetRequest {})
            .await?
            .into_inner();

        Ok(token_info_from_response(&response))
    }
}

fn token_flow_create_request(options: TokenFlowCreateOptions) -> TokenFlowCreateRequest {
    TokenFlowCreateRequest {
        utm_source: optional_trimmed(options.utm_source).unwrap_or_default(),
        localhost_port: options.localhost_port.map(i32::from).unwrap_or_default(),
        next_url: optional_trimmed(options.next_url).unwrap_or_default(),
    }
}

fn token_flow_wait_request(
    token_flow: &TokenFlow,
    timeout_secs: f32,
) -> Result<TokenFlowWaitRequest> {
    if !timeout_secs.is_finite() || timeout_secs.is_sign_negative() {
        return Err(Error::Invalid(
            "token flow timeout must be a finite non-negative number".to_string(),
        ));
    }

    Ok(TokenFlowWaitRequest {
        timeout: timeout_secs,
        token_flow_id: required_name("token flow id", &token_flow.id)?,
        wait_secret: required_name("token flow wait secret", &token_flow.wait_secret)?,
    })
}

fn token_flow_from_response(response: &TokenFlowCreateResponse) -> TokenFlow {
    TokenFlow {
        id: response.token_flow_id.clone(),
        web_url: response.web_url.clone(),
        code: response.code.clone(),
        wait_secret: response.wait_secret.clone(),
    }
}

fn token_flow_wait_result_from_response(response: &TokenFlowWaitResponse) -> TokenFlowWaitResult {
    let token_id = optional_trimmed(Some(response.token_id.clone()));
    let token_secret = optional_trimmed(Some(response.token_secret.clone()));
    let credentials = match (token_id, token_secret) {
        (Some(token_id), Some(token_secret)) => Some(ModalCredentials {
            token_id,
            token_secret,
        }),
        _ => None,
    };

    TokenFlowWaitResult {
        credentials,
        timed_out: response.timeout,
        workspace_username: optional_trimmed(Some(response.workspace_username.clone())),
    }
}

fn token_info_from_response(response: &TokenInfoGetResponse) -> TokenInfo {
    TokenInfo {
        token_id: response.token_id.clone(),
        workspace_id: response.workspace_id.clone(),
        workspace_name: optional_trimmed(Some(response.workspace_name.clone())),
        identity: response
            .identity
            .as_ref()
            .map(token_info_identity_from_proto),
        created_at: response.created_at,
        expires_at: response.expires_at,
    }
}

fn token_info_identity_from_proto(
    identity: &token_info_get_response::Identity,
) -> TokenInfoIdentity {
    match identity {
        token_info_get_response::Identity::UserIdentity(identity) => {
            TokenInfoIdentity::User(user_identity_from_proto(identity))
        }
        token_info_get_response::Identity::ServiceUserIdentity(identity) => {
            TokenInfoIdentity::ServiceUser(service_user_identity_from_proto(identity))
        }
    }
}

fn user_identity_from_proto(identity: &UserIdentity) -> UserIdentityInfo {
    UserIdentityInfo {
        user_id: identity.user_id.clone(),
        username: identity.username.clone(),
    }
}

fn service_user_identity_from_proto(identity: &ServiceUserIdentity) -> ServiceUserIdentityInfo {
    ServiceUserIdentityInfo {
        service_user_id: identity.service_user_id.clone(),
        service_user_name: identity.service_user_name.clone(),
        created_by: identity.created_by.as_ref().map(user_identity_from_proto),
    }
}

fn required_name(label: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(trimmed.to_string())
    }
}

fn optional_trimmed(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ModalCredentials, ServiceUserIdentityInfo, TokenFlow, TokenFlowCreateOptions,
        TokenFlowWaitResult, TokenInfo, TokenInfoIdentity, UserIdentityInfo,
        token_flow_create_request, token_flow_wait_request, token_flow_wait_result_from_response,
        token_info_from_response,
    };
    use crate::api::{
        ServiceUserIdentity, TokenFlowWaitResponse, TokenInfoGetResponse, UserIdentity,
        token_info_get_response,
    };
    use prost_types::Timestamp;

    #[test]
    fn token_flow_create_request_trims_optional_fields() {
        let request = token_flow_create_request(
            TokenFlowCreateOptions::default()
                .with_utm_source(" modal-docs ")
                .with_localhost_port(3000)
                .with_next_url(" https://example.test/callback "),
        );

        assert_eq!(request.utm_source, "modal-docs");
        assert_eq!(request.localhost_port, 3000);
        assert_eq!(request.next_url, "https://example.test/callback");
    }

    #[test]
    fn token_flow_wait_request_validates_timeout_and_fields() {
        let flow = TokenFlow {
            id: "flow-123".to_string(),
            web_url: "https://modal.test".to_string(),
            code: "abcd".to_string(),
            wait_secret: "secret".to_string(),
        };

        let request = token_flow_wait_request(&flow, 15.0).unwrap();
        assert_eq!(request.timeout, 15.0);
        assert_eq!(request.token_flow_id, "flow-123");
        assert_eq!(request.wait_secret, "secret");
        assert!(token_flow_wait_request(&flow, -1.0).is_err());
    }

    #[test]
    fn wait_result_maps_timeout_without_credentials() {
        let result = token_flow_wait_result_from_response(&TokenFlowWaitResponse {
            token_id: String::new(),
            token_secret: String::new(),
            timeout: true,
            workspace_username: " workspace ".to_string(),
        });

        assert_eq!(
            result,
            TokenFlowWaitResult {
                credentials: None,
                timed_out: true,
                workspace_username: Some("workspace".to_string()),
            }
        );
    }

    #[test]
    fn wait_result_maps_credentials() {
        let result = token_flow_wait_result_from_response(&TokenFlowWaitResponse {
            token_id: "tk-123".to_string(),
            token_secret: "secret".to_string(),
            timeout: false,
            workspace_username: String::new(),
        });

        assert_eq!(
            result.credentials,
            Some(ModalCredentials {
                token_id: "tk-123".to_string(),
                token_secret: "secret".to_string(),
            })
        );
        assert!(!result.timed_out);
        assert_eq!(result.workspace_username, None);
    }

    #[test]
    fn token_info_maps_service_user_identity() {
        let info = token_info_from_response(&TokenInfoGetResponse {
            token_id: "tk-123".to_string(),
            workspace_id: "ws-123".to_string(),
            workspace_name: " modal-team ".to_string(),
            identity: Some(token_info_get_response::Identity::ServiceUserIdentity(
                ServiceUserIdentity {
                    service_user_id: "su-1".to_string(),
                    service_user_name: "builder".to_string(),
                    created_by: Some(UserIdentity {
                        user_id: "us-1".to_string(),
                        username: "alice".to_string(),
                    }),
                },
            )),
            created_at: Some(Timestamp {
                seconds: 10,
                nanos: 0,
            }),
            expires_at: Some(Timestamp {
                seconds: 20,
                nanos: 0,
            }),
        });

        assert_eq!(
            info,
            TokenInfo {
                token_id: "tk-123".to_string(),
                workspace_id: "ws-123".to_string(),
                workspace_name: Some("modal-team".to_string()),
                identity: Some(TokenInfoIdentity::ServiceUser(ServiceUserIdentityInfo {
                    service_user_id: "su-1".to_string(),
                    service_user_name: "builder".to_string(),
                    created_by: Some(UserIdentityInfo {
                        user_id: "us-1".to_string(),
                        username: "alice".to_string(),
                    }),
                })),
                created_at: Some(Timestamp {
                    seconds: 10,
                    nanos: 0,
                }),
                expires_at: Some(Timestamp {
                    seconds: 20,
                    nanos: 0,
                }),
            }
        );
    }
}
