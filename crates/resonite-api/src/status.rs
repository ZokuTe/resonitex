//! Public status-page and Steam announcement models.
//!
//! `status.resonite.com` is an Uptime Kuma instance. Its public frontend reads
//! two anonymous JSON endpoints: the page definition and the heartbeat/uptime
//! feed. Steam's news endpoint is likewise public and needs no API key.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

fn deserialize_heartbeat_map<'de, D>(
    deserializer: D,
) -> std::result::Result<HashMap<u64, Vec<Heartbeat>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: HashMap<String, serde_json::Value> = Deserialize::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|(key, value)| {
            let monitor_id = key.parse::<u64>().ok()?;
            let beats = serde_json::from_value(value).ok()?;
            Some((monitor_id, beats))
        })
        .collect())
}

fn deserialize_uptime_map<'de, D>(
    deserializer: D,
) -> std::result::Result<HashMap<u64, f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw: HashMap<String, serde_json::Value> = Deserialize::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|(key, value)| {
            let monitor_id = key.strip_suffix("_24")?.parse::<u64>().ok()?;
            let uptime = value.as_f64()?;
            Some((monitor_id, uptime))
        })
        .collect())
}

fn serialize_uptime_map<S>(
    map: &HashMap<u64, f64>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mut out = serializer.serialize_map(Some(map.len()))?;
    for (monitor_id, uptime) in map {
        out.serialize_entry(&format!("{monitor_id}_24"), uptime)?;
    }
    out.end()
}

pub const RESONITE_STATUS_PAGE: &str = "https://status.resonite.com/api/status-page/resonite";
pub const RESONITE_STATUS_HEARTBEAT: &str =
    "https://status.resonite.com/api/status-page/heartbeat/resonite";
pub const RESONITE_STATUS_INCIDENTS: &str =
    "https://status.resonite.com/api/status-page/resonite/incident-history";
pub const STEAM_NEWS_URL: &str = "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/";
pub const RESONITE_STEAM_APP_ID: &str = "2519830";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusPage {
    #[serde(default)]
    pub config: StatusConfig,
    #[serde(default)]
    pub incidents: Vec<StatusIncident>,
    #[serde(default)]
    pub public_group_list: Vec<StatusGroup>,
    #[serde(default)]
    pub maintenance_list: Vec<StatusIncident>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusConfig {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub auto_refresh_interval: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusGroup {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub weight: i32,
    #[serde(default)]
    pub monitor_list: Vec<StatusMonitor>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusMonitor {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub send_url: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heartbeat {
    #[serde(default)]
    pub status: u8,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub msg: Option<String>,
    #[serde(default)]
    pub ping: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFeed {
    #[serde(default)]
    pub page: StatusPage,
    #[serde(default, deserialize_with = "deserialize_heartbeat_map")]
    pub heartbeat_list: HashMap<u64, Vec<Heartbeat>>,
    #[serde(
        default,
        deserialize_with = "deserialize_uptime_map",
        serialize_with = "serialize_uptime_map"
    )]
    pub uptime_list: HashMap<u64, f64>,
    #[serde(default)]
    pub incident_history: Vec<StatusIncident>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusHeartbeatResponse {
    #[serde(default, deserialize_with = "deserialize_heartbeat_map")]
    pub heartbeat_list: HashMap<u64, Vec<Heartbeat>>,
    #[serde(
        default,
        deserialize_with = "deserialize_uptime_map",
        serialize_with = "serialize_uptime_map"
    )]
    pub uptime_list: HashMap<u64, f64>,
    #[serde(default)]
    pub incident_history: Vec<StatusIncident>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusIncidentHistory {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub incidents: Vec<StatusIncident>,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub has_more: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusIncident {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub created_date: Option<String>,
    #[serde(default)]
    pub last_updated_date: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub active: bool,
    #[serde(default, rename = "pin")]
    pub pin: bool,
    #[serde(default)]
    pub status_page_id: Option<u64>,
}

impl StatusFeed {
    pub fn heartbeat(&self, monitor_id: u64) -> Option<&Heartbeat> {
        self.heartbeat_list
            .get(&monitor_id)
            .and_then(|beats| beats.last())
    }

    pub fn uptime(&self, monitor_id: u64) -> Option<f64> {
        self.uptime_list.get(&monitor_id).copied()
    }

    /// Uptime Kuma status codes: 0 down, 1 up, 2 pending, 3 maintenance.
    pub fn monitor_status(&self, monitor_id: u64) -> Option<u8> {
        self.heartbeat(monitor_id).map(|beat| beat.status)
    }

    /// The worst current monitor state, used for the page-wide badge.
    pub fn overall_status(&self) -> u8 {
        let mut worst = 1u8;
        for group in &self.page.public_group_list {
            for monitor in &group.monitor_list {
                let Some(status) = self.monitor_status(monitor.id) else {
                    continue;
                };
                worst = match status {
                    0 => 0,
                    2 if worst != 0 => 2,
                    3 if worst == 1 => 3,
                    _ => worst,
                };
            }
        }
        worst
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SteamNewsResponse {
    #[serde(default)]
    pub appnews: SteamAppNews,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAppNews {
    #[serde(default)]
    pub appid: u64,
    #[serde(default)]
    pub newsitems: Vec<SteamNewsItem>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamNewsItem {
    #[serde(default)]
    pub gid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub contents: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub feedlabel: Option<String>,
    #[serde(default)]
    pub date: i64,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl SteamNewsItem {
    pub fn published_at(&self) -> Option<DateTime<Utc>> {
        DateTime::from_timestamp(self.date, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_uptime_kuma_feed_and_worst_status() {
        let feed: StatusFeed = serde_json::from_value(json!({
            "page": {
                "config": { "title": "Resonite" },
                "publicGroupList": [{
                    "id": 1,
                    "name": "Services",
                    "monitorList": [
                        { "id": 2, "name": "Wiki", "type": "http" },
                        { "id": 3, "name": "API", "type": "http" }
                    ]
                }]
            },
            "heartbeatList": {
                "2": [{ "status": 1, "time": "2026-12-10 02:30:02", "ping": 100 }],
                "3": [{ "status": 0, "time": "2026-12-10 02:30:02", "ping": 0 }]
            },
            "uptimeList": { "2_24": 1.0, "3_24": 0.98 }
        }))
        .unwrap();
        assert_eq!(feed.monitor_status(2), Some(1));
        assert_eq!(feed.overall_status(), 0);
        assert_eq!(feed.uptime(3), Some(0.98));
    }

    #[test]
    fn tolerates_malformed_status_map_entries() {
        let payload = json!({
            "heartbeatList": {
                "2": [{ "status": 1 }],
                "not-a-monitor": [{ "status": 0 }],
                "3": "not-an-array"
            },
            "uptimeList": {
                "2_24": 0.99,
                "not-a-monitor_24": 1.0,
                "3_7": 0.5,
                "4_24": "bad"
            }
        });
        let feed: StatusFeed = serde_json::from_value(payload.clone()).unwrap();
        assert_eq!(feed.monitor_status(2), Some(1));
        assert!(!feed.heartbeat_list.contains_key(&3));
        assert_eq!(feed.uptime(2), Some(0.99));
        assert_eq!(feed.uptime_list.len(), 1);

        let response: StatusHeartbeatResponse = serde_json::from_value(payload).unwrap();
        assert_eq!(response.heartbeat_list.get(&2).unwrap()[0].status, 1);
        assert!(!response.heartbeat_list.contains_key(&3));
        assert_eq!(response.uptime_list.get(&2), Some(&0.99));
        assert_eq!(response.uptime_list.len(), 1);
    }

    #[test]
    fn serializes_status_maps_in_wire_shape() {
        let mut heartbeat_list = HashMap::new();
        heartbeat_list.insert(
            7,
            vec![Heartbeat {
                status: 1,
                ..Default::default()
            }],
        );
        let mut uptime_list = HashMap::new();
        uptime_list.insert(7, 0.75);

        let feed = StatusFeed {
            heartbeat_list: heartbeat_list.clone(),
            uptime_list: uptime_list.clone(),
            ..Default::default()
        };
        let value = serde_json::to_value(&feed).unwrap();
        assert_eq!(value["heartbeatList"]["7"][0]["status"], 1);
        assert_eq!(value["uptimeList"], json!({ "7_24": 0.75 }));

        let response = StatusHeartbeatResponse {
            heartbeat_list,
            uptime_list,
            ..Default::default()
        };
        let value = serde_json::to_value(&response).unwrap();
        assert_eq!(value["heartbeatList"]["7"][0]["status"], 1);
        assert_eq!(value["uptimeList"], json!({ "7_24": 0.75 }));
    }

    #[test]
    fn parses_paginated_incident_history() {
        let history: StatusIncidentHistory = serde_json::from_value(json!({
            "ok": true,
            "incidents": [{
                "id": 2,
                "style": "danger",
                "title": "Wiki Emergency Shut Off",
                "content": "Wiki is down",
                "pin": false,
                "active": false,
                "createdDate": "2026-10-23 01:48:24",
                "lastUpdatedDate": "2026-10-23 05:06:24"
            }],
            "total": 2,
            "nextCursor": null,
            "hasMore": false
        }))
        .unwrap();
        assert!(history.ok);
        assert_eq!(history.incidents[0].title, "Wiki Emergency Shut Off");
        assert!(!history.incidents[0].active);
        assert_eq!(history.incidents[0].style.as_deref(), Some("danger"));
    }

    #[test]
    fn parses_steam_news() {
        let news: SteamNewsResponse = serde_json::from_value(json!({
            "appnews": {
                "appid": 2519830,
                "newsitems": [{
                    "gid": "1",
                    "title": "Update",
                    "url": "https://store.steampowered.com/news/1",
                    "contents": "Hello",
                    "date": 1796081033
                }]
            }
        }))
        .unwrap();
        assert_eq!(news.appnews.newsitems[0].title, "Update");
        assert!(news.appnews.newsitems[0].published_at().is_some());
    }
}
