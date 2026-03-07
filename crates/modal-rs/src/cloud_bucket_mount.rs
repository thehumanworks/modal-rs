//! Typed cloud bucket mount configuration.
//!
//! This is a product-facing wrapper over the protobuf `CloudBucketMount` message.

use reqwest::Url;

use crate::error::{Error, Result};
use crate::secret::Secret;

/// Metadata-cache behavior for a cloud bucket mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudBucketMountMetadataTtl {
    Minimal,
    Indefinite,
    Seconds(u64),
}

/// Typed configuration for attaching a cloud storage bucket to a workload.
///
/// The mount path is supplied later by the workload API that consumes the mount.
#[derive(Debug, Clone)]
pub struct CloudBucketMount {
    bucket_name: String,
    bucket_endpoint_url: Option<String>,
    key_prefix: Option<String>,
    secret: Option<Secret>,
    oidc_auth_role_arn: Option<String>,
    read_only: bool,
    requester_pays: bool,
    force_path_style: bool,
    metadata_ttl: Option<CloudBucketMountMetadataTtl>,
}

impl CloudBucketMount {
    /// Create a cloud bucket mount configuration for the given bucket.
    pub fn new(bucket_name: impl Into<String>) -> Self {
        Self {
            bucket_name: bucket_name.into(),
            bucket_endpoint_url: None,
            key_prefix: None,
            secret: None,
            oidc_auth_role_arn: None,
            read_only: false,
            requester_pays: false,
            force_path_style: false,
            metadata_ttl: None,
        }
    }

    /// Attach static credentials to the mount.
    pub fn with_secret(mut self, secret: Secret) -> Self {
        self.secret = Some(secret);
        self
    }

    /// Set the bucket endpoint URL.
    pub fn with_bucket_endpoint_url(mut self, bucket_endpoint_url: impl Into<String>) -> Self {
        self.bucket_endpoint_url = Some(bucket_endpoint_url.into());
        self
    }

    /// Limit the mounted view to a bucket prefix.
    pub fn with_key_prefix(mut self, key_prefix: impl Into<String>) -> Self {
        self.key_prefix = Some(key_prefix.into());
        self
    }

    /// Use OIDC to authenticate against the bucket provider.
    pub fn with_oidc_auth_role_arn(mut self, oidc_auth_role_arn: impl Into<String>) -> Self {
        self.oidc_auth_role_arn = Some(oidc_auth_role_arn.into());
        self
    }

    /// Mount the bucket read-only.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Set read-only behavior explicitly.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Enable requester-pays access.
    pub fn requester_pays(mut self) -> Self {
        self.requester_pays = true;
        self
    }

    /// Set requester-pays behavior explicitly.
    pub fn with_requester_pays(mut self, requester_pays: bool) -> Self {
        self.requester_pays = requester_pays;
        self
    }

    /// Enable force-path-style access.
    pub fn force_path_style(mut self) -> Self {
        self.force_path_style = true;
        self
    }

    /// Set force-path-style behavior explicitly.
    pub fn with_force_path_style(mut self, force_path_style: bool) -> Self {
        self.force_path_style = force_path_style;
        self
    }

    /// Set metadata TTL behavior.
    pub fn with_metadata_ttl(mut self, metadata_ttl: CloudBucketMountMetadataTtl) -> Self {
        self.metadata_ttl = Some(metadata_ttl);
        self
    }

    /// Get the bucket name.
    pub fn bucket_name(&self) -> &str {
        &self.bucket_name
    }

    /// Get the endpoint URL, if set.
    pub fn bucket_endpoint_url(&self) -> Option<&str> {
        self.bucket_endpoint_url.as_deref()
    }

    /// Get the key prefix, if set.
    pub fn key_prefix(&self) -> Option<&str> {
        self.key_prefix.as_deref()
    }

    /// Get the attached secret, if set.
    pub fn secret(&self) -> Option<&Secret> {
        self.secret.as_ref()
    }

    /// Whether the mount is read-only.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Whether requester-pays is enabled.
    pub fn is_requester_pays(&self) -> bool {
        self.requester_pays
    }

    /// Whether force-path-style access is enabled.
    pub fn force_path_style_enabled(&self) -> bool {
        self.force_path_style
    }

    /// Validate that this mount configuration can be converted into the Modal proto payload.
    ///
    /// The `mount_path` is supplied by the workload API that consumes this config.
    pub fn validate(&self, mount_path: &str) -> Result<()> {
        self.to_proto(mount_path).map(|_| ())
    }

    pub(crate) fn to_proto(&self, mount_path: &str) -> Result<crate::api::CloudBucketMount> {
        validate_non_empty("bucket name", &self.bucket_name)?;
        validate_non_empty("mount path", mount_path)?;

        if self.requester_pays && self.secret.is_none() {
            return Err(Error::Invalid(
                "credentials required in order to use requester pays".to_string(),
            ));
        }

        if let Some(key_prefix) = self.key_prefix.as_deref()
            && !key_prefix.ends_with('/')
        {
            return Err(Error::Invalid(
                "key_prefix will be prefixed to all object paths, so it must end in '/'"
                    .to_string(),
            ));
        }

        let bucket_type = infer_bucket_type(self.bucket_endpoint_url.as_deref())?;
        let metadata_ttl_oneof = self.metadata_ttl.map(|metadata_ttl| match metadata_ttl {
            CloudBucketMountMetadataTtl::Minimal => {
                crate::api::cloud_bucket_mount::MetadataTtlOneof::MetadataTtlType(
                    crate::api::cloud_bucket_mount::MetadataTtlType::Minimal as i32,
                )
            }
            CloudBucketMountMetadataTtl::Indefinite => {
                crate::api::cloud_bucket_mount::MetadataTtlOneof::MetadataTtlType(
                    crate::api::cloud_bucket_mount::MetadataTtlType::Indefinite as i32,
                )
            }
            CloudBucketMountMetadataTtl::Seconds(seconds) => {
                crate::api::cloud_bucket_mount::MetadataTtlOneof::MetadataTtlSeconds(seconds)
            }
        });

        Ok(crate::api::CloudBucketMount {
            bucket_name: self.bucket_name.clone(),
            mount_path: mount_path.to_string(),
            credentials_secret_id: self
                .secret
                .as_ref()
                .map(|secret| secret.id().to_string())
                .unwrap_or_default(),
            read_only: self.read_only,
            bucket_type: bucket_type as i32,
            requester_pays: self.requester_pays,
            bucket_endpoint_url: self.bucket_endpoint_url.clone(),
            key_prefix: self.key_prefix.clone(),
            oidc_auth_role_arn: self.oidc_auth_role_arn.clone(),
            force_path_style: self.force_path_style,
            metadata_ttl_oneof,
        })
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

fn infer_bucket_type(
    bucket_endpoint_url: Option<&str>,
) -> Result<crate::api::cloud_bucket_mount::BucketType> {
    let Some(bucket_endpoint_url) = bucket_endpoint_url else {
        return Ok(crate::api::cloud_bucket_mount::BucketType::S3);
    };

    let parsed = Url::parse(bucket_endpoint_url)
        .map_err(|err| Error::Invalid(format!("invalid bucket endpoint URL: {}", err)))?;
    let hostname = parsed
        .host_str()
        .ok_or_else(|| Error::Invalid("bucket endpoint URL must include a hostname".to_string()))?;

    if hostname.ends_with("r2.cloudflarestorage.com") {
        Ok(crate::api::cloud_bucket_mount::BucketType::R2)
    } else if hostname.ends_with("storage.googleapis.com") {
        Ok(crate::api::cloud_bucket_mount::BucketType::Gcp)
    } else {
        Ok(crate::api::cloud_bucket_mount::BucketType::S3)
    }
}

#[cfg(test)]
mod tests {
    use super::{CloudBucketMount, CloudBucketMountMetadataTtl, infer_bucket_type};
    use crate::api::cloud_bucket_mount::{BucketType, MetadataTtlOneof, MetadataTtlType};
    use crate::error::Error;

    #[test]
    fn infers_bucket_types_from_endpoint_url() {
        assert_eq!(infer_bucket_type(None).unwrap(), BucketType::S3);
        assert_eq!(
            infer_bucket_type(Some("https://abc.r2.cloudflarestorage.com")).unwrap(),
            BucketType::R2
        );
        assert_eq!(
            infer_bucket_type(Some("https://storage.googleapis.com")).unwrap(),
            BucketType::Gcp
        );
    }

    #[test]
    fn rejects_invalid_bucket_endpoint_url() {
        let err = infer_bucket_type(Some("not a url")).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn requester_pays_requires_secret() {
        let err = CloudBucketMount::new("bucket")
            .requester_pays()
            .to_proto("/data")
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn key_prefix_must_end_with_trailing_slash() {
        let err = CloudBucketMount::new("bucket")
            .with_key_prefix("prefix")
            .to_proto("/data")
            .unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }

    #[test]
    fn metadata_ttl_maps_to_proto_oneof() {
        let proto = CloudBucketMount::new("bucket")
            .with_metadata_ttl(CloudBucketMountMetadataTtl::Minimal)
            .to_proto("/data")
            .unwrap();
        assert_eq!(
            proto.metadata_ttl_oneof,
            Some(MetadataTtlOneof::MetadataTtlType(
                MetadataTtlType::Minimal as i32
            ))
        );

        let proto = CloudBucketMount::new("bucket")
            .with_metadata_ttl(CloudBucketMountMetadataTtl::Seconds(30))
            .to_proto("/data")
            .unwrap();
        assert_eq!(
            proto.metadata_ttl_oneof,
            Some(MetadataTtlOneof::MetadataTtlSeconds(30))
        );
    }
}
