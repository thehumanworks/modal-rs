//! Modal Volume abstraction.
//!
//! Volumes provide persistent storage that can be mounted into sandboxes.

use crate::api::{
    ListPagination, ObjectCreationType, VolumeCommitRequest, VolumeCopyFiles2Request,
    VolumeDeleteRequest, VolumeFsVersion, VolumeGetOrCreateRequest, VolumeListFiles2Request,
    VolumeListRequest, VolumePutFiles2Request, VolumeReloadRequest, VolumeRemoveFile2Request,
    VolumeRemoveFileRequest, VolumeRenameRequest,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio::sync::{Mutex, watch};
use tokio::time::{Duration, MissedTickBehavior};
use tokio_stream::wrappers::ReceiverStream;

const VOLUME_BLOCK_SIZE: usize = 8 * 1024 * 1024;
const EPHEMERAL_VOLUME_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
const EPHEMERAL_VOLUME_HEARTBEAT_ERROR_BACKOFF: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct EphemeralVolumeState {
    stop_tx: watch::Sender<bool>,
    join_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
    closed: AtomicBool,
}

impl EphemeralVolumeState {
    async fn stop(&self) {
        // Best-effort: signal the heartbeat loop to stop.
        let _ = self.stop_tx.send(true);

        // Ensure we only await the join handle once.
        let mut handle = self.join_handle.lock().await;
        if let Some(join) = handle.take() {
            // Join errors indicate the task panicked or was cancelled; both are fine here.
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
    // `interval.tick()` fires immediately on first poll, which is desired for heartbeats.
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
                        // If the server no longer knows this ephemeral volume, stop.
                        if status.code() == tonic::Code::NotFound {
                            break;
                        }

                        // Backoff on transient errors to avoid tight-looping.
                        let backoff = tokio::time::sleep(EPHEMERAL_VOLUME_HEARTBEAT_ERROR_BACKOFF);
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

/// Represents a Modal Volume.
#[derive(Debug, Clone)]
pub struct Volume {
    id: String,
    name: Option<String>,
    environment: Option<String>,
    version: Option<VolumeFsVersion>,
    read_only: bool,
    ephemeral: Option<Arc<EphemeralVolumeState>>,
}

impl Volume {
    /// Create a Volume reference from an ID.
    pub(crate) fn new(
        id: impl Into<String>,
        name: Option<String>,
        environment: Option<String>,
        version: Option<VolumeFsVersion>,
        read_only: bool,
    ) -> Self {
        Self {
            id: id.into(),
            name,
            environment,
            version,
            read_only,
            ephemeral: None,
        }
    }

    pub(crate) fn with_ephemeral_state(mut self, state: Arc<EphemeralVolumeState>) -> Self {
        self.ephemeral = Some(state);
        self
    }

    /// Get the volume ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the volume name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the environment name, if known.
    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    /// Get the volume filesystem version, if known.
    pub fn version(&self) -> Option<VolumeFsVersion> {
        self.version
    }

    /// Return a read-only clone of this volume.
    ///
    /// Go/JS expose `volume.readOnly()` which returns a new volume handle
    /// that will mount read-only when attached to a sandbox.
    pub fn read_only(&self) -> Self {
        let mut cloned = self.clone();
        cloned.read_only = true;
        cloned
    }

    /// Whether this volume handle is read-only.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Stop the heartbeat for an ephemeral volume and delete it server-side.
    ///
    /// This mirrors Go/JS `volume.closeEphemeral()`.
    pub async fn close_ephemeral(&self, client: &mut ModalClient) -> Result<()> {
        let state = self.ephemeral.as_ref().ok_or_else(|| {
            Error::Invalid("close_ephemeral can only be called on ephemeral volumes".to_string())
        })?;

        // Ensure only one caller performs the shutdown sequence.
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
            .volume_delete(VolumeDeleteRequest {
                volume_id: self.id.clone(),
                ..Default::default()
            })
            .await
        {
            Ok(_) => Ok(()),
            Err(status) if status.code() == tonic::Code::NotFound => Ok(()),
            Err(status) => Err(Error::Status(status)),
        };

        if result.is_err() {
            // Allow retrying close if deletion failed, even though the heartbeat is already stopped.
            state.closed.store(false, Ordering::SeqCst);
        }

        result
    }
}

/// File payload to upload to a Volume.
#[derive(Debug, Clone)]
pub struct VolumeUploadFile {
    pub path: String,
    pub data: Vec<u8>,
    pub mode: Option<u32>,
}

impl VolumeUploadFile {
    /// Create a new file upload payload.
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

/// Options for uploading to a Volume.
#[derive(Debug, Clone)]
pub struct VolumeUploadOptions {
    /// If true, allow overwriting existing files.
    pub overwrite: bool,
    /// Maximum number of concurrent HTTP PUTs for missing blocks.
    pub put_concurrency: usize,
}

impl Default for VolumeUploadOptions {
    fn default() -> Self {
        Self {
            overwrite: false,
            put_concurrency: 4,
        }
    }
}

impl VolumeUploadOptions {
    /// Enable overwriting existing files.
    pub fn overwrite() -> Self {
        Self {
            overwrite: true,
            put_concurrency: 4,
        }
    }

    /// Set whether to overwrite existing files.
    pub fn with_overwrite(mut self, overwrite: bool) -> Self {
        self.overwrite = overwrite;
        self
    }

    /// Set concurrent PUT limit.
    pub fn with_put_concurrency(mut self, concurrency: usize) -> Self {
        self.put_concurrency = concurrency;
        self
    }
}

/// Options for downloading from a Volume.
#[derive(Debug, Clone)]
pub struct VolumeDownloadOptions {
    /// Maximum number of concurrent HTTP GETs for download blocks.
    pub concurrency: usize,
}

impl Default for VolumeDownloadOptions {
    fn default() -> Self {
        Self {
            concurrency: default_download_concurrency(),
        }
    }
}

impl VolumeDownloadOptions {
    /// Set concurrent download limit.
    pub fn with_concurrency(mut self, concurrency: usize) -> Self {
        self.concurrency = concurrency;
        self
    }
}

/// Options for copying files within a Volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeCopyOptions {
    /// If true, copy directories recursively.
    pub recursive: bool,
}

/// Options for removing files from a volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeRemoveOptions {
    pub recursive: bool,
}

impl VolumeRemoveOptions {
    /// Enable recursive deletion.
    pub fn recursive() -> Self {
        Self { recursive: true }
    }
}

impl VolumeCopyOptions {
    /// Enable recursive copy.
    pub fn recursive() -> Self {
        Self { recursive: true }
    }

    /// Set recursive copy behavior.
    pub fn with_recursive(mut self, recursive: bool) -> Self {
        self.recursive = recursive;
        self
    }
}

/// Streaming download result for volume file contents.
pub type VolumeDownloadStream = ReceiverStream<Result<Vec<u8>>>;

#[derive(Debug, Clone)]
struct UploadBlock {
    start: usize,
    end: usize,
    digest: [u8; 32],
}

#[derive(Debug, Clone)]
struct UploadFilePlan {
    path: String,
    size: u64,
    mode: Option<u32>,
    blocks: Vec<UploadBlock>,
    data: Vec<u8>,
}

/// Options for looking up a named volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeFromNameOptions {
    /// If true, create the volume if it doesn't exist.
    pub create_if_missing: bool,
    /// Optional filesystem version for creation.
    pub version: Option<VolumeFsVersion>,
}

impl VolumeFromNameOptions {
    /// Create options with `create_if_missing` set to true.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
            version: None,
        }
    }

    /// Set the volume filesystem version.
    pub fn with_version(mut self, version: VolumeFsVersion) -> Self {
        self.version = Some(version);
        self
    }
}

/// Options for creating a volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeCreateOptions {
    /// If true, allow the volume to already exist.
    pub allow_existing: bool,
    /// Optional filesystem version for creation.
    pub version: Option<VolumeFsVersion>,
}

impl VolumeCreateOptions {
    /// Allow create to succeed if the volume already exists.
    pub fn allow_existing() -> Self {
        Self {
            allow_existing: true,
            version: None,
        }
    }

    /// Set the volume filesystem version.
    pub fn with_version(mut self, version: VolumeFsVersion) -> Self {
        self.version = Some(version);
        self
    }
}

/// Options for deleting a volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeDeleteOptions {
    /// If true, ignore missing volumes.
    pub allow_missing: bool,
}

impl VolumeDeleteOptions {
    /// Allow delete to succeed if the volume is missing.
    pub fn allow_missing() -> Self {
        Self {
            allow_missing: true,
        }
    }
}

/// Options for listing volumes.
#[derive(Debug, Clone, Default)]
pub struct VolumeListOptions {
    /// Optional maximum number of volumes to return.
    pub max_objects: Option<i32>,
    /// Optional filter for creation time (Unix timestamp).
    pub created_before: Option<f64>,
}

impl VolumeListOptions {
    /// Limit the number of volumes returned.
    pub fn with_max_objects(mut self, max_objects: i32) -> Self {
        self.max_objects = Some(max_objects);
        self
    }

    /// Filter volumes created before the given Unix timestamp.
    pub fn with_created_before(mut self, created_before: f64) -> Self {
        self.created_before = Some(created_before);
        self
    }
}

/// Options for listing files in a volume.
#[derive(Debug, Clone, Default)]
pub struct VolumeListFilesOptions {
    pub recursive: bool,
    pub max_entries: Option<u32>,
}

impl VolumeListFilesOptions {
    /// Enable recursive listing.
    pub fn recursive() -> Self {
        Self {
            recursive: true,
            max_entries: None,
        }
    }

    /// Set recursive listing behavior.
    pub fn with_recursive(mut self, recursive: bool) -> Self {
        self.recursive = recursive;
        self
    }

    /// Limit the number of file entries returned.
    pub fn with_max_entries(mut self, max_entries: u32) -> Self {
        self.max_entries = Some(max_entries);
        self
    }
}

/// File type metadata for volume listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeFileType {
    Unspecified,
    File,
    Directory,
    Symlink,
    Fifo,
    Socket,
}

impl VolumeFileType {
    /// Whether this entry represents a directory.
    pub fn is_dir(&self) -> bool {
        matches!(self, VolumeFileType::Directory)
    }
}

/// File entry metadata returned when listing a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeFileEntry {
    pub path: String,
    pub file_type: VolumeFileType,
    pub mtime: u64,
    pub size: u64,
}

impl VolumeFileEntry {
    fn from_proto(entry: crate::api::FileEntry) -> Self {
        let file_type = crate::api::file_entry::FileType::try_from(entry.r#type)
            .unwrap_or(crate::api::file_entry::FileType::Unspecified);
        let file_type = match file_type {
            crate::api::file_entry::FileType::File => VolumeFileType::File,
            crate::api::file_entry::FileType::Directory => VolumeFileType::Directory,
            crate::api::file_entry::FileType::Symlink => VolumeFileType::Symlink,
            crate::api::file_entry::FileType::Fifo => VolumeFileType::Fifo,
            crate::api::file_entry::FileType::Socket => VolumeFileType::Socket,
            crate::api::file_entry::FileType::Unspecified => VolumeFileType::Unspecified,
        };

        Self {
            path: entry.path,
            file_type,
            mtime: entry.mtime,
            size: entry.size,
        }
    }
}

/// Result metadata returned by a volume commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeCommitResult {
    /// Whether callers can skip an explicit reload after the commit.
    pub skip_reload: bool,
}

impl VolumeCommitResult {
    fn from_proto(response: crate::api::VolumeCommitResponse) -> Self {
        Self {
            skip_reload: response.skip_reload,
        }
    }
}

/// Namespaced volume operations for ModalClient.
pub struct VolumeService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> VolumeService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a Volume by its name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: VolumeFromNameOptions,
    ) -> Result<Volume> {
        let creation_type = if options.create_if_missing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::Unspecified
        };

        let response = self
            .client
            .inner_mut()
            .volume_get_or_create(VolumeGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
                version: options.version.unwrap_or(VolumeFsVersion::Unspecified) as i32,
                ..Default::default()
            })
            .await?
            .into_inner();

        Ok(Volume::new(
            response.volume_id,
            Some(name.to_string()),
            Some(environment.to_string()),
            volume_version_from_metadata(response.metadata.as_ref()),
            false,
        ))
    }

    /// Create a new ephemeral Volume.
    ///
    /// Ephemeral volumes are nameless and kept alive by a background heartbeat task.
    /// Call `Volume::close_ephemeral()` to stop the heartbeat and delete the volume.
    pub async fn ephemeral(&mut self, environment: &str) -> Result<Volume> {
        let response = self
            .client
            .inner_mut()
            .volume_get_or_create(VolumeGetOrCreateRequest {
                deployment_name: "".to_string(),
                environment_name: environment.to_string(),
                object_creation_type: ObjectCreationType::Ephemeral as i32,
                version: VolumeFsVersion::Unspecified as i32,
                ..Default::default()
            })
            .await?
            .into_inner();

        let volume_id = response.volume_id.clone();
        let heartbeat_client = self.client.inner_mut().clone();
        let (stop_tx, stop_rx) = watch::channel(false);

        let join_handle = tokio::spawn(async move {
            run_ephemeral_heartbeat_loop(stop_rx, EPHEMERAL_VOLUME_HEARTBEAT_INTERVAL, move || {
                let volume_id = volume_id.clone();
                let mut client = heartbeat_client.clone();
                async move {
                    client
                        .volume_heartbeat(crate::api::VolumeHeartbeatRequest { volume_id })
                        .await
                        .map(|_| ())
                }
            })
            .await;
        });

        let state = Arc::new(EphemeralVolumeState {
            stop_tx,
            join_handle: Mutex::new(Some(join_handle)),
            closed: AtomicBool::new(false),
        });

        Ok(Volume::new(
            response.volume_id,
            None,
            Some(environment.to_string()),
            volume_version_from_metadata(response.metadata.as_ref()),
            false,
        )
        .with_ephemeral_state(state))
    }

    /// Create a new Volume with the given name.
    pub async fn create(
        &mut self,
        name: &str,
        environment: &str,
        options: VolumeCreateOptions,
    ) -> Result<Volume> {
        let creation_type = if options.allow_existing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::CreateFailIfExists
        };

        let response = self
            .client
            .inner_mut()
            .volume_get_or_create(VolumeGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
                version: options.version.unwrap_or(VolumeFsVersion::Unspecified) as i32,
                ..Default::default()
            })
            .await?
            .into_inner();

        Ok(Volume::new(
            response.volume_id,
            Some(name.to_string()),
            Some(environment.to_string()),
            volume_version_from_metadata(response.metadata.as_ref()),
            false,
        ))
    }

    /// Delete a named Volume.
    pub async fn delete(
        &mut self,
        name: &str,
        environment: &str,
        options: VolumeDeleteOptions,
    ) -> Result<()> {
        let volume = match self
            .from_name(name, environment, VolumeFromNameOptions::default())
            .await
        {
            Ok(volume) => volume,
            Err(err) => {
                if options.allow_missing
                    && let Error::Status(status) = &err
                    && status.code() == tonic::Code::NotFound
                {
                    return Ok(());
                }
                return Err(err);
            }
        };

        self.client
            .inner_mut()
            .volume_delete(VolumeDeleteRequest {
                volume_id: volume.id().to_string(),
                ..Default::default()
            })
            .await?;

        Ok(())
    }

    /// List volumes in the given environment.
    pub async fn list(
        &mut self,
        environment: &str,
        options: VolumeListOptions,
    ) -> Result<Vec<Volume>> {
        if let Some(max_objects) = options.max_objects
            && max_objects < 0
        {
            return Err(Error::Invalid("max_objects cannot be negative".to_string()));
        }

        let mut volumes = Vec::new();
        let mut created_before = options
            .created_before
            .unwrap_or_else(current_timestamp_secs);

        loop {
            let remaining = options
                .max_objects
                .map(|max| max.saturating_sub(volumes.len() as i32));
            let max_page_size = match remaining {
                Some(0) => break,
                Some(remaining) => remaining.clamp(1, 100),
                None => 100,
            };

            let response = self
                .client
                .inner_mut()
                .volume_list(VolumeListRequest {
                    environment_name: environment.to_string(),
                    pagination: Some(ListPagination {
                        max_objects: max_page_size,
                        created_before,
                    }),
                })
                .await?
                .into_inner();

            if response.items.is_empty() {
                break;
            }

            for item in response.items.iter() {
                let name = item
                    .metadata
                    .as_ref()
                    .and_then(|meta| {
                        if meta.name.is_empty() {
                            None
                        } else {
                            Some(meta.name.clone())
                        }
                    })
                    .or_else(|| {
                        if item.label.is_empty() {
                            None
                        } else {
                            Some(item.label.clone())
                        }
                    });

                volumes.push(Volume::new(
                    item.volume_id.clone(),
                    name,
                    Some(environment.to_string()),
                    volume_version_from_metadata(item.metadata.as_ref()),
                    false,
                ));
            }

            let last_created_at = response
                .items
                .last()
                .and_then(|item| item.metadata.as_ref())
                .and_then(|meta| meta.creation_info.as_ref())
                .map(|info| info.created_at);

            if response.items.len() < max_page_size as usize {
                break;
            }

            match last_created_at {
                Some(timestamp) => created_before = timestamp,
                None => break,
            }
        }

        if let Some(max_objects) = options.max_objects {
            volumes.truncate(max_objects as usize);
        }

        Ok(volumes)
    }

    /// List files in a volume.
    pub async fn list_files(
        &mut self,
        volume_id: &str,
        path: &str,
        options: VolumeListFilesOptions,
    ) -> Result<Vec<VolumeFileEntry>> {
        if volume_id.is_empty() {
            return Err(Error::Invalid("volume id cannot be empty".to_string()));
        }
        if path.is_empty() {
            return Err(Error::Invalid(
                "volume list files path cannot be empty".to_string(),
            ));
        }

        let request = VolumeListFiles2Request {
            volume_id: volume_id.to_string(),
            path: path.to_string(),
            recursive: options.recursive,
            max_entries: options.max_entries,
        };

        let mut stream = match self.client.inner_mut().volume_list_files2(request).await {
            Ok(response) => response.into_inner(),
            Err(status) => {
                if let Some(error) = map_v2_required_error(&status) {
                    return Err(error);
                }
                return Err(status.into());
            }
        };

        let mut entries = Vec::new();
        while let Some(message) = stream.message().await? {
            entries.extend(message.entries.into_iter().map(VolumeFileEntry::from_proto));
            if let Some(max_entries) = options.max_entries
                && entries.len() >= max_entries as usize
            {
                entries.truncate(max_entries as usize);
                break;
            }
        }

        Ok(entries)
    }

    /// Upload files into a volume.
    pub async fn upload(
        &mut self,
        volume: &Volume,
        files: Vec<VolumeUploadFile>,
        options: VolumeUploadOptions,
    ) -> Result<()> {
        ensure_volume_v2(volume)?;
        if files.is_empty() {
            return Err(Error::Invalid(
                "volume upload files cannot be empty".to_string(),
            ));
        }

        let mut plans = Vec::with_capacity(files.len());
        for file in files {
            plans.push(split_into_blocks(file)?);
        }

        let mut put_responses: HashMap<[u8; 32], Vec<u8>> = HashMap::new();
        let put_concurrency = options.put_concurrency.max(1);
        let http_client = reqwest::Client::new();

        for _ in 0..2 {
            let request = VolumePutFiles2Request {
                volume_id: volume.id().to_string(),
                files: build_put_files2_request_files(&plans, &put_responses),
                disallow_overwrite_existing_files: !options.overwrite,
            };

            let response = match self.client.inner_mut().volume_put_files2(request).await {
                Ok(response) => response.into_inner(),
                Err(status) => {
                    if let Some(error) = map_v2_required_error(&status) {
                        return Err(error);
                    }
                    if !options.overwrite && status.code() == tonic::Code::AlreadyExists {
                        return Err(Error::Invalid("file already exists".to_string()));
                    }
                    return Err(status.into());
                }
            };

            if response.missing_blocks.is_empty() {
                return Ok(());
            }

            let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(put_concurrency));
            let mut tasks = Vec::with_capacity(response.missing_blocks.len());

            for missing_block in response.missing_blocks {
                let permit = semaphore.clone().acquire_owned().await.map_err(|err| {
                    Error::Remote(format!("upload semaphore closed unexpectedly: {}", err))
                })?;
                let (digest, payload) = resolve_missing_block_data(&plans, &missing_block)?;
                let http_client = http_client.clone();
                let put_url = missing_block.put_url.clone();

                tasks.push(tokio::spawn(async move {
                    let _permit = permit;
                    let response = http_client
                        .put(put_url)
                        .body(payload)
                        .send()
                        .await
                        .map_err(|err| {
                            Error::Remote(format!("upload failed sending block: {}", err))
                        })?;

                    let status = response.status();
                    if !status.is_success() {
                        return Err(Error::Remote(format!(
                            "upload failed with status {}",
                            status
                        )));
                    }

                    let body = response.bytes().await.map_err(|err| {
                        Error::Remote(format!("upload failed reading response: {}", err))
                    })?;
                    Ok::<([u8; 32], Vec<u8>), Error>((digest, body.to_vec()))
                }));
            }

            for task in tasks {
                let (digest, response_bytes) = task
                    .await
                    .map_err(|err| Error::Remote(format!("upload task failed: {}", err)))??;
                put_responses.insert(digest, response_bytes);
            }
        }

        Err(Error::Remote(
            "did not succeed at uploading all blocks".to_string(),
        ))
    }

    /// Download a file from a volume.
    pub async fn get_file_by_id(
        &mut self,
        volume_id: &str,
        path: &str,
        options: VolumeDownloadOptions,
    ) -> Result<Vec<u8>> {
        if volume_id.is_empty() {
            return Err(Error::Invalid("volume id cannot be empty".to_string()));
        }
        let urls = self.get_file_urls_by_id(volume_id, path).await?;
        let chunks = download_urls_concurrent(urls, options.concurrency).await?;
        concatenate_chunks(chunks)
    }

    /// Download a file from a volume.
    pub async fn get_file(
        &mut self,
        volume: &Volume,
        path: &str,
        options: VolumeDownloadOptions,
    ) -> Result<Vec<u8>> {
        ensure_volume_v2(volume)?;
        let urls = self.get_file_urls_by_id(volume.id(), path).await?;
        let chunks = download_urls_concurrent(urls, options.concurrency).await?;
        concatenate_chunks(chunks)
    }

    /// Stream file contents from a volume.
    pub async fn get_file_stream(
        &mut self,
        volume: &Volume,
        path: &str,
        options: VolumeDownloadOptions,
    ) -> Result<VolumeDownloadStream> {
        ensure_volume_v2(volume)?;
        let urls = self.get_file_urls_by_id(volume.id(), path).await?;
        let concurrency = options.concurrency.max(1);
        let (sender, receiver) = mpsc::channel(concurrency);
        let http_client = reqwest::Client::new();

        tokio::spawn(async move {
            let (result_tx, mut result_rx) = mpsc::channel(concurrency);
            let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency));
            let total = urls.len();

            for (index, url) in urls.into_iter().enumerate() {
                let semaphore = semaphore.clone();
                let result_tx = result_tx.clone();
                let http_client = http_client.clone();
                tokio::spawn(async move {
                    let permit = semaphore.acquire_owned().await.map_err(|err| {
                        Error::Remote(format!("download semaphore closed unexpectedly: {}", err))
                    });
                    let result = match permit {
                        Ok(_permit) => download_url(http_client, url).await,
                        Err(err) => Err(err),
                    };
                    let _ = result_tx.send((index, result)).await;
                });
            }

            drop(result_tx);

            let mut next_index = 0usize;
            let mut pending: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
            let mut received = 0usize;

            while let Some((index, result)) = result_rx.recv().await {
                received += 1;
                match result {
                    Ok(data) => {
                        pending.insert(index, data);
                    }
                    Err(err) => {
                        let _ = sender.send(Err(err)).await;
                        return;
                    }
                }

                while let Some(data) = pending.remove(&next_index) {
                    if sender.send(Ok(data)).await.is_err() {
                        return;
                    }
                    next_index += 1;
                }

                if received == total {
                    break;
                }
            }
        });

        Ok(ReceiverStream::new(receiver))
    }

    /// Copy files inside a volume.
    pub async fn copy(
        &mut self,
        volume: &Volume,
        src_paths: Vec<String>,
        dst_path: String,
        options: VolumeCopyOptions,
    ) -> Result<()> {
        ensure_volume_v2(volume)?;
        if src_paths.is_empty() {
            return Err(Error::Invalid(
                "volume copy requires at least one source path".to_string(),
            ));
        }
        if dst_path.is_empty() {
            return Err(Error::Invalid(
                "volume copy destination cannot be empty".to_string(),
            ));
        }

        self.client
            .inner_mut()
            .volume_copy_files2(VolumeCopyFiles2Request {
                volume_id: volume.id().to_string(),
                src_paths,
                dst_path,
                recursive: options.recursive,
            })
            .await
            .map_err(|status| map_v2_required_error(&status).unwrap_or_else(|| status.into()))?;

        Ok(())
    }

    /// Remove files from a volume.
    pub async fn remove(
        &mut self,
        volume: &Volume,
        path: &str,
        options: VolumeRemoveOptions,
    ) -> Result<()> {
        if path.is_empty() {
            return Err(Error::Invalid(
                "volume remove path cannot be empty".to_string(),
            ));
        }

        match volume.version {
            Some(VolumeFsVersion::V1) => {
                self.client
                    .inner_mut()
                    .volume_remove_file(VolumeRemoveFileRequest {
                        volume_id: volume.id().to_string(),
                        path: path.to_string(),
                        recursive: options.recursive,
                    })
                    .await?;
            }
            _ => {
                let request = VolumeRemoveFile2Request {
                    volume_id: volume.id().to_string(),
                    path: path.to_string(),
                    recursive: options.recursive,
                };
                self.client
                    .inner_mut()
                    .volume_remove_file2(request)
                    .await
                    .map_err(|status| {
                        map_v2_required_error(&status).unwrap_or_else(|| status.into())
                    })?;
            }
        }

        Ok(())
    }

    /// Commit pending changes for a mounted volume.
    pub async fn commit(&mut self, volume: &Volume) -> Result<VolumeCommitResult> {
        let response = self
            .client
            .inner_mut()
            .volume_commit(build_volume_commit_request(volume)?)
            .await?
            .into_inner();

        Ok(VolumeCommitResult::from_proto(response))
    }

    /// Reload mounted state for a volume after a commit.
    pub async fn reload(&mut self, volume: &Volume) -> Result<()> {
        self.client
            .inner_mut()
            .volume_reload(build_volume_reload_request(volume)?)
            .await?;

        Ok(())
    }

    /// Rename a volume and return an updated local handle.
    pub async fn rename(&mut self, volume: &Volume, name: &str) -> Result<Volume> {
        self.client
            .inner_mut()
            .volume_rename(build_volume_rename_request(volume, name)?)
            .await?;

        Ok(renamed_volume(volume, name))
    }
}

fn current_timestamp_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn default_download_concurrency() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(4)
        .max(1)
}

fn ensure_volume_id(volume: &Volume, operation: &str) -> Result<String> {
    if volume.id().is_empty() {
        return Err(Error::Invalid(format!(
            "volume {} requires a non-empty volume id",
            operation
        )));
    }

    Ok(volume.id().to_string())
}

fn build_volume_commit_request(volume: &Volume) -> Result<VolumeCommitRequest> {
    Ok(VolumeCommitRequest {
        volume_id: ensure_volume_id(volume, "commit")?,
    })
}

fn build_volume_reload_request(volume: &Volume) -> Result<VolumeReloadRequest> {
    Ok(VolumeReloadRequest {
        volume_id: ensure_volume_id(volume, "reload")?,
    })
}

fn build_volume_rename_request(volume: &Volume, name: &str) -> Result<VolumeRenameRequest> {
    if name.is_empty() {
        return Err(Error::Invalid(
            "volume rename requires a non-empty name".to_string(),
        ));
    }

    Ok(VolumeRenameRequest {
        volume_id: ensure_volume_id(volume, "rename")?,
        name: name.to_string(),
    })
}

fn renamed_volume(volume: &Volume, name: &str) -> Volume {
    let mut renamed = volume.clone();
    renamed.name = Some(name.to_string());
    renamed
}

fn ensure_volume_v2(volume: &Volume) -> Result<()> {
    match volume.version {
        Some(VolumeFsVersion::V2) | None => Ok(()),
        Some(version) => Err(Error::Invalid(format!(
            "volume operation requires VolumeFsVersion::V2 (current: {:?})",
            version
        ))),
    }
}

fn map_v2_required_error(status: &tonic::Status) -> Option<Error> {
    let message = status.message();
    if matches!(
        status.code(),
        tonic::Code::Unimplemented | tonic::Code::FailedPrecondition
    ) && message.contains("v1 volume")
    {
        return Some(Error::Invalid(format!(
            "volume operation requires VolumeFsVersion::V2 ({})",
            message
        )));
    }
    None
}

fn volume_version_from_metadata(
    metadata: Option<&crate::api::VolumeMetadata>,
) -> Option<VolumeFsVersion> {
    let metadata = metadata?;
    let version = metadata.version();
    if version == VolumeFsVersion::Unspecified {
        None
    } else {
        Some(version)
    }
}

async fn download_urls_concurrent(urls: Vec<String>, concurrency: usize) -> Result<Vec<Vec<u8>>> {
    let concurrency = concurrency.max(1);
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency));
    let http_client = reqwest::Client::new();
    let mut tasks = Vec::with_capacity(urls.len());

    for (index, url) in urls.into_iter().enumerate() {
        let permit = semaphore.clone().acquire_owned().await.map_err(|err| {
            Error::Remote(format!("download semaphore closed unexpectedly: {}", err))
        })?;
        let http_client = http_client.clone();

        tasks.push(tokio::spawn(async move {
            let _permit = permit;
            let data = download_url(http_client, url).await?;
            Ok::<(usize, Vec<u8>), Error>((index, data))
        }));
    }

    let mut chunks: Vec<Option<Vec<u8>>> = vec![None; tasks.len()];
    for task in tasks {
        let (index, data) = task
            .await
            .map_err(|err| Error::Remote(format!("download task failed: {}", err)))??;
        if index >= chunks.len() {
            return Err(Error::Remote(
                "download task returned invalid index".to_string(),
            ));
        }
        chunks[index] = Some(data);
    }

    let mut output = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        output.push(chunk.ok_or_else(|| Error::Remote("download missing block data".to_string()))?);
    }

    Ok(output)
}

fn concatenate_chunks(chunks: Vec<Vec<u8>>) -> Result<Vec<u8>> {
    let total: usize = chunks.iter().map(|chunk| chunk.len()).sum();
    let mut output = Vec::with_capacity(total);
    for chunk in chunks {
        output.extend_from_slice(&chunk);
    }
    Ok(output)
}

async fn download_url(client: reqwest::Client, url: String) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|err| Error::Remote(format!("download failed: {}", err)))?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::Remote(format!(
            "download failed with status {}",
            status
        )));
    }
    let body = response
        .bytes()
        .await
        .map_err(|err| Error::Remote(format!("download failed reading response: {}", err)))?;
    Ok(body.to_vec())
}

fn split_into_blocks(file: VolumeUploadFile) -> Result<UploadFilePlan> {
    if file.path.is_empty() {
        return Err(Error::Invalid(
            "upload file path cannot be empty".to_string(),
        ));
    }

    let VolumeUploadFile { path, data, mode } = file;
    let mut blocks = Vec::new();
    let mut offset = 0usize;
    while offset < data.len() {
        let end = (offset + VOLUME_BLOCK_SIZE).min(data.len());
        let mut hasher = Sha256::new();
        hasher.update(&data[offset..end]);
        let digest = hasher.finalize();
        blocks.push(UploadBlock {
            start: offset,
            end,
            digest: digest.into(),
        });
        offset = end;
    }

    Ok(UploadFilePlan {
        path,
        size: data.len() as u64,
        mode,
        blocks,
        data,
    })
}

fn build_put_files2_request_files(
    plans: &[UploadFilePlan],
    put_responses: &HashMap<[u8; 32], Vec<u8>>,
) -> Vec<crate::api::volume_put_files2_request::File> {
    plans
        .iter()
        .map(|plan| {
            let blocks = plan
                .blocks
                .iter()
                .map(|block| crate::api::volume_put_files2_request::Block {
                    contents_sha256: block.digest.to_vec(),
                    put_response: put_responses.get(&block.digest).cloned(),
                })
                .collect();

            crate::api::volume_put_files2_request::File {
                path: plan.path.clone(),
                size: plan.size,
                blocks,
                mode: plan.mode,
            }
        })
        .collect()
}

fn resolve_missing_block_data(
    plans: &[UploadFilePlan],
    missing_block: &crate::api::volume_put_files2_response::MissingBlock,
) -> Result<([u8; 32], Vec<u8>)> {
    let file_index = missing_block.file_index as usize;
    let block_index = missing_block.block_index as usize;

    let plan = plans.get(file_index).ok_or_else(|| {
        Error::Remote(format!(
            "missing block references invalid file index {}",
            file_index
        ))
    })?;

    let block = plan.blocks.get(block_index).ok_or_else(|| {
        Error::Remote(format!(
            "missing block references invalid block index {}",
            block_index
        ))
    })?;

    let data = plan.data[block.start..block.end].to_vec();
    Ok((block.digest, data))
}

impl<'a> VolumeService<'a> {
    async fn get_file_urls_by_id(&mut self, volume_id: &str, path: &str) -> Result<Vec<String>> {
        if volume_id.is_empty() {
            return Err(Error::Invalid("volume id cannot be empty".to_string()));
        }
        if path.is_empty() {
            return Err(Error::Invalid(
                "volume file path cannot be empty".to_string(),
            ));
        }

        let response = match self
            .client
            .inner_mut()
            .volume_get_file2(crate::api::VolumeGetFile2Request {
                volume_id: volume_id.to_string(),
                path: path.to_string(),
                start: 0,
                len: 0,
            })
            .await
        {
            Ok(response) => response.into_inner(),
            Err(status) => {
                if let Some(error) = map_v2_required_error(&status) {
                    return Err(error);
                }
                if status.code() == tonic::Code::NotFound {
                    return Err(Error::Invalid("volume file not found".to_string()));
                }
                return Err(status.into());
            }
        };

        if response.get_urls.is_empty() {
            return Err(Error::Remote(
                "volume download returned no URLs".to_string(),
            ));
        }

        Ok(response.get_urls)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        VOLUME_BLOCK_SIZE, Volume, VolumeCommitResult, VolumeCopyOptions, VolumeDownloadOptions,
        VolumeFileEntry, VolumeFileType, VolumeUploadFile, VolumeUploadOptions,
        build_put_files2_request_files, build_volume_commit_request, build_volume_reload_request,
        build_volume_rename_request, default_download_concurrency, ensure_volume_v2,
        renamed_volume, resolve_missing_block_data, run_ephemeral_heartbeat_loop,
        split_into_blocks,
    };
    use crate::VolumeFsVersion;
    use crate::api::volume_put_files2_response::MissingBlock;
    use std::collections::HashMap;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tokio::sync::watch;
    use tokio::time::Duration;

    #[test]
    fn split_into_blocks_single_block() {
        let file = VolumeUploadFile::new("test.txt", b"hello".to_vec());
        let plan = split_into_blocks(file).expect("plan");
        assert_eq!(plan.blocks.len(), 1);
        assert_eq!(plan.blocks[0].start, 0);
        assert_eq!(plan.blocks[0].end, 5);
    }

    #[test]
    fn split_into_blocks_multiple_blocks() {
        let mut data = vec![0u8; VOLUME_BLOCK_SIZE + 1];
        data[VOLUME_BLOCK_SIZE] = 1;
        let file = VolumeUploadFile::new("big.bin", data);
        let plan = split_into_blocks(file).expect("plan");
        assert_eq!(plan.blocks.len(), 2);
        assert_eq!(plan.blocks[0].start, 0);
        assert_eq!(plan.blocks[0].end, VOLUME_BLOCK_SIZE);
        assert_eq!(plan.blocks[1].start, VOLUME_BLOCK_SIZE);
        assert_eq!(plan.blocks[1].end, VOLUME_BLOCK_SIZE + 1);
    }

    #[test]
    fn build_request_files_includes_put_response() {
        let file = VolumeUploadFile::new("test.txt", b"hello".to_vec());
        let plan = split_into_blocks(file).expect("plan");
        let mut responses = HashMap::new();
        let digest = plan.blocks[0].digest;
        responses.insert(digest, b"ok".to_vec());
        let files = build_put_files2_request_files(&[plan], &responses);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].blocks.len(), 1);
        assert_eq!(
            files[0].blocks[0].put_response.as_deref(),
            Some(b"ok".as_ref())
        );
    }

    #[test]
    fn resolve_missing_block_data_out_of_range() {
        let file = VolumeUploadFile::new("test.txt", b"hello".to_vec());
        let plan = split_into_blocks(file).expect("plan");
        let missing = MissingBlock {
            file_index: 1,
            block_index: 0,
            put_url: "https://example.com".to_string(),
        };
        let err = resolve_missing_block_data(&[plan], &missing).expect_err("error");
        let message = format!("{}", err);
        assert!(message.contains("invalid file index"));
    }

    #[test]
    fn volume_upload_options_builder() {
        let options = VolumeUploadOptions::default()
            .with_overwrite(true)
            .with_put_concurrency(8);
        assert!(options.overwrite);
        assert_eq!(options.put_concurrency, 8);

        let overwrite = VolumeUploadOptions::overwrite();
        assert!(overwrite.overwrite);
        assert_eq!(overwrite.put_concurrency, 4);
    }

    #[test]
    fn volume_download_options_builder() {
        let options = VolumeDownloadOptions::default().with_concurrency(2);
        assert_eq!(options.concurrency, 2);
    }

    #[test]
    fn default_download_concurrency_is_nonzero() {
        assert!(default_download_concurrency() >= 1);
    }

    #[test]
    fn volume_copy_options_builder() {
        let options = VolumeCopyOptions::default().with_recursive(true);
        assert!(options.recursive);

        let recursive = VolumeCopyOptions::recursive();
        assert!(recursive.recursive);
    }

    #[test]
    fn volume_file_entry_maps_proto() {
        let entry = crate::api::FileEntry {
            path: "/data/file.txt".to_string(),
            r#type: crate::api::file_entry::FileType::File as i32,
            mtime: 42,
            size: 9001,
        };

        let mapped = VolumeFileEntry::from_proto(entry);
        assert_eq!(mapped.path, "/data/file.txt");
        assert_eq!(mapped.file_type, VolumeFileType::File);
        assert_eq!(mapped.mtime, 42);
        assert_eq!(mapped.size, 9001);
    }

    #[test]
    fn ensure_volume_v2_rejects_v1() {
        let volume = Volume::new("vo-1", None, None, Some(VolumeFsVersion::V1), false);
        let err = ensure_volume_v2(&volume).expect_err("error");
        let message = format!("{}", err);
        assert!(message.contains("V2"));
    }

    #[test]
    fn volume_read_only_clone_sets_flag() {
        let volume = Volume::new(
            "vo-1",
            Some("name".to_string()),
            Some("main".to_string()),
            Some(VolumeFsVersion::V2),
            false,
        );
        assert!(!volume.is_read_only());

        let read_only = volume.read_only();
        assert!(read_only.is_read_only());
        assert_eq!(read_only.id(), "vo-1");
        assert_eq!(read_only.name(), Some("name"));

        // Original value is unchanged.
        assert!(!volume.is_read_only());
    }

    #[test]
    fn resolve_missing_block_data_ok() {
        let file = VolumeUploadFile::new("test.txt", b"hello".to_vec());
        let plan = split_into_blocks(file).expect("plan");
        let missing = MissingBlock {
            file_index: 0,
            block_index: 0,
            put_url: "https://example.com".to_string(),
        };
        let (digest, data) = resolve_missing_block_data(&[plan.clone()], &missing).expect("ok");
        assert_eq!(digest, plan.blocks[0].digest);
        assert_eq!(data, b"hello".to_vec());
    }

    #[test]
    fn volume_commit_result_maps_proto() {
        let result =
            VolumeCommitResult::from_proto(crate::api::VolumeCommitResponse { skip_reload: true });
        assert!(result.skip_reload);
    }

    #[test]
    fn build_volume_commit_request_uses_volume_id() {
        let volume = Volume::new("vo-123", None, None, Some(VolumeFsVersion::V2), false);
        let request = build_volume_commit_request(&volume).expect("request");
        assert_eq!(request.volume_id, "vo-123");
    }

    #[test]
    fn build_volume_reload_request_uses_volume_id() {
        let volume = Volume::new("vo-123", None, None, Some(VolumeFsVersion::V2), false);
        let request = build_volume_reload_request(&volume).expect("request");
        assert_eq!(request.volume_id, "vo-123");
    }

    #[test]
    fn build_volume_commit_request_requires_volume_id() {
        let volume = Volume::new("", None, None, Some(VolumeFsVersion::V2), false);
        let err = build_volume_commit_request(&volume).expect_err("error");
        assert!(format!("{}", err).contains("commit"));
    }

    #[test]
    fn build_volume_rename_request_requires_name() {
        let volume = Volume::new("vo-123", None, None, Some(VolumeFsVersion::V2), false);
        let err = build_volume_rename_request(&volume, "").expect_err("error");
        assert!(format!("{}", err).contains("non-empty name"));
    }

    #[test]
    fn build_volume_rename_request_uses_volume_id_and_name() {
        let volume = Volume::new("vo-123", None, None, Some(VolumeFsVersion::V2), false);
        let request = build_volume_rename_request(&volume, "renamed").expect("request");
        assert_eq!(request.volume_id, "vo-123");
        assert_eq!(request.name, "renamed");
    }

    #[test]
    fn renamed_volume_updates_name_without_touching_original() {
        let original = Volume::new(
            "vo-123",
            Some("before".to_string()),
            Some("main".to_string()),
            Some(VolumeFsVersion::V2),
            false,
        );

        let renamed = renamed_volume(&original, "after");
        assert_eq!(renamed.id(), "vo-123");
        assert_eq!(renamed.name(), Some("after"));
        assert_eq!(renamed.environment(), Some("main"));
        assert_eq!(original.name(), Some("before"));
    }

    #[tokio::test(start_paused = true)]
    async fn ephemeral_heartbeat_loop_ticks_until_stopped() {
        let (stop_tx, stop_rx) = watch::channel(false);
        let counter = Arc::new(AtomicUsize::new(0));
        let counter_task = counter.clone();

        let handle = tokio::spawn(async move {
            run_ephemeral_heartbeat_loop(stop_rx, Duration::from_secs(1), move || {
                let counter_task = counter_task.clone();
                async move {
                    counter_task.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            })
            .await;
        });

        tokio::task::yield_now().await;
        assert_eq!(counter.load(Ordering::SeqCst), 1);

        tokio::time::advance(Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(counter.load(Ordering::SeqCst), 2);

        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        let count = counter.load(Ordering::SeqCst);
        assert!((3..=4).contains(&count), "expected 3-4 ticks, got {count}");

        stop_tx.send(true).expect("stop signal");
        handle.await.expect("join");

        let stopped_at = counter.load(Ordering::SeqCst);
        tokio::time::advance(Duration::from_secs(10)).await;
        tokio::task::yield_now().await;
        assert_eq!(counter.load(Ordering::SeqCst), stopped_at);
    }

    #[tokio::test(start_paused = true)]
    async fn ephemeral_heartbeat_loop_stops_on_not_found() {
        let (_stop_tx, stop_rx) = watch::channel(false);
        let counter = Arc::new(AtomicUsize::new(0));
        let counter_task = counter.clone();
        let mut calls = 0usize;

        let handle = tokio::spawn(async move {
            run_ephemeral_heartbeat_loop(stop_rx, Duration::from_secs(1), move || {
                calls += 1;
                let counter_task = counter_task.clone();
                let result = if calls == 1 {
                    Err(tonic::Status::not_found("missing"))
                } else {
                    Ok(())
                };
                async move {
                    counter_task.fetch_add(1, Ordering::SeqCst);
                    result
                }
            })
            .await;
        });

        handle.await.expect("join");
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }
}
