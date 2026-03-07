//! Modal custom-domain APIs.

use crate::api::{
    DnsRecord, Domain as DomainProto, DomainCertificateVerifyRequest,
    DomainCertificateVerifyResponse, DomainCreateRequest, DomainCreateResponse, DomainListRequest,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};

/// Certificate state for a custom domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainCertificateStatus {
    Pending,
    Issued,
    Failed,
    Revoked,
    Unknown(i32),
}

/// DNS record types returned for domain ownership/certificate setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainDnsRecordType {
    A,
    Txt,
    Cname,
    Unknown(i32),
}

/// A DNS record required by a Modal custom domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainDnsRecord {
    /// The DNS record type.
    pub record_type: DomainDnsRecordType,
    /// The DNS name to create.
    pub name: String,
    /// The DNS value to publish.
    pub value: String,
}

/// Summary information for a Modal custom domain.
#[derive(Debug, Clone, PartialEq)]
pub struct DomainInfo {
    /// Domain ID.
    pub id: String,
    /// Fully-qualified custom domain name.
    pub name: String,
    /// Creation time in Unix seconds, when known.
    pub created_at: Option<f64>,
    /// Current certificate status.
    pub certificate_status: DomainCertificateStatus,
    /// Required DNS records for the domain.
    pub dns_records: Vec<DomainDnsRecord>,
}

/// Response payload returned when creating a custom domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainCreateResult {
    /// Domain ID.
    pub id: String,
    /// Required DNS records for validation.
    pub dns_records: Vec<DomainDnsRecord>,
}

/// Namespaced domain operations for `ModalClient`.
pub struct DomainService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> DomainService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Create a new custom domain.
    pub async fn create(&mut self, domain_name: &str) -> Result<DomainCreateResult> {
        let response = self
            .client
            .inner_mut()
            .domain_create(domain_create_request(domain_name)?)
            .await?
            .into_inner();

        Ok(domain_create_result_from_response(&response))
    }

    /// List custom domains in the current workspace.
    pub async fn list(&mut self) -> Result<Vec<DomainInfo>> {
        let response = self
            .client
            .inner_mut()
            .domain_list(DomainListRequest {})
            .await?
            .into_inner();

        Ok(response
            .domains
            .iter()
            .map(domain_info_from_proto)
            .collect())
    }

    /// Ask the server to refresh certificate status for a domain.
    pub async fn verify_certificate(&mut self, domain_id: &str) -> Result<DomainInfo> {
        let response = self
            .client
            .inner_mut()
            .domain_certificate_verify(domain_certificate_verify_request(domain_id)?)
            .await?
            .into_inner();

        domain_info_from_verify_response(&response)
    }
}

fn domain_create_request(domain_name: &str) -> Result<DomainCreateRequest> {
    Ok(DomainCreateRequest {
        domain_name: required_name("domain name", domain_name)?,
    })
}

fn domain_certificate_verify_request(domain_id: &str) -> Result<DomainCertificateVerifyRequest> {
    Ok(DomainCertificateVerifyRequest {
        domain_id: required_name("domain id", domain_id)?,
    })
}

fn domain_create_result_from_response(response: &DomainCreateResponse) -> DomainCreateResult {
    DomainCreateResult {
        id: response.domain_id.clone(),
        dns_records: response
            .dns_records
            .iter()
            .map(domain_dns_record_from_proto)
            .collect(),
    }
}

fn domain_info_from_verify_response(
    response: &DomainCertificateVerifyResponse,
) -> Result<DomainInfo> {
    let domain = response.domain.as_ref().ok_or_else(|| {
        Error::Remote("domain certificate verification response missing domain".to_string())
    })?;
    Ok(domain_info_from_proto(domain))
}

fn domain_info_from_proto(domain: &DomainProto) -> DomainInfo {
    DomainInfo {
        id: domain.domain_id.clone(),
        name: domain.domain_name.clone(),
        created_at: if domain.created_at > 0.0 {
            Some(domain.created_at)
        } else {
            None
        },
        certificate_status: domain_certificate_status_from_proto(domain.certificate_status),
        dns_records: domain
            .dns_records
            .iter()
            .map(domain_dns_record_from_proto)
            .collect(),
    }
}

fn domain_dns_record_from_proto(record: &DnsRecord) -> DomainDnsRecord {
    DomainDnsRecord {
        record_type: domain_dns_record_type_from_proto(record.r#type),
        name: record.name.clone(),
        value: record.value.clone(),
    }
}

fn domain_certificate_status_from_proto(value: i32) -> DomainCertificateStatus {
    match value {
        0 => DomainCertificateStatus::Pending,
        1 => DomainCertificateStatus::Issued,
        2 => DomainCertificateStatus::Failed,
        3 => DomainCertificateStatus::Revoked,
        _ => DomainCertificateStatus::Unknown(value),
    }
}

fn domain_dns_record_type_from_proto(value: i32) -> DomainDnsRecordType {
    match value {
        0 => DomainDnsRecordType::A,
        1 => DomainDnsRecordType::Txt,
        2 => DomainDnsRecordType::Cname,
        _ => DomainDnsRecordType::Unknown(value),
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

#[cfg(test)]
mod tests {
    use super::{
        DomainCertificateStatus, DomainCreateResult, DomainDnsRecord, DomainDnsRecordType,
        DomainInfo, domain_certificate_verify_request, domain_create_request,
        domain_create_result_from_response, domain_info_from_proto,
    };
    use crate::api::{DnsRecord, Domain as DomainProto, DomainCreateResponse};

    #[test]
    fn domain_create_request_trims_name() {
        let request = domain_create_request(" app.example.com ").unwrap();
        assert_eq!(request.domain_name, "app.example.com");
    }

    #[test]
    fn domain_verify_request_trims_id() {
        let request = domain_certificate_verify_request(" dm-123 ").unwrap();
        assert_eq!(request.domain_id, "dm-123");
    }

    #[test]
    fn domain_create_result_maps_dns_records() {
        let result = domain_create_result_from_response(&DomainCreateResponse {
            domain_id: "dm-123".to_string(),
            dns_records: vec![DnsRecord {
                r#type: 1,
                name: "_acme-challenge".to_string(),
                value: "token".to_string(),
            }],
        });

        assert_eq!(
            result,
            DomainCreateResult {
                id: "dm-123".to_string(),
                dns_records: vec![DomainDnsRecord {
                    record_type: DomainDnsRecordType::Txt,
                    name: "_acme-challenge".to_string(),
                    value: "token".to_string(),
                }],
            }
        );
    }

    #[test]
    fn domain_info_maps_status_and_timestamps() {
        let info = domain_info_from_proto(&DomainProto {
            domain_id: "dm-123".to_string(),
            domain_name: "app.example.com".to_string(),
            created_at: 42.0,
            certificate_status: 1,
            dns_records: vec![DnsRecord {
                r#type: 2,
                name: "app".to_string(),
                value: "modal.example.net".to_string(),
            }],
        });

        assert_eq!(
            info,
            DomainInfo {
                id: "dm-123".to_string(),
                name: "app.example.com".to_string(),
                created_at: Some(42.0),
                certificate_status: DomainCertificateStatus::Issued,
                dns_records: vec![DomainDnsRecord {
                    record_type: DomainDnsRecordType::Cname,
                    name: "app".to_string(),
                    value: "modal.example.net".to_string(),
                }],
            }
        );
    }
}
