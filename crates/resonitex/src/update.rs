//! GitHub release checks.
//!
//! The app is distributed through GitHub releases, so the only update source
//! is the public release feed. No token is sent and drafts are ignored.

use std::time::Duration;

use semver::Version;
use serde::Deserialize;

const RELEASES_URL: &str = "https://api.github.com/repos/ZokuTe/resonitex/releases?per_page=30";

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
}

#[derive(Default)]
pub struct UpdateState {
    pub checking: bool,
    pub checked: bool,
    pub available: Option<UpdateInfo>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ReleasePayload {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
}

/// Return the newest published release newer than `env!("CARGO_PKG_VERSION")`.
pub async fn check() -> Result<Option<UpdateInfo>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|error| error.to_string())?;

    let response = client
        .get(RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|error| error.to_string())?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub API returned HTTP {}",
            response.status().as_u16()
        ));
    }

    let releases: Vec<ReleasePayload> = response.json().await.map_err(|error| error.to_string())?;
    let current = Version::parse(env!("CARGO_PKG_VERSION"))
        .map_err(|error| format!("invalid current version: {error}"))?;

    Ok(newest_newer(releases, &current))
}

fn newest_newer(releases: Vec<ReleasePayload>, current: &Version) -> Option<UpdateInfo> {
    let mut newest: Option<(Version, UpdateInfo)> = None;
    for release in releases {
        if release.draft {
            continue;
        }
        let Some(raw) = release.tag_name.strip_prefix('v') else {
            continue;
        };
        let Ok(version) = Version::parse(raw) else {
            continue;
        };
        if version <= *current {
            continue;
        }
        let info = UpdateInfo {
            version: release.tag_name,
            url: release.html_url,
        };
        if newest
            .as_ref()
            .is_none_or(|(candidate, _)| version > *candidate)
        {
            newest = Some((version, info));
        }
    }
    newest.map(|(_, info)| info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_newest_published_version_newer_than_current() {
        let releases: Vec<ReleasePayload> = serde_json::from_value(serde_json::json!([
            {"tag_name": "v0.1.0-alpha.1", "html_url": "old"},
            {"tag_name": "v0.2.0-alpha.1", "html_url": "alpha2"},
            {"tag_name": "v0.2.0", "html_url": "stable"},
            {"tag_name": "v0.3.0", "html_url": "draft", "draft": true},
            {"tag_name": "not-a-version", "html_url": "bad"}
        ]))
        .unwrap();
        let current = Version::parse("0.1.0-alpha.1").unwrap();
        let update = newest_newer(releases, &current).unwrap();
        assert_eq!(update.version, "v0.2.0");
        assert_eq!(update.url, "stable");
    }
}
