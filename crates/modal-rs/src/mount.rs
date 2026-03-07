//! Explicit Modal mount objects.
//!
//! Mounts are immutable file packages that can be attached to workloads.

use std::collections::BTreeSet;

use tokio::time::{Duration, Instant};

use crate::api::{
    DeploymentNamespace, MountGetOrCreateRequest, MountPutFileRequest, ObjectCreationType,
};
use crate::blob_transfer::{LARGE_FILE_BLOB_THRESHOLD_BYTES, sha256_hex, upload_blob};
use crate::client::ModalClient;
use crate::error::{Error, Result};

const MOUNT_PUT_FILE_CLIENT_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// A Modal mount handle.
#[derive(Debug, Clone)]
pub struct Mount {
    id: String,
    name: Option<String>,
    environment: Option<String>,
    content_checksum_sha256_hex: Option<String>,
}

impl Mount {
    pub(crate) fn new(
        id: impl Into<String>,
        name: Option<String>,
        environment: Option<String>,
        content_checksum_sha256_hex: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name,
            environment,
            content_checksum_sha256_hex,
        }
    }

    /// Get the mount ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the mount name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the environment name, if known.
    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    /// Get the content checksum, if the server provided it.
    pub fn content_checksum_sha256_hex(&self) -> Option<&str> {
        self.content_checksum_sha256_hex.as_deref()
    }
}

/// File payload to upload into a mount object.
#[derive(Debug, Clone)]
pub struct MountUploadFile {
    pub path: String,
    pub data: Vec<u8>,
    pub mode: Option<u32>,
}

impl MountUploadFile {
    /// Create a new mount file payload.
    pub fn new(path: impl Into<String>, data: Vec<u8>) -> Self {
        Self {
            path: path.into(),
            data,
            mode: None,
        }
    }

    /// Set the file mode (Unix permission bits).
    pub fn with_mode(mut self, mode: u32) -> Self {
        self.mode = Some(mode);
        self
    }
}

/// Options for resolving a named mount.
#[derive(Debug, Clone, Default)]
pub struct MountFromNameOptions {
    /// If true, create an empty named mount when missing.
    pub create_if_missing: bool,
}

impl MountFromNameOptions {
    /// Create options with `create_if_missing` enabled.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
        }
    }
}

/// Options for creating a named mount.
#[derive(Debug, Clone, Default)]
pub struct MountCreateOptions {
    /// If true, reuse an existing mount with the same name instead of failing.
    pub allow_existing: bool,
}

impl MountCreateOptions {
    /// Allow create to succeed if the named mount already exists.
    pub fn allow_existing() -> Self {
        Self {
            allow_existing: true,
        }
    }
}

/// Namespaced mount operations for `ModalClient`.
pub struct MountService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> MountService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a mount by its name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: MountFromNameOptions,
    ) -> Result<Mount> {
        let request = mount_lookup_request(name, environment, options)?;
        let response = self
            .client
            .inner_mut()
            .mount_get_or_create(request)
            .await?
            .into_inner();

        Ok(Mount::new(
            response.mount_id,
            Some(name.to_string()),
            Some(environment.to_string()),
            mount_checksum_from_metadata(response.handle_metadata.as_ref()),
        ))
    }

    /// Create a named mount from uploaded files.
    pub async fn create(
        &mut self,
        name: &str,
        environment: &str,
        files: Vec<MountUploadFile>,
        options: MountCreateOptions,
    ) -> Result<Mount> {
        let mount_files = upload_mount_files(self.client, files).await?;
        let request = named_mount_create_request(name, environment, mount_files, options)?;
        let response = self
            .client
            .inner_mut()
            .mount_get_or_create(request)
            .await?
            .into_inner();

        Ok(Mount::new(
            response.mount_id,
            Some(name.to_string()),
            Some(environment.to_string()),
            mount_checksum_from_metadata(response.handle_metadata.as_ref()),
        ))
    }

    /// Build an anonymous mount from uploaded files.
    pub async fn build(&mut self, environment: &str, files: Vec<MountUploadFile>) -> Result<Mount> {
        let mount_files = upload_mount_files(self.client, files).await?;
        let request = anonymous_mount_build_request(environment, mount_files)?;
        let response = self
            .client
            .inner_mut()
            .mount_get_or_create(request)
            .await?
            .into_inner();

        Ok(Mount::new(
            response.mount_id,
            None,
            Some(environment.to_string()),
            mount_checksum_from_metadata(response.handle_metadata.as_ref()),
        ))
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

fn mount_lookup_request(
    name: &str,
    environment: &str,
    options: MountFromNameOptions,
) -> Result<MountGetOrCreateRequest> {
    validate_non_empty("mount name", name)?;
    validate_non_empty("environment", environment)?;

    Ok(MountGetOrCreateRequest {
        deployment_name: name.to_string(),
        namespace: DeploymentNamespace::Workspace as i32,
        environment_name: environment.to_string(),
        object_creation_type: if options.create_if_missing {
            ObjectCreationType::CreateIfMissing as i32
        } else {
            ObjectCreationType::Unspecified as i32
        },
        files: Vec::new(),
        app_id: String::new(),
    })
}

fn named_mount_create_request(
    name: &str,
    environment: &str,
    files: Vec<crate::api::MountFile>,
    options: MountCreateOptions,
) -> Result<MountGetOrCreateRequest> {
    validate_non_empty("mount name", name)?;
    validate_non_empty("environment", environment)?;

    Ok(MountGetOrCreateRequest {
        deployment_name: name.to_string(),
        namespace: DeploymentNamespace::Workspace as i32,
        environment_name: environment.to_string(),
        object_creation_type: if options.allow_existing {
            ObjectCreationType::CreateIfMissing as i32
        } else {
            ObjectCreationType::CreateFailIfExists as i32
        },
        files,
        app_id: String::new(),
    })
}

fn anonymous_mount_build_request(
    environment: &str,
    files: Vec<crate::api::MountFile>,
) -> Result<MountGetOrCreateRequest> {
    validate_non_empty("environment", environment)?;

    Ok(MountGetOrCreateRequest {
        deployment_name: String::new(),
        namespace: DeploymentNamespace::Workspace as i32,
        environment_name: environment.to_string(),
        object_creation_type: ObjectCreationType::Ephemeral as i32,
        files,
        app_id: String::new(),
    })
}

fn mount_checksum_from_metadata(
    metadata: Option<&crate::api::MountHandleMetadata>,
) -> Option<String> {
    metadata.and_then(|metadata| {
        if metadata.content_checksum_sha256_hex.is_empty() {
            None
        } else {
            Some(metadata.content_checksum_sha256_hex.clone())
        }
    })
}

async fn upload_mount_files(
    client: &mut ModalClient,
    files: Vec<MountUploadFile>,
) -> Result<Vec<crate::api::MountFile>> {
    let mut seen_paths = BTreeSet::new();
    let mut mount_files = Vec::with_capacity(files.len());

    for file in files {
        let (sha256, mount_file) = mount_file_descriptor(&file)?;
        if !seen_paths.insert(mount_file.filename.clone()) {
            return Err(Error::Invalid(format!(
                "duplicate mount path '{}'",
                mount_file.filename
            )));
        }

        ensure_mount_file_uploaded(client, &sha256, &file.data).await?;
        mount_files.push(mount_file);
    }

    mount_files.sort_by(|left, right| left.filename.cmp(&right.filename));
    Ok(mount_files)
}

fn mount_file_descriptor(file: &MountUploadFile) -> Result<(String, crate::api::MountFile)> {
    validate_non_empty("mount file path", &file.path)?;

    let sha256 = sha256_hex(&file.data);
    let mount_file = crate::api::MountFile {
        filename: file.path.clone(),
        sha256_hex: sha256.clone(),
        size: Some(file.data.len() as u64),
        mode: file.mode,
    };

    Ok((sha256, mount_file))
}

async fn ensure_mount_file_uploaded(
    client: &mut ModalClient,
    sha256: &str,
    data: &[u8],
) -> Result<()> {
    let exists = client
        .inner_mut()
        .mount_put_file(MountPutFileRequest {
            sha256_hex: sha256.to_string(),
            data_oneof: None,
        })
        .await?
        .into_inner()
        .exists;
    if exists {
        return Ok(());
    }

    let data_oneof = if data.len() >= LARGE_FILE_BLOB_THRESHOLD_BYTES {
        Some(crate::api::mount_put_file_request::DataOneof::DataBlobId(
            upload_blob(client, data).await?,
        ))
    } else {
        Some(crate::api::mount_put_file_request::DataOneof::Data(
            data.to_vec(),
        ))
    };

    let request = MountPutFileRequest {
        sha256_hex: sha256.to_string(),
        data_oneof,
    };

    let deadline = Instant::now() + MOUNT_PUT_FILE_CLIENT_TIMEOUT;
    loop {
        let response = client
            .inner_mut()
            .mount_put_file(request.clone())
            .await?
            .into_inner();
        if response.exists {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Remote(format!(
                "uploading mount file with sha256 {} timed out",
                sha256
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MountCreateOptions, MountFromNameOptions, MountUploadFile, anonymous_mount_build_request,
        mount_file_descriptor, mount_lookup_request, named_mount_create_request,
    };
    use crate::api::{DeploymentNamespace, ObjectCreationType};
    use crate::error::Error;

    #[test]
    fn lookup_request_uses_workspace_namespace() {
        let request =
            mount_lookup_request("assets", "main", MountFromNameOptions::create_if_missing())
                .unwrap();
        assert_eq!(request.deployment_name, "assets");
        assert_eq!(request.environment_name, "main");
        assert_eq!(request.namespace, DeploymentNamespace::Workspace as i32);
        assert_eq!(
            request.object_creation_type,
            ObjectCreationType::CreateIfMissing as i32
        );
    }

    #[test]
    fn named_create_request_uses_fail_if_exists_by_default() {
        let request =
            named_mount_create_request("assets", "main", Vec::new(), MountCreateOptions::default())
                .unwrap();
        assert_eq!(
            request.object_creation_type,
            ObjectCreationType::CreateFailIfExists as i32
        );
    }

    #[test]
    fn anonymous_build_request_uses_ephemeral_creation_type() {
        let request = anonymous_mount_build_request("main", Vec::new()).unwrap();
        assert_eq!(request.environment_name, "main");
        assert_eq!(request.deployment_name, "");
        assert_eq!(
            request.object_creation_type,
            ObjectCreationType::Ephemeral as i32
        );
    }

    #[test]
    fn mount_file_descriptor_hashes_and_carries_mode() {
        let (sha256, mount_file) = mount_file_descriptor(
            &MountUploadFile::new("config.json", b"{}".to_vec()).with_mode(0o644),
        )
        .unwrap();
        assert_eq!(
            sha256,
            "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
        assert_eq!(mount_file.filename, "config.json");
        assert_eq!(mount_file.mode, Some(0o644));
        assert_eq!(mount_file.size, Some(2));
    }

    #[test]
    fn mount_file_descriptor_rejects_empty_path() {
        let err = mount_file_descriptor(&MountUploadFile::new("", b"hello".to_vec())).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)));
    }
}
