//! Resonite mod management library used by Resonitex.
//!
//! It is an independent, MIT-licensed implementation of the manifest,
//! installed-state, transactional download, deletion, and discovery behaviour
//! documented from Resolute. It does not depend on any UI toolkit.

pub mod discover;
pub mod error;
pub mod manager;
pub mod manifest;
pub mod models;
pub mod paths;
pub mod store;

pub use discover::Discovery;
pub use error::{CANCELLED_MESSAGE, Error, Result};
pub use manager::{DiscoveryOutcome, InstallProgress, LoadedMods, ModManager};
pub use manifest::{MANIFEST_URL, ManifestClient, ManifestConfig, ManifestData};
pub use models::{
    Mod, ModArtifact, ModAuthor, ModIndex, ModVersion, UNKNOWN_VERSION_TEXT,
    UNRECOGNIZED_ARTIFACT_BASE_URL, UNRECOGNIZED_GROUP, unknown_version,
};
pub use store::ModStore;
