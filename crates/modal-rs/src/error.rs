//! Error types for modal-rs.

use std::fmt;

use crate::api::SystemErrorCode;

/// The error type for modal-rs operations.
#[derive(Debug)]
pub enum Error {
    /// Configuration error (e.g., missing ~/.modal.toml)
    Config(String),
    /// gRPC/transport error
    Transport(tonic::transport::Error),
    /// gRPC status error
    Status(tonic::Status),
    /// Invalid metadata value
    InvalidMetadata(tonic::metadata::errors::InvalidMetadataValue),
    /// Invalid input or unsupported configuration
    Invalid(String),
    /// Remote API returned a failure result
    Remote(String),
    /// Sandbox filesystem error with a system error code.
    SandboxFilesystem {
        code: SystemErrorCode,
        message: String,
    },
    /// Sandbox wait timed out
    SandboxTimeout(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(msg) => write!(f, "configuration error: {}", msg),
            Error::Transport(e) => write!(f, "transport error: {}", e),
            Error::Status(s) => write!(f, "gRPC error: {}", s),
            Error::InvalidMetadata(e) => write!(f, "invalid metadata: {}", e),
            Error::Invalid(msg) => write!(f, "invalid input: {}", msg),
            Error::Remote(msg) => write!(f, "remote error: {}", msg),
            Error::SandboxFilesystem { code, message } => {
                if message.is_empty() {
                    write!(f, "sandbox filesystem error: {:?}", code)
                } else {
                    write!(f, "sandbox filesystem error ({:?}): {}", code, message)
                }
            }
            Error::SandboxTimeout(msg) => write!(f, "sandbox timeout: {}", msg),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Config(_) => None,
            Error::Transport(e) => Some(e),
            Error::Status(e) => Some(e),
            Error::InvalidMetadata(e) => Some(e),
            Error::Invalid(_) => None,
            Error::Remote(_) => None,
            Error::SandboxFilesystem { .. } => None,
            Error::SandboxTimeout(_) => None,
        }
    }
}

impl From<tonic::transport::Error> for Error {
    fn from(e: tonic::transport::Error) -> Self {
        Error::Transport(e)
    }
}

impl From<tonic::Status> for Error {
    fn from(e: tonic::Status) -> Self {
        Error::Status(e)
    }
}

impl From<tonic::metadata::errors::InvalidMetadataValue> for Error {
    fn from(e: tonic::metadata::errors::InvalidMetadataValue) -> Self {
        Error::InvalidMetadata(e)
    }
}

impl From<std::env::VarError> for Error {
    fn from(e: std::env::VarError) -> Self {
        Error::Config(format!("environment variable error: {}", e))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Config(format!("IO error: {}", e))
    }
}

impl From<toml::de::Error> for Error {
    fn from(e: toml::de::Error) -> Self {
        Error::Config(format!("TOML parse error: {}", e))
    }
}

/// A specialized Result type for modal-rs operations.
pub type Result<T> = std::result::Result<T, Error>;
