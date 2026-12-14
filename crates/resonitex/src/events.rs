//! Public Resonite community events.
//!
//! The events provider is independent of the Resonite API. The list is public
//! and needs no account; the app only keeps the latest response in memory.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;

const EVENTS_URL: &str = "https://events.resonite.com/v2/events?format_type=JSON";

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Event {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub session_image: Option<String>,
    #[serde(default)]
    pub location_str: Option<String>,
    #[serde(default)]
    pub location_web_session_url: Option<String>,
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub end_time: Option<String>,
    #[serde(default)]
    pub community_name: String,
    #[serde(default)]
    pub community_url: Option<String>,
    #[serde(default)]
    pub tags: String,
}

impl Event {
    pub fn start(&self) -> Option<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(&self.start_time)
            .ok()
            .map(|time| time.with_timezone(&Utc))
    }

    pub fn end(&self) -> Option<DateTime<Utc>> {
        self.end_time
            .as_deref()
            .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
            .map(|time| time.with_timezone(&Utc))
    }

    pub fn image_url(&self) -> Option<String> {
        self.session_image
            .as_ref()
            .filter(|url| !url.is_empty())
            .cloned()
    }

    pub fn web_url(&self) -> Option<String> {
        self.location_web_session_url
            .as_deref()
            .filter(|url| !url.is_empty())
            .or_else(|| self.community_url.as_deref().filter(|url| !url.is_empty()))
            .map(str::to_string)
    }

    pub fn tags(&self) -> Vec<String> {
        self.tags
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty() && !tag.eq_ignore_ascii_case("resonite"))
            .map(str::to_string)
            .collect()
    }
}

pub async fn fetch() -> Result<Vec<Event>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(EVENTS_URL)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let mut events: Vec<Event> = response.json().await.map_err(|error| error.to_string())?;
    events.retain(|event| event.start().is_some() && !event.name.trim().is_empty());
    events.sort_by_key(|event| event.start());
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_split_and_resonite_is_hidden() {
        let event = Event {
            tags: "resonite, public, music".into(),
            ..Default::default()
        };
        assert_eq!(event.tags(), ["public", "music"]);
    }

    #[test]
    fn invalid_times_are_ignored() {
        let event = Event {
            start_time: "not-a-date".into(),
            ..Default::default()
        };
        assert!(event.start().is_none());
    }
}
