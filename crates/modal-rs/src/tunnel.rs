//! Explicit tunnel start/stop APIs.

use crate::api::{TunnelStartRequest, TunnelStartResponse, TunnelStopRequest, TunnelType};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// High-level tunnel protocol choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelProtocol {
    /// Standard TCP tunnel behavior.
    Tcp,
    /// HTTP/2 tunnel behavior.
    H2,
}

/// Options for starting an explicit tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunnelStartOptions {
    /// Whether to prefer the unencrypted endpoint variant.
    pub unencrypted: bool,
    /// Tunnel protocol to request.
    pub protocol: TunnelProtocol,
}

impl Default for TunnelStartOptions {
    fn default() -> Self {
        Self {
            unencrypted: false,
            protocol: TunnelProtocol::Tcp,
        }
    }
}

impl TunnelStartOptions {
    /// Request an unencrypted endpoint when supported.
    pub fn with_unencrypted(mut self, unencrypted: bool) -> Self {
        self.unencrypted = unencrypted;
        self
    }

    /// Select the tunnel protocol.
    pub fn with_protocol(mut self, protocol: TunnelProtocol) -> Self {
        self.protocol = protocol;
        self
    }
}

/// Information about a started explicit tunnel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelEndpoint {
    /// Port on the remote target to expose.
    pub target_port: u32,
    /// Encrypted host endpoint.
    pub host: String,
    /// Encrypted host port.
    pub port: u32,
    /// Unencrypted host endpoint, when available.
    pub unencrypted_host: Option<String>,
    /// Unencrypted host port, when available.
    pub unencrypted_port: Option<u32>,
}

impl TunnelEndpoint {
    /// Return the best host/port pair for a TCP connection (prefers unencrypted).
    pub fn tcp_socket(&self) -> (String, u32) {
        match (&self.unencrypted_host, self.unencrypted_port) {
            (Some(host), Some(port)) => (host.clone(), port),
            _ => (self.host.clone(), self.port),
        }
    }
}

/// Namespaced tunnel operations for `ModalClient`.
pub struct TunnelService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> TunnelService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Start an explicit tunnel for the given target port.
    pub async fn start(
        &mut self,
        target_port: u32,
        options: TunnelStartOptions,
    ) -> Result<TunnelEndpoint> {
        let response = self
            .client
            .inner_mut()
            .tunnel_start(tunnel_start_request(target_port, options)?)
            .await?
            .into_inner();

        Ok(tunnel_endpoint_from_response(target_port, &response))
    }

    /// Stop the explicit tunnel for the given target port.
    pub async fn stop(&mut self, target_port: u32) -> Result<bool> {
        let response = self
            .client
            .inner_mut()
            .tunnel_stop(tunnel_stop_request(target_port)?)
            .await?
            .into_inner();

        Ok(response.exists)
    }
}

fn tunnel_start_request(
    target_port: u32,
    options: TunnelStartOptions,
) -> Result<TunnelStartRequest> {
    validate_port(target_port)?;

    let tunnel_type = match options.protocol {
        TunnelProtocol::Tcp if options.unencrypted => None,
        TunnelProtocol::Tcp => Some(TunnelType::Unspecified as i32),
        TunnelProtocol::H2 => Some(TunnelType::H2 as i32),
    };

    Ok(TunnelStartRequest {
        port: target_port,
        unencrypted: options.unencrypted,
        tunnel_type,
    })
}

fn tunnel_stop_request(target_port: u32) -> Result<TunnelStopRequest> {
    validate_port(target_port)?;
    Ok(TunnelStopRequest { port: target_port })
}

fn tunnel_endpoint_from_response(
    target_port: u32,
    response: &TunnelStartResponse,
) -> TunnelEndpoint {
    TunnelEndpoint {
        target_port,
        host: response.host.clone(),
        port: response.port,
        unencrypted_host: response
            .unencrypted_host
            .clone()
            .filter(|value| !value.is_empty()),
        unencrypted_port: response.unencrypted_port,
    }
}

fn validate_port(port: u32) -> Result<()> {
    if port == 0 || port > u16::MAX as u32 {
        Err(Error::Invalid(format!(
            "tunnel port must be between 1 and {}",
            u16::MAX
        )))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TunnelEndpoint, TunnelProtocol, TunnelStartOptions, tunnel_endpoint_from_response,
        tunnel_start_request, tunnel_stop_request,
    };
    use crate::api::{TunnelStartResponse, TunnelType};

    #[test]
    fn start_request_maps_default_tcp_tunnel() {
        let request = tunnel_start_request(8080, TunnelStartOptions::default()).unwrap();
        assert_eq!(request.port, 8080);
        assert!(!request.unencrypted);
        assert_eq!(request.tunnel_type, Some(TunnelType::Unspecified as i32));
    }

    #[test]
    fn start_request_omits_tunnel_type_for_unencrypted_tcp() {
        let request =
            tunnel_start_request(22, TunnelStartOptions::default().with_unencrypted(true)).unwrap();

        assert_eq!(request.port, 22);
        assert!(request.unencrypted);
        assert_eq!(request.tunnel_type, None);
    }

    #[test]
    fn start_request_maps_h2_tunnel() {
        let request = tunnel_start_request(
            8443,
            TunnelStartOptions::default().with_protocol(TunnelProtocol::H2),
        )
        .unwrap();

        assert_eq!(request.tunnel_type, Some(TunnelType::H2 as i32));
    }

    #[test]
    fn stop_request_validates_port_range() {
        assert!(tunnel_stop_request(0).is_err());
        assert!(tunnel_stop_request(65_536).is_err());
        assert_eq!(tunnel_stop_request(443).unwrap().port, 443);
    }

    #[test]
    fn tunnel_endpoint_prefers_unencrypted_socket() {
        let endpoint = tunnel_endpoint_from_response(
            22,
            &TunnelStartResponse {
                host: "tls.modal.test".to_string(),
                port: 443,
                unencrypted_host: Some("tcp.modal.test".to_string()),
                unencrypted_port: Some(22_222),
            },
        );

        assert_eq!(
            endpoint,
            TunnelEndpoint {
                target_port: 22,
                host: "tls.modal.test".to_string(),
                port: 443,
                unencrypted_host: Some("tcp.modal.test".to_string()),
                unencrypted_port: Some(22_222),
            }
        );
        assert_eq!(
            endpoint.tcp_socket(),
            ("tcp.modal.test".to_string(), 22_222)
        );
    }
}
