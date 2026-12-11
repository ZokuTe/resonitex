//! Typed access to the public Resonite (SkyFrost) API.
//!
//! Two pieces, deliberately small:
//! - [`http::Client`] for the REST endpoints used by the app.
//! - [`hub::Hub`] for real-time messages, contacts and presence over SignalR.
//!
//! The API is marked unstable by the Resonite team, so models ignore unknown
//! fields and enum-like strings degrade to `Unknown` instead of failing.

pub mod error;
pub mod http;
pub mod hub;
pub mod models;
pub mod status;

pub use error::{Error, Result};
pub use http::{API_BASE, Auth, Client};
pub use hub::{Hub, HubEvent};

/// Compute the stable `UID` header value for this install. The API only
/// requires that it be a stable SHA-256 per device.
pub fn device_uid(stable_id: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(stable_id.as_bytes()))
}

/// Resonite hashes a session id with the status' salt to publish presence
/// without exposing the session id. Result is uppercase hex, no dashes.
pub fn session_hash(session_id: &str, salt: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(session_id.as_bytes());
    hasher.update(salt.as_bytes());
    hex::encode_upper(hasher.finalize())
}

#[cfg(test)]
mod tests {
    #[test]
    fn session_hash_is_uppercase_hex_and_salted() {
        let a = super::session_hash("S-abc", "salt");
        let b = super::session_hash("S-abc", "other");
        assert_eq!(a.len(), 64);
        assert_eq!(a, a.to_uppercase());
        assert_ne!(a, b);
    }
}
