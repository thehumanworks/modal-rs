//! Modal Proxy lookup APIs.

use crate::api::{Proxy as ProxyProto, ProxyGetRequest, ProxyGetResponse, ProxyListResponse};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// Lifecycle state for a proxy IP address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyIpStatus {
    Unspecified,
    Creating,
    Online,
    Terminated,
    Unhealthy,
    Unknown(i32),
}

/// A single IP address attached to a proxy.
#[derive(Debug, Clone, PartialEq)]
pub struct ProxyIpInfo {
    /// The public IP address.
    pub ip: String,
    /// Current attachment status.
    pub status: ProxyIpStatus,
    /// Creation time in Unix seconds, when known.
    pub created_at: Option<f64>,
    /// Environment that owns this IP, when reported.
    pub environment: Option<String>,
}

/// A Modal proxy resource.
#[derive(Debug, Clone, PartialEq)]
pub struct Proxy {
    id: String,
    name: String,
    environment: Option<String>,
    region: Option<String>,
    created_at: Option<f64>,
    ips: Vec<ProxyIpInfo>,
}

impl Proxy {
    /// The proxy ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The proxy name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The owning environment, when reported by the control plane.
    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    /// The configured region, when reported by the control plane.
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    /// The proxy creation time in Unix seconds, when known.
    pub fn created_at(&self) -> Option<f64> {
        self.created_at
    }

    /// The proxy IP addresses currently attached to the proxy.
    pub fn ips(&self) -> &[ProxyIpInfo] {
        &self.ips
    }
}

/// Namespaced proxy lookup operations for `ModalClient`.
pub struct ProxyService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> ProxyService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Look up a proxy by name and environment.
    pub async fn from_name(&mut self, name: &str, environment: &str) -> Result<Proxy> {
        let response = self
            .client
            .inner_mut()
            .proxy_get(ProxyGetRequest {
                name: name.to_string(),
                environment_name: environment.to_string(),
            })
            .await?
            .into_inner();

        proxy_from_get_response(name, &response)
    }

    /// List proxies visible in the current workspace.
    ///
    /// The control-plane RPC does not accept an environment filter, so callers can
    /// inspect `Proxy::environment()` on each returned item when they need to scope
    /// results client-side.
    pub async fn list(&mut self) -> Result<Vec<Proxy>> {
        let response = self.client.inner_mut().proxy_list(()).await?.into_inner();
        proxies_from_list_response(&response)
    }
}

fn proxy_from_get_response(name: &str, response: &ProxyGetResponse) -> Result<Proxy> {
    let proxy = response
        .proxy
        .as_ref()
        .ok_or_else(|| Error::Remote(format!("proxy lookup for '{name}' returned no proxy")))?;

    proxy_from_proto(proxy)
}

fn proxies_from_list_response(response: &ProxyListResponse) -> Result<Vec<Proxy>> {
    response.proxies.iter().map(proxy_from_proto).collect()
}

fn proxy_from_proto(proxy: &ProxyProto) -> Result<Proxy> {
    if proxy.proxy_id.is_empty() {
        return Err(Error::Remote("proxy response missing proxy_id".to_string()));
    }
    if proxy.name.is_empty() {
        return Err(Error::Remote("proxy response missing name".to_string()));
    }

    Ok(Proxy {
        id: proxy.proxy_id.clone(),
        name: proxy.name.clone(),
        environment: optional_string(&proxy.environment_name),
        region: optional_string(&proxy.region),
        created_at: if proxy.created_at > 0.0 {
            Some(proxy.created_at)
        } else {
            None
        },
        ips: proxy.proxy_ips.iter().map(proxy_ip_from_proto).collect(),
    })
}

fn proxy_ip_from_proto(proxy_ip: &crate::api::ProxyIp) -> ProxyIpInfo {
    ProxyIpInfo {
        ip: proxy_ip.proxy_ip.clone(),
        status: proxy_ip_status_from_proto(proxy_ip.status),
        created_at: if proxy_ip.created_at > 0.0 {
            Some(proxy_ip.created_at)
        } else {
            None
        },
        environment: optional_string(&proxy_ip.environment_name),
    }
}

fn proxy_ip_status_from_proto(value: i32) -> ProxyIpStatus {
    match value {
        0 => ProxyIpStatus::Unspecified,
        1 => ProxyIpStatus::Creating,
        2 => ProxyIpStatus::Online,
        3 => ProxyIpStatus::Terminated,
        4 => ProxyIpStatus::Unhealthy,
        other => ProxyIpStatus::Unknown(other),
    }
}

fn optional_string(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ProxyIpInfo, ProxyIpStatus, ProxyService, proxies_from_list_response,
        proxy_from_get_response,
    };
    use crate::api::{Proxy as ProxyProto, ProxyGetResponse, ProxyIp, ProxyListResponse};

    #[test]
    fn proxy_from_get_response_maps_fields() {
        let response = ProxyGetResponse {
            proxy: Some(ProxyProto {
                name: "egress".to_string(),
                created_at: 42.0,
                environment_name: "main".to_string(),
                proxy_ips: vec![ProxyIp {
                    proxy_ip: "203.0.113.10".to_string(),
                    status: 2,
                    created_at: 10.0,
                    environment_name: "main".to_string(),
                }],
                proxy_id: "pr-123".to_string(),
                region: "aws-us-east-1".to_string(),
            }),
        };

        let proxy = proxy_from_get_response("egress", &response).unwrap();
        assert_eq!(proxy.id(), "pr-123");
        assert_eq!(proxy.name(), "egress");
        assert_eq!(proxy.environment(), Some("main"));
        assert_eq!(proxy.region(), Some("aws-us-east-1"));
        assert_eq!(proxy.created_at(), Some(42.0));
        assert_eq!(
            proxy.ips(),
            &[ProxyIpInfo {
                ip: "203.0.113.10".to_string(),
                status: ProxyIpStatus::Online,
                created_at: Some(10.0),
                environment: Some("main".to_string()),
            }]
        );
    }

    #[test]
    fn proxy_list_response_maps_multiple_items() {
        let response = ProxyListResponse {
            proxies: vec![
                ProxyProto {
                    name: "egress-a".to_string(),
                    created_at: 1.0,
                    environment_name: "main".to_string(),
                    proxy_ips: vec![],
                    proxy_id: "pr-1".to_string(),
                    region: "".to_string(),
                },
                ProxyProto {
                    name: "egress-b".to_string(),
                    created_at: 2.0,
                    environment_name: "dev".to_string(),
                    proxy_ips: vec![],
                    proxy_id: "pr-2".to_string(),
                    region: "aws-us-west-2".to_string(),
                },
            ],
        };

        let proxies = proxies_from_list_response(&response).unwrap();
        assert_eq!(proxies.len(), 2);
        assert_eq!(proxies[0].name(), "egress-a");
        assert_eq!(proxies[0].environment(), Some("main"));
        assert_eq!(proxies[1].region(), Some("aws-us-west-2"));
    }

    #[test]
    fn proxy_from_get_response_requires_proxy_payload() {
        let err = proxy_from_get_response("egress", &ProxyGetResponse { proxy: None }).unwrap_err();
        assert!(err.to_string().contains("returned no proxy"));
    }

    #[test]
    fn proxy_ip_status_unknown_is_preserved() {
        let response = ProxyGetResponse {
            proxy: Some(ProxyProto {
                name: "egress".to_string(),
                created_at: 0.0,
                environment_name: "".to_string(),
                proxy_ips: vec![ProxyIp {
                    proxy_ip: "203.0.113.10".to_string(),
                    status: 99,
                    created_at: 0.0,
                    environment_name: "".to_string(),
                }],
                proxy_id: "pr-123".to_string(),
                region: "".to_string(),
            }),
        };

        let proxy = proxy_from_get_response("egress", &response).unwrap();
        assert_eq!(proxy.ips()[0].status, ProxyIpStatus::Unknown(99));
    }

    #[test]
    fn proxy_service_is_constructible_for_client_namespace() {
        let _ = std::mem::size_of::<ProxyService<'static>>();
    }
}
