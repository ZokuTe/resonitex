//! Shared HTTP client for small metadata requests.
//!
//! Events, update checks and community indexes are fetched infrequently and
//! never share cookies, so one pooled client keeps idle connections bounded
//! while callers set their own per-request deadlines.

use std::sync::OnceLock;
use std::time::Duration;

fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .pool_idle_timeout(Duration::from_secs(10))
        .pool_max_idle_per_host(2)
        .build()
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "failed to build shared HTTP client");
            reqwest::Client::new()
        })
}

pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(build_client)
}
