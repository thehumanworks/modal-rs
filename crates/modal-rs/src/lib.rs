//! # modal-rs
//!
//! Unofficial Rust SDK for [Modal.com](https://modal.com) - the serverless cloud compute platform.
//!
//! This crate provides high-level abstractions for the Modal API, enabling you to create
//! and manage sandboxes, apps, and other Modal resources from Rust.
//!
//! ## Quick Start
//!
//! ```rust,no_run
//! use modal_rs::{ModalClient, AppOptions, Image, SandboxOptions};
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let mut client = ModalClient::connect().await?;
//!     let app = client.get_or_create_app("my-app", "main", AppOptions::create_if_missing()).await?;
//!     let image = Image::from_id("im-xxx");
//!     let sandbox = client.sandboxes().create(&app, &image, SandboxOptions::default()).await?;
//!     println!("Sandbox: {}", sandbox.id());
//!     Ok(())
//! }
//! ```
//!
//! ## Output
//!
//! ```rust,no_run
//! use modal_rs as modal;
//!
//! // Enable SDK log output globally for this scope.
//! let _guard = modal::enable_output();
//! ```
//!
//! ## Configuration
//!
//! By default, `ModalClient::connect()` loads credentials from `~/.modal.toml`.
//! You can override behavior to match other Modal SDKs:
//!
//! - `MODAL_CONFIG_PATH` overrides the config path.
//! - `MODAL_PROFILE` selects a profile; otherwise the first profile with `active = true` is used.
//! - Env vars override profile values: `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET`, `MODAL_SERVER_URL`,
//!   `MODAL_ENVIRONMENT`, `MODAL_IMAGE_BUILDER_VERSION`, `MODAL_LOGLEVEL`,
//!   `MODAL_TASK_COMMAND_ROUTER_INSECURE`.
//!
//! Example `~/.modal.toml`:
//!
//! ```toml
//! [default]
//! token_id = "..."
//! token_secret = "..."
//! active = true
//! ```

// Internal proto modules (not exposed to external crates)
pub(crate) mod modal {
    pub mod client {
        #![allow(clippy::large_enum_variant)]
        #![allow(clippy::enum_variant_names)]
        #![allow(dead_code)]
        tonic::include_proto!("modal.client");
    }

    pub mod task_command_router {
        #![allow(clippy::large_enum_variant)]
        tonic::include_proto!("modal.task_command_router");
    }
}

// Internal re-exports for crate use
pub(crate) use modal::client as api;
#[allow(unused_imports)]
pub(crate) use modal::task_command_router;

pub mod agent_images;
pub mod app;
pub mod auth;
pub mod authoring;
pub(crate) mod blob_transfer;
pub mod cbor;
pub mod client;
pub mod cloud_bucket_mount;
pub mod cls;
pub mod cluster;
pub mod config;
pub mod container;
pub mod dict;
pub mod domain;
pub mod environment;
pub mod error;
pub mod function;
pub mod function_authoring;
pub mod image;
pub mod mount;
pub mod network_file_system;
pub mod output;
pub mod pickle;
pub mod proxy;
pub mod queue;
pub mod sandbox;
pub mod sandbox_filesystem;
pub mod secret;
pub mod tunnel;
pub(crate) mod utils;
pub mod volume;
pub mod workspace;

// Key public types
pub use agent_images::{AgentImageBuilder, AgentImageKind, BaseImageOptions};
pub use api::{
    AppDeployVisibility, AppState, AppStopSource, SeekWhence, SystemErrorCode, VolumeFsVersion,
};
pub use app::{
    App, AppCommitInfo, AppCreateOptions, AppCreateResult, AppDeployOptions, AppDeployResult,
    AppDeploymentInfo, AppGetObjectsOptions, AppInfo, AppLayoutInfo, AppLogEntry, AppLogsBatch,
    AppLogsFollower, AppLogsOptions, AppLogsStream, AppObjectInfo, AppObjectKind,
    AppPublishOptions, AppPublishResult, AppPublishWarning, AppPublishWarningType, AppService,
    AppSetObjectsOptions,
};
pub use auth::{
    AuthService, ModalCredentials, ServiceUserIdentityInfo, TokenFlow, TokenFlowCreateOptions,
    TokenFlowWaitResult, TokenInfo, TokenInfoIdentity, UserIdentityInfo,
};
pub use authoring::{Cron, Period, Retries, Schedule, SchedulerPlacement};
pub use client::{AppOptions, ModalClient};
pub use cloud_bucket_mount::{CloudBucketMount, CloudBucketMountMetadataTtl};
pub use cls::{Cls, ClsFromNameOptions, ClsInstance, ClsParameterValue, ClsService};
pub use cluster::{ClusterInfo, ClusterListOptions, ClusterNodeInfo, ClusterService};
pub use container::{
    ContainerExecFileDescriptor, ContainerExecInput, ContainerExecOptions,
    ContainerExecOutputChunk, ContainerExecOutputMessage, ContainerExecOutputOption,
    ContainerExecOutputOptions, ContainerExecOutputStream, ContainerExecSession,
    ContainerExecWaitResult, ContainerInfo, ContainerListOptions, ContainerPtyInfo,
    ContainerPtyType, ContainerService,
};
pub use dict::{
    Dict, DictContentsStream, DictCreateOptions, DictDeleteOptions, DictFromNameOptions, DictInfo,
    DictListOptions, DictService,
};
pub use domain::{
    DomainCertificateStatus, DomainCreateResult, DomainDnsRecord, DomainDnsRecordType, DomainInfo,
    DomainService,
};
pub use environment::{
    EnvironmentInfo, EnvironmentMetadataInfo, EnvironmentService, EnvironmentUpdateOptions,
};
pub use error::{Error, Result};
pub use function::{
    Function, FunctionCall, FunctionCallGraph, FunctionCallGraphCall, FunctionCallGraphInput,
    FunctionCallGraphStatus, FunctionCurrentStats, FunctionFromNameOptions, FunctionMapOutput,
    FunctionSchedulingParams, FunctionService, PreparedFunctionDeploymentResult,
    PreparedFunctionDeploymentSpec, PreparedFunctionReleaseMode, PreparedFunctionReleaseResult,
};
pub use function_authoring::{
    ClassCreateResult, ClassCreateSpec, ClassHandleInfo, ClassMethodBinding,
    FunctionCloudBucketMount, FunctionCreateResult, FunctionCreateSpec, FunctionCreateWarning,
    FunctionCreateWarningType, FunctionDataFormat, FunctionDefinition, FunctionDefinitionType,
    FunctionHandleInfo, FunctionKind, FunctionMethodDefinition, FunctionPrecreateResult,
    FunctionPrecreateSpec, FunctionVolumeMount, FunctionWebhook, FunctionWebhookAsyncMode,
    FunctionWebhookType,
};
pub use image::{
    DEFAULT_DEBIAN_SLIM_TAG, Image, ImageDockerfileCommandsOptions, ImageFromRegistryOptions,
    ImageRegistryAuth, ImageService,
};
pub use modal::client::FileDescriptor;
pub use mount::{Mount, MountCreateOptions, MountFromNameOptions, MountService, MountUploadFile};
pub use network_file_system::{
    NetworkFileSystem, NetworkFileSystemCloudProvider, NetworkFileSystemCreateOptions,
    NetworkFileSystemFileEntry, NetworkFileSystemFileType, NetworkFileSystemFromNameOptions,
    NetworkFileSystemInfo, NetworkFileSystemRemoveOptions, NetworkFileSystemService,
    NetworkFileSystemUploadFile,
};
pub use output::{
    OutputLogEntry, OutputOptions, enable_output, enable_output_with, output_enabled,
};
pub use proxy::{Proxy, ProxyIpInfo, ProxyIpStatus, ProxyService};
pub use queue::{
    Queue, QueueClearOptions, QueueCreateOptions, QueueDeleteOptions, QueueFromNameOptions,
    QueueGetOptions, QueueInfo, QueueIter, QueueIterateOptions, QueueLenOptions, QueueListOptions,
    QueuePutOptions, QueueService,
};
pub use sandbox::{
    Sandbox, SandboxConnectCredentials, SandboxConnectTokenOptions, SandboxExecExitStatus,
    SandboxExecOptions, SandboxExecOutput, SandboxExecOutputStream, SandboxExecPoller,
    SandboxExecResult, SandboxExecStream, SandboxInfo, SandboxListOptions, SandboxLogEntry,
    SandboxLogFileDescriptor, SandboxLogsBatch, SandboxLogsFollower, SandboxLogsOptions,
    SandboxLogsStream, SandboxOptions, SandboxPtyInfo, SandboxPtyType, SandboxResourceInfo,
    SandboxResourceUsage, SandboxResourceValue, SandboxResources, SandboxRestoreNameOverride,
    SandboxRestoreOptions, SandboxService, SandboxSnapshot, SandboxSnapshotStatus,
    SandboxSnapshotWaitResult, SandboxSshInfo, SandboxSshOptions, SandboxTag, SandboxTaskInfo,
    SandboxTunnel, SandboxVolumeMount, SandboxWaitResult,
};
pub use sandbox_filesystem::{SandboxFile, SandboxFilesystem};
pub use secret::{
    Secret, SecretDeleteOptions, SecretFromMapOptions, SecretFromNameOptions, SecretInfo,
    SecretListOptions, SecretService,
};
pub use tunnel::{TunnelEndpoint, TunnelProtocol, TunnelService, TunnelStartOptions};
pub use volume::{
    Volume, VolumeCommitResult, VolumeCopyOptions, VolumeCreateOptions, VolumeDeleteOptions,
    VolumeDownloadOptions, VolumeDownloadStream, VolumeFileEntry, VolumeFileType,
    VolumeFromNameOptions, VolumeListFilesOptions, VolumeListOptions, VolumeRemoveOptions,
    VolumeService, VolumeUploadFile, VolumeUploadOptions,
};
pub use workspace::{
    WorkspaceBillingReportEntry, WorkspaceBillingReportOptions, WorkspaceLookupInfo,
    WorkspaceService,
};
