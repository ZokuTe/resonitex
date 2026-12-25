//! Public Resonite community events.
//!
//! The events provider is independent of the Resonite API. The list is public
//! and needs no account; the app only keeps the latest response in memory.

use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;

const EVENTS_URL: &str = "https://events.resonite.com/v2/events?format_type=JSON";
const MAX_EVENTS_BODY: usize = 8 * 1024 * 1024;

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "failed to build events HTTP client");
                reqwest::Client::new()
            })
    })
}

fn push_capped(body: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<(), String> {
    if chunk.len() > limit.saturating_sub(body.len()) {
        return Err(format!("events response exceeds {limit} bytes"));
    }
    body.extend_from_slice(chunk);
    Ok(())
}

fn parse_events(events: Vec<Event>) -> Vec<Event> {
    let mut parsed: Vec<(DateTime<Utc>, Event)> = events
        .into_iter()
        .filter(|event| !event.name.trim().is_empty())
        .filter_map(|event| event.start().map(|start| (start, event)))
        .collect();
    parsed.sort_by_key(|(start, _)| *start);
    parsed.into_iter().map(|(_, event)| event).collect()
}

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
    let response = http_client()
        .get(EVENTS_URL)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let mut response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_EVENTS_BODY as u64)
    {
        return Err(format!("events response exceeds {MAX_EVENTS_BODY} bytes"));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        push_capped(&mut body, &chunk, MAX_EVENTS_BODY)?;
    }
    let events: Vec<Event> = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
    Ok(parse_events(events))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, name: &str, start_time: &str) -> Event {
        Event {
            id: id.into(),
            name: name.into(),
            start_time: start_time.into(),
            ..Default::default()
        }
    }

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

    #[test]
    fn parse_events_filters_and_keeps_stable_order_for_ties() {
        let parsed = parse_events(vec![
            event("late", "Later", "2026-01-02T00:00:00Z"),
            event("blank", "   ", "2026-01-01T00:00:00Z"),
            event("invalid", "Invalid", "not-a-date"),
            event("early-a", "Early A", "2026-01-01T00:00:00Z"),
            event("early-b", "Early B", "2026-01-01T00:00:00Z"),
        ]);
        let ids: Vec<&str> = parsed.iter().map(|event| event.id.as_str()).collect();
        assert_eq!(ids, ["early-a", "early-b", "late"]);
    }

    #[test]
    fn push_capped_respects_the_body_limit() {
        let limit = MAX_EVENTS_BODY;
        let mut body = Vec::new();
        push_capped(&mut body, &[1, 2, 3], 3).unwrap();
        assert!(push_capped(&mut body, &[4], 3).is_err());
        assert_eq!(body, [1, 2, 3]);
        assert_eq!(limit, 8 * 1024 * 1024);
    }
}
