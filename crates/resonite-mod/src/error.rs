use std::io;
use std::path::PathBuf;

use reqwest::StatusCode;
use semver::Version;

/// Error text produced by [`Error::Cancelled`].
pub const CANCELLED_MESSAGE: &str = "operation cancelled";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("HTTP request returned status {0}")]
    Http(StatusCode),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("path error: {0}")]
    Path(String),
    #[error("invalid semver: {0}")]
    Semver(#[from] semver::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("checksum mismatch for {file}: expected {expected}, got {actual}")]
    Checksum {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("unknown version {version} for mod {id}")]
    UnknownVersion { id: String, version: Version },
    #[error("mod is not installed: {0}")]
    NotInstalled(String),
    #[error("Resonite path is not configured")]
    NoResonitePath,
    #[error("Resonite directory does not exist: {0}")]
    MissingBase(PathBuf),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("operation cancelled")]
    Cancelled,
    #[error("artifact operation failed: {0}")]
    Artifact(String),
    #[error("background task failed: {0}")]
    Task(String),
    #[error("operation timed out: {0}")]
    Timeout(String),
}

pub type Result<T> = std::result::Result<T, Error>;
