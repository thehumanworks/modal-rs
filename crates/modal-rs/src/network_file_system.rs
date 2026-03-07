//! Modal `NetworkFileSystem` abstraction.
//!
//! The backend protobuf surface still uses the older `SharedVolume*` naming.

use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::{Mutex, watch};
use tokio::time::{Duration, MissedTickBehavior};

use crate::api::{
    ObjectCreationType, SharedVolumeDeleteRequest, SharedVolumeGetFileRequest,
    SharedVolumeGetOrCreateRequest, SharedVolumeListFilesRequest, SharedVolumeListRequest,
    SharedVolumePutFileRequest, SharedVolumeRemoveFileRequest,
};
use crate::blob_transfer::{
    LARGE_FILE_BLOB_THRESHOLD_BYTES, download_blob, sha256_hex, upload_blob,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};

const EPHEMERAL_NETWORK_FILE_SYSTEM_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
const EPHEMERAL_NETWORK_FILE_SYSTEM_HEARTBEAT_ERROR_BACKOFF: Duration = Duration::from_secs(5);
const NETWORK_FILE_SYSTEM_PUT_FILE_CLIENT_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug)]
pub struct EphemeralNetworkFileSystemState {
    stop_tx: watch::Sender<bool>,
    join_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
    closed: AtomicBool,
}

impl EphemeralNetworkFileSystemState {
    async fn stop(&self) {
        let _ = self.stop_tx.send(true);

        let mut handle = self.join_handle.lock().await;
        if let Some(join) = handle.take() {
            let _ = join.await;
        }
    }
}

async fn run_ephemeral_heartbeat_loop<F, Fut>(
    mut stop_rx: watch::Receiver<bool>,
    interval: Duration,
    mut heartbeat: F,
) where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = std::result::Result<(), tonic::Status>> + Send + 'static,
{
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    break;
                }
            }
            _ = ticker.tick() => {
                match heartbeat().await {
                    Ok(()) => {}
                    Err(status) => {
                        if status.code() == tonic::Code::NotFound {
                            break;
                        }

                        let backoff = tokio::time::sleep(EPHEMERAL_NETWORK_FILE_SYSTEM_HEARTBEAT_ERROR_BACKOFF);
                        tokio::pin!(backoff);
                        tokio::select! {
                            _ = &mut backoff => {}
                            _ = stop_rx.changed() => {
                                if *stop_rx.borrow() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A Modal network file system handle.
#[derive(Debug, Clone)]
pub struct NetworkFileSystem {
    id: String,
    name: Option<String>,
    environment: Option<String>,
    ephemeral: Option<Arc<EphemeralNetworkFileSystemState>>,
}

impl NetworkFileSystem {
    pub(crate) fn new(
        id: impl Into<String>,
        name: Option<String>,
        environment: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name,
            environment,
            ephemeral: None,
        }
    }

    pub(crate) fn with_ephemeral_state(
        mut self,
        state: Arc<EphemeralNetworkFileSystemState>,
    ) -> Self {
        self.ephemeral = Some(state);
        self
    }

    /// Get the network file system ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the network file system name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the environment name, if known.
    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    /// Stop the heartbeat for an ephemeral network file system and delete it server-side.
    pub async fn close_ephemeral(&self, client: &mut ModalClient) -> Result<()> {
        let state = self.ephemeral.as_ref().ok_or_else(|| {
            Error::Invalid(
                "close_ephemeral can only be called on ephemeral network file systems".to_string(),
            )
        })?;

        if state
            .closed
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(());
        }

        state.stop().await;

        let result = match client
            .inner_mut()
            .shared_volume_delete(SharedVolumeDeleteRequest {
                shared_volume_id: self.id.clone(),
            })
            .await
        {
            Ok(_) => Ok(()),
            Err(status) if status.code() == tonic::Code::NotFound => Ok(()),
            Err(status) => Err(Error::Status(status)),
        };

        if result.is_err() {
            state.closed.store(false, Ordering::SeqCst);
        }

        result
    }
}

/// File payload to write into a network file system.
#[derive(Debug, Clone)]
pub struct NetworkFileSystemUploadFile {
    pub path: String,
    pub data: Vec<u8>,
}

impl NetworkFileSystemUploadFile {
    /// Create a new file payload.
    pub fn new(path: impl Into<String>, data: Vec<u8>) -> Self {
        Self {
            path: path.into(),
            data,
        }
    }
}

/// Options for resolving a named network file system.
#[derive(Debug, Clone, Default)]
pub struct NetworkFileSystemFromNameOptions {
    /// If true, create the object when it does not already exist.
    pub create_if_missing: bool,
}

impl NetworkFileSystemFromNameOptions {
    /// Create options with `create_if_missing` enabled.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
        }
    }
}

/// Options for creating a named network file system.
#[derive(Debug, Clone, Default)]
pub struct NetworkFileSystemCreateOptions {
    /// If true, reuse an existing named network file system.
    pub allow_existing: bool,
}

impl NetworkFileSystemCreateOptions {
    /// Allow create to succeed if the named network file system already exists.
    pub fn allow_existing() -> Self {
        Self {
            allow_existing: true,
        }
    }
}

/// Options for removing a file from a network file system.
#[derive(Debug, Clone, Default)]
pub struct NetworkFileSystemRemoveOptions {
    pub recursive: bool,
}

impl NetworkFileSystemRemoveOptions {
    /// Enable recursive removal.
    pub fn recursive() -> Self {
        Self { recursive: true }
    }
}

/// Cloud provider metadata returned by `NetworkFileSystemService::list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkFileSystemCloudProvider {
    Unspecified,
    Aws,
    Gcp,
    Auto,
    Oci,
}

impl NetworkFileSystemCloudProvider {
    fn from_proto(value: i32) -> Self {
        match crate::api::CloudProvider::try_from(value)
            .unwrap_or(crate::api::CloudProvider::Unspecified)
        {
            crate::api::CloudProvider::Unspecified => Self::Unspecified,
            crate::api::CloudProvider::Aws => Self::Aws,
            crate::api::CloudProvider::Gcp => Self::Gcp,
            crate::api::CloudProvider::Auto => Self::Auto,
            crate::api::CloudProvider::Oci => Self::Oci,
        }
    }
}

/// Listed network file system metadata.
#[derive(Debug, Clone)]
pub struct NetworkFileSystemInfo {
    pub id: String,
    pub name: Option<String>,
    pub created_at: Option<f64>,
    pub cloud_provider: NetworkFileSystemCloudProvider,
}

impl NetworkFileSystemInfo {
    /// Convert the listed object back into a handle.
    pub fn network_file_system(&self, environment: &str) -> NetworkFileSystem {
        NetworkFileSystem::new(
            self.id.clone(),
            self.name.clone(),
            Some(environment.to_string()),
        )
    }
}

/// File type metadata returned by network file system listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkFileSystemFileType {
    Unspecified,
    File,
    Directory,
    Symlink,
    Fifo,
    Socket,
}

impl NetworkFileSystemFileType {
    /// Whether the entry is a directory.
    pub fn is_dir(&self) -> bool {
        matches!(self, NetworkFileSystemFileType::Directory)
    }
}

/// File entry metadata returned from `list_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkFileSystemFileEntry {
    pub path: String,
    pub file_type: NetworkFileSystemFileType,
    pub mtime: u64,
    pub size: u64,
}

impl NetworkFileSystemFileEntry {
    fn from_proto(entry: crate::api::FileEntry) -> Self {
        let file_type = crate::api::file_entry::FileType::try_from(entry.r#type)
            .unwrap_or(crate::api::file_entry::FileType::Unspecified);
        let file_type = match file_type {
            crate::api::file_entry::FileType::File => NetworkFileSystemFileType::File,
            crate::api::file_entry::FileType::Directory => NetworkFileSystemFileType::Directory,
            crate::api::file_entry::FileType::Symlink => NetworkFileSystemFileType::Symlink,
            crate::api::file_entry::FileType::Fifo => NetworkFileSystemFileType::Fifo,
            crate::api::file_entry::FileType::Socket => NetworkFileSystemFileType::Socket,
            crate::api::file_entry::FileType::Unspecified => NetworkFileSystemFileType::Unspecified,
        };

        Self {
            path: entry.path,
            file_type,
            mtime: entry.mtime,
            size: entry.size,
        }
    }
}

/// Namespaced network file system operations for `ModalClient`.
pub struct NetworkFileSystemService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> NetworkFileSystemService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a network file system by name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: NetworkFileSystemFromNameOptions,
    ) -> Result<NetworkFileSystem> {
        let request = shared_volume_request_for_name(
            name,
            environment,
            if options.create_if_missing {
                ObjectCreationType::CreateIfMissing
            } else {
                ObjectCreationType::Unspecified
            },
        )?;
        let response = self
            .client
            .inner_mut()
            .shared_volume_get_or_create(request)
            .await?
            .into_inner();

        Ok(NetworkFileSystem::new(
            response.shared_volume_id,
            Some(name.to_string()),
            Some(environment.to_string()),
        ))
    }

    /// Create a named network file system.
    pub async fn create(
        &mut self,
        name: &str,
        environment: &str,
        options: NetworkFileSystemCreateOptions,
    ) -> Result<NetworkFileSystem> {
        let request = shared_volume_request_for_name(
            name,
            environment,
            if options.allow_existing {
                ObjectCreationType::CreateIfMissing
            } else {
                ObjectCreationType::CreateFailIfExists
            },
        )?;
        let response = self
            .client
            .inner_mut()
            .shared_volume_get_or_create(request)
            .await?
            .into_inner();

        Ok(NetworkFileSystem::new(
            response.shared_volume_id,
            Some(name.to_string()),
            Some(environment.to_string()),
        ))
    }

    /// Create an ephemeral network file system.
    pub async fn ephemeral(&mut self, environment: &str) -> Result<NetworkFileSystem> {
        validate_non_empty("environment", environment)?;

        let response = self
            .client
            .inner_mut()
            .shared_volume_get_or_create(SharedVolumeGetOrCreateRequest {
                deployment_name: String::new(),
                environment_name: environment.to_string(),
                object_creation_type: ObjectCreationType::Ephemeral as i32,
                app_id: String::new(),
            })
            .await?
            .into_inner();

        let shared_volume_id = response.shared_volume_id.clone();
        let heartbeat_client = self.client.inner_mut().clone();
        let (stop_tx, stop_rx) = watch::channel(false);

        let join_handle = tokio::spawn(async move {
            run_ephemeral_heartbeat_loop(
                stop_rx,
                EPHEMERAL_NETWORK_FILE_SYSTEM_HEARTBEAT_INTERVAL,
                move || {
                    let shared_volume_id = shared_volume_id.clone();
                    let mut client = heartbeat_client.clone();
                    async move {
                        client
                            .shared_volume_heartbeat(crate::api::SharedVolumeHeartbeatRequest {
                                shared_volume_id,
                            })
                            .await
                            .map(|_| ())
                    }
                },
            )
            .await;
        });

        let state = Arc::new(EphemeralNetworkFileSystemState {
            stop_tx,
            join_handle: Mutex::new(Some(join_handle)),
            closed: AtomicBool::new(false),
        });

        Ok(NetworkFileSystem::new(
            response.shared_volume_id,
            None,
            Some(environment.to_string()),
        )
        .with_ephemeral_state(state))
    }

    /// Delete a named network file system.
    pub async fn delete(&mut self, name: &str, environment: &str) -> Result<()> {
        let nfs = self
            .from_name(
                name,
                environment,
                NetworkFileSystemFromNameOptions::default(),
            )
            .await?;

        self.client
            .inner_mut()
            .shared_volume_delete(SharedVolumeDeleteRequest {
                shared_volume_id: nfs.id().to_string(),
            })
            .await?;

        Ok(())
    }

    /// List network file systems in the given environment.
    pub async fn list(&mut self, environment: &str) -> Result<Vec<NetworkFileSystemInfo>> {
        validate_non_empty("environment", environment)?;

        let response = self
            .client
            .inner_mut()
            .shared_volume_list(SharedVolumeListRequest {
                environment_name: environment.to_string(),
            })
            .await?
            .into_inner();

        Ok(response
            .items
            .into_iter()
            .map(|item| NetworkFileSystemInfo {
                id: item.shared_volume_id,
                name: if item.label.is_empty() {
                    None
                } else {
                    Some(item.label)
                },
                created_at: if item.created_at == 0.0 {
                    None
                } else {
                    Some(item.created_at)
                },
                cloud_provider: NetworkFileSystemCloudProvider::from_proto(item.cloud_provider),
            })
            .collect())
    }

    /// List files beneath a path in the network file system.
    pub async fn list_files(
        &mut self,
        network_file_system: &NetworkFileSystem,
        path: &str,
    ) -> Result<Vec<NetworkFileSystemFileEntry>> {
        validate_non_empty("network file system id", network_file_system.id())?;
        validate_non_empty("path", path)?;

        let mut stream = self
            .client
            .inner_mut()
            .shared_volume_list_files_stream(SharedVolumeListFilesRequest {
                shared_volume_id: network_file_system.id().to_string(),
                path: path.to_string(),
            })
            .await?
            .into_inner();

        let mut entries = Vec::new();
        while let Some(message) = stream.message().await? {
            entries.extend(
                message
                    .entries
                    .into_iter()
                    .map(NetworkFileSystemFileEntry::from_proto),
            );
        }

        Ok(entries)
    }

    /// Write a file to the network file system.
    pub async fn write_file(
        &mut self,
        network_file_system: &NetworkFileSystem,
        file: NetworkFileSystemUploadFile,
    ) -> Result<u64> {
        validate_non_empty("network file system id", network_file_system.id())?;
        validate_non_empty("path", &file.path)?;

        let request = if file.data.len() >= LARGE_FILE_BLOB_THRESHOLD_BYTES {
            SharedVolumePutFileRequest {
                shared_volume_id: network_file_system.id().to_string(),
                path: file.path.clone(),
                sha256_hex: sha256_hex(&file.data),
                data_oneof: Some(
                    crate::api::shared_volume_put_file_request::DataOneof::DataBlobId(
                        upload_blob(self.client, &file.data).await?,
                    ),
                ),
                resumable: true,
            }
        } else {
            SharedVolumePutFileRequest {
                shared_volume_id: network_file_system.id().to_string(),
                path: file.path.clone(),
                sha256_hex: String::new(),
                data_oneof: Some(crate::api::shared_volume_put_file_request::DataOneof::Data(
                    file.data.clone(),
                )),
                resumable: true,
            }
        };

        let deadline = tokio::time::Instant::now() + NETWORK_FILE_SYSTEM_PUT_FILE_CLIENT_TIMEOUT;
        loop {
            let response = self
                .client
                .inner_mut()
                .shared_volume_put_file(request.clone())
                .await?
                .into_inner();
            if response.exists {
                return Ok(file.data.len() as u64);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(Error::Remote(format!(
                    "uploading '{}' to network file system {} timed out",
                    file.path,
                    network_file_system.id()
                )));
            }
        }
    }

    /// Read a file from the network file system.
    pub async fn read_file(
        &mut self,
        network_file_system: &NetworkFileSystem,
        path: &str,
    ) -> Result<Vec<u8>> {
        validate_non_empty("network file system id", network_file_system.id())?;
        validate_non_empty("path", path)?;

        let response = match self
            .client
            .inner_mut()
            .shared_volume_get_file(SharedVolumeGetFileRequest {
                shared_volume_id: network_file_system.id().to_string(),
                path: path.to_string(),
            })
            .await
        {
            Ok(response) => response.into_inner(),
            Err(status) if status.code() == tonic::Code::NotFound => {
                return Err(Error::Invalid(
                    "network file system file not found".to_string(),
                ));
            }
            Err(status) => return Err(status.into()),
        };

        match response.data_oneof {
            Some(crate::api::shared_volume_get_file_response::DataOneof::Data(data)) => Ok(data),
            Some(crate::api::shared_volume_get_file_response::DataOneof::DataBlobId(blob_id)) => {
                download_blob(self.client, &blob_id).await
            }
            None => Err(Error::Remote(
                "network file system file response missing data".to_string(),
            )),
        }
    }

    /// Remove a file or directory from the network file system.
    pub async fn remove_file(
        &mut self,
        network_file_system: &NetworkFileSystem,
        path: &str,
        options: NetworkFileSystemRemoveOptions,
    ) -> Result<()> {
        validate_non_empty("network file system id", network_file_system.id())?;
        validate_non_empty("path", path)?;

        self.client
            .inner_mut()
            .shared_volume_remove_file(SharedVolumeRemoveFileRequest {
                shared_volume_id: network_file_system.id().to_string(),
                path: path.to_string(),
                recursive: options.recursive,
            })
            .await
            .map_err(|status| {
                if status.code() == tonic::Code::NotFound {
                    Error::Invalid("network file system file not found".to_string())
                } else {
                    Error::Status(status)
                }
            })?;

        Ok(())
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::Invalid(format!("{label} cannot be empty")))
    } else {
        Ok(())
    }
}

fn shared_volume_request_for_name(
    name: &str,
    environment: &str,
    creation_type: ObjectCreationType,
) -> Result<SharedVolumeGetOrCreateRequest> {
    validate_non_empty("network file system name", name)?;
    validate_non_empty("environment", environment)?;

    Ok(SharedVolumeGetOrCreateRequest {
        deployment_name: name.to_string(),
        environment_name: environment.to_string(),
        object_creation_type: creation_type as i32,
        app_id: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{
        NetworkFileSystemCloudProvider, NetworkFileSystemFileEntry, NetworkFileSystemFileType,
        NetworkFileSystemFromNameOptions, NetworkFileSystemRemoveOptions,
        shared_volume_request_for_name,
    };
    use crate::api::{CloudProvider, FileEntry, ObjectCreationType};

    #[test]
    fn from_name_request_maps_create_if_missing() {
        let request = shared_volume_request_for_name(
            "shared-data",
            "main",
            if NetworkFileSystemFromNameOptions::create_if_missing().create_if_missing {
                ObjectCreationType::CreateIfMissing
            } else {
                ObjectCreationType::Unspecified
            },
        )
        .unwrap();
        assert_eq!(request.deployment_name, "shared-data");
        assert_eq!(request.environment_name, "main");
        assert_eq!(
            request.object_creation_type,
            ObjectCreationType::CreateIfMissing as i32
        );
    }

    #[test]
    fn remove_options_recursive_helper_sets_recursive() {
        assert!(NetworkFileSystemRemoveOptions::recursive().recursive);
    }

    #[test]
    fn file_entry_maps_proto_file_types() {
        let entry = NetworkFileSystemFileEntry::from_proto(FileEntry {
            path: "foo.txt".to_string(),
            r#type: crate::api::file_entry::FileType::File as i32,
            mtime: 42,
            size: 9,
        });
        assert_eq!(entry.path, "foo.txt");
        assert_eq!(entry.file_type, NetworkFileSystemFileType::File);
        assert_eq!(entry.mtime, 42);
        assert_eq!(entry.size, 9);
    }

    #[test]
    fn cloud_provider_maps_proto_values() {
        assert_eq!(
            NetworkFileSystemCloudProvider::from_proto(CloudProvider::Aws as i32),
            NetworkFileSystemCloudProvider::Aws
        );
        assert_eq!(
            NetworkFileSystemCloudProvider::from_proto(CloudProvider::Gcp as i32),
            NetworkFileSystemCloudProvider::Gcp
        );
    }
}
