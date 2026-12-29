//! Read-only clients for the two community Resonite item indexes.
//!
//! These services are undocumented and volunteer-run. Keep all parsing and
//! endpoint knowledge here so a change on either side stays contained.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::i18n::Language;

const UNIPOCKET_API: &str = "https://api.uni-pocket.com/api";
const RESDEX_API: &str = "https://resdex.moonclaw.eu";
const RESPONSE_LIMIT: usize = 4 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(18);

fn push_capped(body: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<(), String> {
    if chunk.len() > limit.saturating_sub(body.len()) {
        return Err(format!("response exceeds {limit} bytes"));
    }
    body.extend_from_slice(chunk);
    Ok(())
}

async fn read_json<T: DeserializeOwned>(
    mut response: reqwest::Response,
    source: &str,
) -> Result<T, String> {
    if response
        .content_length()
        .is_some_and(|length| length > RESPONSE_LIMIT as u64)
    {
        return Err(format!("{source} response exceeds {RESPONSE_LIMIT} bytes"));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("{source}: {error}"))?
    {
        push_capped(&mut body, &chunk, RESPONSE_LIMIT)
            .map_err(|error| format!("{source}: {error}"))?;
    }
    serde_json::from_slice(&body).map_err(|error| format!("{source}: {error}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiscoverSource {
    All,
    UniPocket,
    ResDex,
}

impl DiscoverSource {
    pub const ALL: [Self; 3] = [Self::All, Self::UniPocket, Self::ResDex];

    fn includes_unipocket(self) -> bool {
        matches!(self, Self::All | Self::UniPocket)
    }

    fn includes_resdex(self) -> bool {
        matches!(self, Self::All | Self::ResDex)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiscoverCategory {
    All,
    Avatars,
    Models,
    Worlds,
    Audio,
    Visuals,
    Other,
}

impl DiscoverCategory {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Avatars,
        Self::Models,
        Self::Worlds,
        Self::Audio,
        Self::Visuals,
        Self::Other,
    ];

    /// ResDex accepts `category:` filters inside `q`. Categories without a
    /// single ResDex equivalent use multiple queries or a negated filter.
    fn resdex_filters(self) -> &'static [&'static str] {
        match self {
            // Directories are filtered out after parsing; the discovery page
            // is for items, so an unfiltered query is enough here.
            Self::All => &[""],
            Self::Avatars => &["category:avatar"],
            Self::Models => &["category:model"],
            Self::Worlds => &["category:world"],
            Self::Audio => &["category:audio"],
            Self::Visuals => &["category:texture", "category:video", "category:photo"],
            Self::Other => &["category:!avatar category:!model category:!world \
                category:!audio category:!texture category:!video category:!photo"],
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DiscoverItem {
    pub item_id: Option<String>,
    pub title: String,
    pub owner_id: String,
    pub owner_name: String,
    pub record_id: Option<String>,
    pub record_type: String,
    pub object_type: Option<String>,
    pub description: String,
    pub tags: Vec<String>,
    pub thumbnail: Option<String>,
    pub asset_uri: Option<String>,
    pub path: Option<String>,
    pub updated: Option<String>,
    pub category_hint: Option<DiscoverCategory>,
    /// Cached classification computed once the item is finalized after any
    /// tag merging. `None` until finalized; `category()` falls back to
    /// detecting from the fields above in that case.
    pub resolved_category: Option<DiscoverCategory>,
    pub source_unipocket: bool,
    pub source_resdex: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DiscoverSpill {
    pub schema: u32,
    pub generation: u64,
    pub query: String,
    pub source: DiscoverSource,
    pub category: DiscoverCategory,
    pub language: String,
    pub items: Vec<DiscoverItem>,
}

impl DiscoverItem {
    pub fn key(&self) -> String {
        if let Some(record_id) = &self.record_id {
            return format!("{}/{}", self.owner_id, record_id);
        }
        if let Some(item_id) = &self.item_id {
            return format!("up:{item_id}");
        }
        format!("{}:{}", self.owner_id, self.title)
    }

    /// Allocation-free equivalent of comparing [`Self::key`] to `key`.
    pub fn matches_key(&self, key: &str) -> bool {
        if let Some(record_id) = &self.record_id {
            key.strip_prefix(self.owner_id.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
                == Some(record_id.as_str())
        } else if let Some(item_id) = &self.item_id {
            key.strip_prefix("up:") == Some(item_id.as_str())
        } else {
            key.strip_prefix(self.owner_id.as_str())
                .and_then(|rest| rest.strip_prefix(':'))
                == Some(self.title.as_str())
        }
    }

    pub fn record_uri(&self) -> Option<String> {
        let record_id = self.record_id.as_ref()?;
        if self.owner_id.is_empty() {
            return None;
        }
        Some(format!("resrec:///{}/{}", self.owner_id, record_id))
    }

    pub fn category(&self) -> DiscoverCategory {
        if let Some(category) = self.category_hint {
            return category;
        }
        if let Some(category) = self.resolved_category {
            return category;
        }
        detect_category(
            &self.record_type,
            self.object_type.as_deref(),
            &self.tags,
            &self.title,
        )
    }

    fn finalize_category(&mut self) {
        self.resolved_category = Some(match self.category_hint {
            Some(category) => category,
            None => detect_category(
                &self.record_type,
                self.object_type.as_deref(),
                &self.tags,
                &self.title,
            ),
        });
    }

    fn merge(&mut self, other: DiscoverItem) {
        self.resolved_category = None;
        self.source_unipocket |= other.source_unipocket;
        self.source_resdex |= other.source_resdex;
        if self.description.is_empty() {
            self.description = other.description;
        }
        if self.thumbnail.is_none() {
            self.thumbnail = other.thumbnail;
        }
        if self.asset_uri.is_none() {
            self.asset_uri = other.asset_uri;
        }
        if self.category_hint.is_none() {
            self.category_hint = other.category_hint;
        }
        if self.path.is_none() {
            self.path = other.path;
        }
        if self.item_id.is_none() {
            self.item_id = other.item_id;
        }
        for tag in other.tags {
            if !self.tags.iter().any(|existing| existing == &tag) {
                self.tags.push(tag);
            }
        }
    }
}

/// Fetch both indexes and return a mixed, de-duplicated result.
pub async fn load(
    query: String,
    source: DiscoverSource,
    category: DiscoverCategory,
    language: Language,
) -> Result<Vec<DiscoverItem>, String> {
    let client = crate::http::client();

    let query = query.trim().to_string();
    let unipocket = async {
        if !source.includes_unipocket() {
            return Ok(Vec::new());
        }
        let result = if query.is_empty() {
            recent_unipocket(client, language).await
        } else {
            search_unipocket(client, &query, language).await
        };
        result.map(|items| {
            items
                .into_iter()
                .filter(|item| category == DiscoverCategory::All || item.category() == category)
                .collect::<Vec<_>>()
        })
    };
    let resdex = async {
        if !source.includes_resdex() {
            return Ok(Vec::new());
        }
        search_resdex(client, &query, category).await
    };

    let (unipocket, resdex) = tokio::join!(unipocket, resdex);
    let mut errors = Vec::new();
    let unipocket = match unipocket {
        Ok(items) => items,
        Err(error) => {
            tracing::warn!(%error, "UniPocket discover request failed");
            errors.push(format!("UniPocket: {error}"));
            Vec::new()
        }
    };
    let resdex = match resdex {
        Ok(items) => items,
        Err(error) => {
            tracing::warn!(%error, "ResDex discover request failed");
            errors.push(format!("ResDex: {error}"));
            Vec::new()
        }
    };

    let items = merge_sources(unipocket, resdex);
    if items.is_empty() && !errors.is_empty() {
        return Err(errors.join(" · "));
    }
    Ok(items)
}

async fn recent_unipocket(
    client: &reqwest::Client,
    language: Language,
) -> Result<Vec<DiscoverItem>, String> {
    let response = client
        .get(format!("{UNIPOCKET_API}/timeline"))
        .timeout(REQUEST_TIMEOUT)
        .query(&[("size", "60")])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let events: Vec<UpEvent> = read_json(response, "UniPocket timeline").await?;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for event in events {
        let Some(item) = event.item else {
            continue;
        };
        let Some(item) = normalize_unipocket(item, language) else {
            continue;
        };
        if seen.insert(item.key()) {
            items.push(item);
        }
    }
    Ok(items)
}

async fn search_unipocket(
    client: &reqwest::Client,
    query: &str,
    language: Language,
) -> Result<Vec<DiscoverItem>, String> {
    let response = client
        .get(format!("{UNIPOCKET_API}/search"))
        .timeout(REQUEST_TIMEOUT)
        .query(&[("q", query), ("size", "40"), ("page", "1")])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let search: UpSearch = read_json(response, "UniPocket search").await?;
    Ok(search
        .items
        .into_iter()
        .filter_map(|item| normalize_unipocket(item, language))
        .collect())
}

async fn search_resdex(
    client: &reqwest::Client,
    query: &str,
    category: DiscoverCategory,
) -> Result<Vec<DiscoverItem>, String> {
    let limit = if query.is_empty() { 30 } else { 40 };
    let filters = category.resdex_filters();
    if let [filter] = filters {
        let result = search_resdex_filter(client, query, filter, category).await;
        return collect_resdex_filter_results(std::iter::once(result), limit);
    }
    if filters.is_empty() {
        return Ok(Vec::new());
    }

    let mut tasks = tokio::task::JoinSet::new();
    for (index, filter) in filters.iter().enumerate() {
        let client = client.clone();
        let query = query.to_string();
        let filter = filter.to_string();
        tasks.spawn(async move {
            (
                index,
                search_resdex_filter(&client, &query, &filter, category).await,
            )
        });
    }
    let mut slots: Vec<Option<Result<Vec<DiscoverItem>, String>>> =
        (0..filters.len()).map(|_| None).collect();
    while let Some(joined) = tasks.join_next().await {
        let (index, result) = joined.map_err(|error| error.to_string())?;
        slots[index] = Some(result);
    }
    let results = slots.into_iter().map(|slot| {
        slot.unwrap_or_else(|| Err("ResDex search task did not produce a result".into()))
    });
    collect_resdex_filter_results(results, limit)
}

async fn search_resdex_filter(
    client: &reqwest::Client,
    query: &str,
    filter: &str,
    category: DiscoverCategory,
) -> Result<Vec<DiscoverItem>, String> {
    let q = combine_resdex_query(query, filter);
    let response = client
        .get(format!("{RESDEX_API}/search"))
        .timeout(REQUEST_TIMEOUT)
        .query(&[("q", q.as_str()), ("page", "1"), ("safeish_search", "On")])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let response = response
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let search: ResdexSearch = read_json(response, "ResDex search").await?;
    Ok(search
        .results
        .into_iter()
        .filter_map(normalize_resdex)
        .filter(|item| category == DiscoverCategory::All || item.category() == category)
        .collect())
}

fn collect_resdex_filter_results(
    results: impl IntoIterator<Item = Result<Vec<DiscoverItem>, String>>,
    limit: usize,
) -> Result<Vec<DiscoverItem>, String> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut errors = Vec::new();
    for result in results {
        match result {
            Ok(batch) => {
                for item in batch {
                    if seen.insert(item.key()) {
                        items.push(item);
                        if items.len() >= limit {
                            return Ok(items);
                        }
                    }
                }
            }
            Err(error) => errors.push(error),
        }
    }
    // A multi-query category (Visuals runs texture/video/photo separately) can
    // lose one request without losing the others. Only report failure when no
    // result at all was produced.
    if items.is_empty() && !errors.is_empty() {
        Err(errors.join(" · "))
    } else {
        Ok(items)
    }
}

fn combine_resdex_query(query: &str, filter: &str) -> String {
    match (query.is_empty(), filter.is_empty()) {
        (true, true) => String::new(),
        (true, false) => filter.to_string(),
        (false, true) => query.to_string(),
        (false, false) => format!("{query} {filter}"),
    }
}

fn merge_sources(unipocket: Vec<DiscoverItem>, resdex: Vec<DiscoverItem>) -> Vec<DiscoverItem> {
    let mut output: Vec<DiscoverItem> = Vec::with_capacity(unipocket.len() + resdex.len());
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut up = unipocket.into_iter();
    let mut rd = resdex.into_iter();
    loop {
        let next_up = up.next();
        let next_rd = rd.next();
        if next_up.is_none() && next_rd.is_none() {
            break;
        }
        for item in next_up.into_iter().chain(next_rd) {
            let key = item.key();
            if let Some(position) = positions.get(&key).copied() {
                output[position].merge(item);
            } else {
                positions.insert(key, output.len());
                output.push(item);
            }
        }
    }
    for item in &mut output {
        item.finalize_category();
    }
    output
}

fn normalize_unipocket(item: UpItem, language: Language) -> Option<DiscoverItem> {
    let object = item.object;
    if object.id.is_empty() {
        return None;
    }
    let title = {
        let localized = item.title.pick(language);
        if localized.trim().is_empty() {
            object.name
        } else {
            localized
        }
    };
    let tags: Vec<String> = item
        .tags
        .into_iter()
        .map(|tag| tag.pick(language))
        .filter(|tag| !tag.trim().is_empty())
        .collect();
    let object_type = object.object_type.filter(|value| !value.is_empty());
    let record_type = if object.record_type.is_empty() {
        "object".to_string()
    } else {
        object.record_type
    };
    let item_id = if item.id.is_empty() {
        None
    } else {
        Some(item.id)
    };
    Some(DiscoverItem {
        item_id,
        title,
        owner_id: object.owner_id,
        owner_name: object.owner_name,
        record_id: Some(object.id),
        record_type,
        object_type,
        description: item.description.pick(language),
        tags,
        thumbnail: object.thumbnail_uri.as_deref().and_then(asset_url),
        asset_uri: object.asset_uri,
        path: Some(object.path).filter(|path| !path.is_empty()),
        updated: Some(item.updated_at).filter(|value| !value.is_empty()),
        category_hint: None,
        resolved_category: None,
        source_unipocket: true,
        source_resdex: false,
    })
}

fn normalize_resdex(record: ResdexRecord) -> Option<DiscoverItem> {
    if record.id.is_empty() {
        return None;
    }
    let record_type = if record.record_type.is_empty() {
        "object".to_string()
    } else {
        record.record_type
    };
    if matches!(
        record_type.to_ascii_lowercase().as_str(),
        "directory" | "link"
    ) {
        return None;
    }
    let category = record.category.trim().to_ascii_lowercase();
    let category_hint = resdex_category_hint(&category);
    let object_type = if category.is_empty() || category == "unknown" {
        None
    } else {
        Some(category)
    };
    let title = if record.name.is_empty() {
        record.id.clone()
    } else {
        record.name
    };
    let path = if record.path.is_empty() {
        None
    } else {
        Some(record.path.join("\\"))
    };
    Some(DiscoverItem {
        item_id: None,
        title,
        owner_id: record.owner_id,
        owner_name: record.owner_name,
        record_id: Some(record.id),
        record_type,
        object_type,
        description: String::new(),
        tags: Vec::new(),
        thumbnail: record.thumbnail_uri.as_deref().and_then(asset_url),
        asset_uri: record.asset_uri,
        path,
        updated: None,
        category_hint,
        resolved_category: None,
        source_unipocket: false,
        source_resdex: true,
    })
}

fn resdex_category_hint(category: &str) -> Option<DiscoverCategory> {
    match category {
        "avatar" => Some(DiscoverCategory::Avatars),
        "model" => Some(DiscoverCategory::Models),
        "world" => Some(DiscoverCategory::Worlds),
        "audio" => Some(DiscoverCategory::Audio),
        "texture" | "video" | "photo" => Some(DiscoverCategory::Visuals),
        "" | "unknown" => None,
        _ => Some(DiscoverCategory::Other),
    }
}

fn asset_url(uri: &str) -> Option<String> {
    resonite_api::models::asset_url(uri)
}

fn detect_category(
    record_type: &str,
    object_type: Option<&str>,
    tags: &[String],
    title: &str,
) -> DiscoverCategory {
    let record_type = record_type.to_ascii_lowercase();
    let object_type = object_type.unwrap_or_default().to_ascii_lowercase();
    let mut haystack = tags.join(" ").to_ascii_lowercase();
    haystack.push(' ');
    haystack.push_str(&title.to_ascii_lowercase());

    if record_type == "world" || object_type.contains("world") || haystack.contains("world") {
        return DiscoverCategory::Worlds;
    }
    if object_type.contains("avatar") || haystack.contains("avatar") {
        return DiscoverCategory::Avatars;
    }
    if object_type.contains("model") || haystack.contains("3d model") || haystack.contains("model")
    {
        return DiscoverCategory::Models;
    }
    if object_type.contains("audio") || haystack.contains("audio") || haystack.contains("sound") {
        return DiscoverCategory::Audio;
    }
    if object_type.contains("texture")
        || object_type.contains("material")
        || object_type.contains("video")
        || object_type.contains("image")
        || object_type.contains("photo")
        || haystack.contains("texture")
        || haystack.contains("material")
        || haystack.contains("video")
        || haystack.contains("photo")
    {
        return DiscoverCategory::Visuals;
    }
    DiscoverCategory::Other
}

#[derive(Debug, Deserialize)]
struct UpSearch {
    #[serde(default)]
    items: Vec<UpItem>,
}

#[derive(Debug, Deserialize)]
struct UpEvent {
    #[serde(default)]
    item: Option<UpItem>,
}

#[derive(Debug, Deserialize)]
struct UpItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: Localized,
    #[serde(default)]
    description: Localized,
    #[serde(default)]
    tags: Vec<UpTag>,
    #[serde(default)]
    object: UpObject,
    #[serde(default, rename = "updatedAt")]
    updated_at: String,
}

#[derive(Debug, Default, Deserialize)]
struct UpObject {
    #[serde(default)]
    id: String,
    #[serde(default, rename = "ownerId")]
    owner_id: String,
    #[serde(default, rename = "ownerName")]
    owner_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
    #[serde(default, rename = "recordType")]
    record_type: String,
    #[serde(default, rename = "objectType")]
    object_type: Option<String>,
    #[serde(default, rename = "assetUri")]
    asset_uri: Option<String>,
    #[serde(default, rename = "thumbnailUri")]
    thumbnail_uri: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct UpTag {
    #[serde(default)]
    en: String,
    #[serde(default)]
    ja: String,
    #[serde(default)]
    ko: String,
}

impl UpTag {
    fn pick(&self, language: Language) -> String {
        let preferred = match language {
            Language::Ja => &self.ja,
            Language::Zh | Language::En => &self.en,
        };
        [preferred, &self.en, &self.ja, &self.ko]
            .into_iter()
            .find(|value| !value.trim().is_empty())
            .cloned()
            .unwrap_or_default()
    }
}

#[derive(Debug, Default, Deserialize)]
struct Localized {
    #[serde(default)]
    en: String,
    #[serde(default)]
    ja: String,
    #[serde(default)]
    ko: String,
}

impl Localized {
    fn pick(&self, language: Language) -> String {
        let preferred = match language {
            Language::Ja => &self.ja,
            Language::Zh | Language::En => &self.en,
        };
        [preferred, &self.en, &self.ja, &self.ko]
            .into_iter()
            .find(|value| !value.trim().is_empty())
            .cloned()
            .unwrap_or_default()
    }
}

#[derive(Debug, Deserialize)]
struct ResdexSearch {
    #[serde(default)]
    results: Vec<ResdexRecord>,
}

#[derive(Debug, Default, Deserialize)]
struct ResdexRecord {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    owner_id: String,
    #[serde(default)]
    owner_name: String,
    #[serde(default)]
    record_type: String,
    #[serde(default)]
    path: Vec<String>,
    #[serde(default)]
    asset_uri: Option<String>,
    #[serde(default)]
    thumbnail_uri: Option<String>,
    #[serde(default)]
    category: String,
}

/// Demo data for `--demo`; it deliberately uses the same shape as the live
/// clients so the page can be inspected without touching either service.
pub fn demo_items(language: Language) -> Vec<DiscoverItem> {
    let copy = |en: &str, ja: &str, zh: &str| match language {
        Language::Ja => ja.to_string(),
        Language::Zh => zh.to_string(),
        Language::En => en.to_string(),
    };
    let mut items = vec![
        demo_item(
            Some("040f2df5-7465-4ff4-a9f9-40ac4ad7a2f4"),
            "Lens flare MK.III : MirPASEC",
            "U-mirpasec",
            "MirPASEC",
            "R-01a26961-780b-75ac-a8a7-f283f4536c68",
            "object",
            None,
            copy(
                "A softer lens flare with adjustable halos and light shafts. The halo now passes through walls.",
                "ハローと光条を調整したレンズフレア。ハローが壁を透過するようになりました。",
                "调整了光晕与光束的镜头光晕。光晕现在可以穿透墙壁。",
            ),
            &["Art", "Tool"],
            Some("resdb:///6b905625c55d8656b0f8bb9b2d9a55a6111a7f8fc1bcf59351425d4cd7cb220f.brson"),
            "Inventory\\MirPASEC items\\Decorations\\Lens flare MK.III",
            true,
            false,
        ),
        demo_item(
            Some("3d05224e-6a39-4ecc-8afe-df774175e679"),
            "Realistic panda",
            "U-MarkN",
            "MarkN",
            "R-01a17da9-d112-76e5-b11a-adb7c92c4b97",
            "object",
            Some("common_avatar"),
            copy(
                "A giant panda avatar with a viewpoint on its back and room for eight passengers.",
                "背中に視点があり、8人まで乗れるジャイアントパンダのアバター。",
                "视角位于背上的大熊猫 avatar，最多可以搭载八个人。",
            ),
            &["Avatar", "3D model"],
            Some("resdb:///a70e7daa535b45ec5234050deb416c7139ee92a3ee0b61943d3a08e4cfe0a50d.brson"),
            "Inventory\\Avatars\\Free avatars",
            true,
            true,
        ),
        demo_item(
            None,
            "Avatar",
            "G-Creator-Jam",
            "Creator Jam",
            "R-20fd5979-65f0-43b1-a2a6-b2bb79888c0b",
            "object",
            Some("common_avatar"),
            copy(
                "A small common avatar from the Creator Jam public folder.",
                "Creator Jam の公開フォルダにある小さな共通アバター。",
                "Creator Jam 公共文件夹里的一个小型通用 avatar。",
            ),
            &["common_avatar", "avatar"],
            Some("resdb:///b4dd53e90d0a10e502ec18515c72ab224b9167d4a171fde6aa64c10b10a210ba.brson"),
            "Inventory\\Creator Jam Public\\Avatars\\IK less Avatars",
            false,
            true,
        ),
        demo_item(
            None,
            "EffectSequencer",
            "U-KPere",
            "K-Pere",
            "R-019fbba2-f965-7c87-89dd-a0de151dcc58",
            "object",
            None,
            copy(
                "A panel for turning the active effects of a performance on and off.",
                "演出のアクティブを On/Off できるシーケンサパネル。",
                "用于开关演出效果的活动面板。",
            ),
            &["Tool", "UniFesta Kotobuki"],
            Some("resdb:///7664154c7bb487eb624cf0e9cd3e3927a4a4d19342d401b2c3ef917c9ea5bd9d.brson"),
            "Inventory\\K-Pere Share\\Mobile Effects",
            true,
            false,
        ),
        demo_item(
            None,
            "MusicalClock",
            "U-KPere",
            "K-Pere",
            "R-01a0a57e-40a6-4f6d-9a3c-7f1e3c8b2a10",
            "object",
            None,
            copy(
                "A musical clock with three animations and a small shelf for a favourite item.",
                "3種類のアニメーションと、お気に入りを置ける小さな棚があるからくり時計。",
                "带三种动画和一个小搁板的音乐时钟。",
            ),
            &["Art", "toy"],
            Some("resdb:///6b905625c55d8656b0f8bb9b2d9a55a6111a7f8fc1bcf59351425d4cd7cb220f.brson"),
            "Inventory\\K-Pere Share\\Decorations",
            false,
            true,
        ),
        demo_item(
            None,
            "Neon Conservatory",
            "U-DemoMori",
            "Mori",
            "R-01a1c8f0-3b1c-4f6e-9a71-5e1c3d2b4a60",
            "world",
            Some("world"),
            copy(
                "A quiet glasshouse of neon ferns and slow rain, built for late-night conversations.",
                "ネオンのシダと静かな雨の温室。夜更かしの会話のために作られました。",
                "安静的霓虹蕨类温室，适合深夜聊天。",
            ),
            &["Social", "World"],
            None,
            "Inventory\\Worlds\\Neon Conservatory",
            false,
            true,
        ),
        demo_item(
            None,
            "Group Photo Camera",
            "U-yoshi1123-",
            "Yoshi",
            "R-01a2c8f0-1b2c-4f6e-8a71-5e1c3d2b4a61",
            "object",
            None,
            copy(
                "A camera that arranges everyone in frame and uploads the result to Misskey.",
                "全員をフレームに収めて Misskey にアップロードするカメラ。",
                "把所有人排进画面并上传到 Misskey 的相机。",
            ),
            &["Tool", "Camera"],
            Some("resdb:///6b905625c55d8656b0f8bb9b2d9a55a6111a7f8fc1bcf59351425d4cd7cb220f.brson"),
            "Inventory\\Yoshi\\Tools",
            true,
            false,
        ),
        demo_item(
            None,
            "Photogrammetry offering box",
            "U-1nPBv5krLt2",
            "Nyaaot",
            "R-01a19ca2-c9b9-713d-8271-4c3944654902",
            "object",
            None,
            copy(
                "A photogrammetry scan of a small offering box, useful for shrine and market builds.",
                "小さな賽銭箱のフォトグラメトリスキャン。神社や市場の建築に。",
                "一个小型供奉箱的摄影测量扫描，适合神社或市场场景。",
            ),
            &["Asset", "3D model"],
            Some("resdb:///1eb2188fd66712d356acf7e56142c0f8a1750505b37c59afba3f81ab771df502.brson"),
            "Inventory\\Nyaaot\\Props",
            false,
            true,
        ),
    ];
    for item in &mut items {
        item.finalize_category();
    }
    items
}

#[allow(clippy::too_many_arguments)]
fn demo_item(
    item_id: Option<&str>,
    title: &str,
    owner_id: &str,
    owner_name: &str,
    record_id: &str,
    record_type: &str,
    object_type: Option<&str>,
    description: String,
    tags: &[&str],
    asset_uri: Option<&str>,
    path: &str,
    source_unipocket: bool,
    source_resdex: bool,
) -> DiscoverItem {
    DiscoverItem {
        item_id: item_id.map(str::to_string),
        title: title.to_string(),
        owner_id: owner_id.to_string(),
        owner_name: owner_name.to_string(),
        record_id: Some(record_id.to_string()),
        record_type: record_type.to_string(),
        object_type: object_type.map(str::to_string),
        description,
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        // Demo items stay fully local: thumbnails would otherwise kick off
        // remote asset downloads when the discovery page opens.
        thumbnail: None,
        asset_uri: asset_uri.map(str::to_string),
        path: Some(path.to_string()),
        updated: None,
        category_hint: None,
        resolved_category: None,
        source_unipocket,
        source_resdex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_text_prefers_the_selected_language() {
        let text = Localized {
            en: "English".into(),
            ja: "日本語".into(),
            ko: "한국어".into(),
        };
        assert_eq!(text.pick(Language::En), "English");
        assert_eq!(text.pick(Language::Ja), "日本語");
        assert_eq!(text.pick(Language::Zh), "English");
    }

    #[test]
    fn duplicate_records_merge_sources_and_keep_editorial_copy() {
        let up = DiscoverItem {
            title: "Curated".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            description: "Description".into(),
            source_unipocket: true,
            ..Default::default()
        };
        let resdex = DiscoverItem {
            title: "Raw".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            source_resdex: true,
            asset_uri: Some("resdb:///x.brson".into()),
            ..Default::default()
        };
        let merged = merge_sources(vec![up], vec![resdex]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].title, "Curated");
        assert!(merged[0].source_unipocket);
        assert!(merged[0].source_resdex);
        assert_eq!(merged[0].asset_uri.as_deref(), Some("resdb:///x.brson"));
    }

    #[test]
    fn push_capped_rejects_overflow_without_touching_the_buffer() {
        let mut body = vec![1, 2, 3];
        assert!(push_capped(&mut body, &[4, 5], 4).is_err());
        assert_eq!(body, vec![1, 2, 3]);
        push_capped(&mut body, &[4], 4).unwrap();
        assert_eq!(body, vec![1, 2, 3, 4]);
        assert!(push_capped(&mut body, &[5], 4).is_err());
        assert_eq!(body, vec![1, 2, 3, 4]);
    }

    fn keyed_item(owner_id: &str, record_id: &str) -> DiscoverItem {
        DiscoverItem {
            owner_id: owner_id.into(),
            record_id: Some(record_id.into()),
            ..Default::default()
        }
    }

    #[test]
    fn matches_key_agrees_with_key_for_every_identifier_kind() {
        let record = DiscoverItem {
            item_id: Some("up-id".into()),
            title: "Title".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            ..Default::default()
        };
        assert_eq!(record.key(), "U-1/R-1");
        assert!(record.matches_key("U-1/R-1"));
        for other in ["U-1/R-2", "U-2/R-1", "U-1:Title", "up:up-id", "U-1/R-1/x"] {
            assert!(!record.matches_key(other), "{other:?}");
        }

        let item = DiscoverItem {
            item_id: Some("item-1".into()),
            title: "Title".into(),
            owner_id: "U-1".into(),
            record_id: None,
            ..Default::default()
        };
        assert_eq!(item.key(), "up:item-1");
        assert!(item.matches_key("up:item-1"));
        for other in ["up:item-2", "item-1", "U-1:Title"] {
            assert!(!item.matches_key(other), "{other:?}");
        }

        let title_only = DiscoverItem {
            item_id: None,
            title: "Shared Title".into(),
            owner_id: "U-1".into(),
            record_id: None,
            ..Default::default()
        };
        assert_eq!(title_only.key(), "U-1:Shared Title");
        assert!(title_only.matches_key("U-1:Shared Title"));
        for other in ["U-2:Shared Title", "U-1:Other", "up:item-1"] {
            assert!(!title_only.matches_key(other), "{other:?}");
        }
    }

    #[test]
    fn merge_sources_preserves_interleaving_order_and_first_precedence() {
        let unipocket = vec![
            DiscoverItem {
                title: "First".into(),
                description: "Curated".into(),
                owner_id: "U-1".into(),
                record_id: Some("R-1".into()),
                source_unipocket: true,
                ..Default::default()
            },
            DiscoverItem {
                title: "Second".into(),
                owner_id: "U-2".into(),
                record_id: Some("R-2".into()),
                source_unipocket: true,
                ..Default::default()
            },
        ];
        let resdex = vec![
            DiscoverItem {
                title: "Duplicate".into(),
                description: "Raw".into(),
                owner_id: "U-1".into(),
                record_id: Some("R-1".into()),
                asset_uri: Some("resdb:///first.brson".into()),
                source_resdex: true,
                ..Default::default()
            },
            DiscoverItem {
                title: "Third".into(),
                owner_id: "U-3".into(),
                record_id: Some("R-3".into()),
                source_resdex: true,
                ..Default::default()
            },
        ];
        let merged = merge_sources(unipocket, resdex);
        let titles: Vec<&str> = merged.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["First", "Second", "Third"]);
        assert_eq!(merged[0].description, "Curated");
        assert!(merged[0].source_unipocket);
        assert!(merged[0].source_resdex);
        assert_eq!(merged[0].asset_uri.as_deref(), Some("resdb:///first.brson"));
        assert!(!merged[1].source_resdex);
        assert!(merged[2].source_resdex);
    }

    #[test]
    fn collect_resdex_filter_results_stops_at_limit_before_late_errors() {
        let results = vec![
            Ok(vec![keyed_item("U-1", "R-1"), keyed_item("U-2", "R-2")]),
            Err("late failure".into()),
        ];
        let items = collect_resdex_filter_results(results, 2).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].key(), "U-1/R-1");
        assert_eq!(items[1].key(), "U-2/R-2");
    }

    #[test]
    fn collect_resdex_filter_results_keeps_successful_filters_when_one_fails() {
        let results = vec![
            Ok(vec![keyed_item("U-1", "R-1")]),
            Err("late failure".into()),
            Ok(vec![keyed_item("U-2", "R-2")]),
        ];
        let items = collect_resdex_filter_results(results, 2).unwrap();
        let keys: Vec<String> = items.iter().map(DiscoverItem::key).collect();
        assert_eq!(keys, ["U-1/R-1", "U-2/R-2"]);
    }

    #[test]
    fn collect_resdex_filter_results_reports_an_error_after_an_empty_result() {
        let results = vec![Ok(Vec::new()), Err("boom".into())];
        assert_eq!(
            collect_resdex_filter_results(results, 2).unwrap_err(),
            "boom"
        );
    }

    #[test]
    fn collect_resdex_filter_results_dedupes_across_filters() {
        let results = vec![
            Ok(vec![keyed_item("U-1", "R-1")]),
            Ok(vec![keyed_item("U-1", "R-1"), keyed_item("U-2", "R-2")]),
        ];
        let items = collect_resdex_filter_results(results, 10).unwrap();
        let keys: Vec<String> = items.iter().map(DiscoverItem::key).collect();
        assert_eq!(keys, ["U-1/R-1", "U-2/R-2"]);
    }

    #[test]
    fn resdex_category_filters_cover_the_categories() {
        assert_eq!(DiscoverCategory::All.resdex_filters(), &[""]);
        assert_eq!(
            DiscoverCategory::Avatars.resdex_filters(),
            &["category:avatar"]
        );
        assert_eq!(
            DiscoverCategory::Visuals.resdex_filters(),
            &["category:texture", "category:video", "category:photo"]
        );
        assert_eq!(DiscoverCategory::Other.resdex_filters().len(), 1);
        assert!(DiscoverCategory::Other.resdex_filters()[0].contains("category:!avatar"));
        assert_eq!(
            combine_resdex_query("lens flare", "category:avatar"),
            "lens flare category:avatar"
        );
        assert_eq!(
            combine_resdex_query("", "category:avatar"),
            "category:avatar"
        );
        assert_eq!(combine_resdex_query("lens flare", ""), "lens flare");
    }

    #[test]
    fn resdex_items_use_absolute_thumbnails_and_skip_folders() {
        let search: ResdexSearch = serde_json::from_str(
            r#"{
                "total_results": 2,
                "total_pages": 1,
                "results": [
                    {
                        "id": "R-1",
                        "name": "Thing",
                        "owner_id": "U-1",
                        "owner_name": "Owner",
                        "record_type": "object",
                        "path": ["Inventory", "Stuff"],
                        "asset_uri": "resdb:///abc.brson",
                        "thumbnail_uri": "https://assets.resonite.com/abc",
                        "category": "avatar",
                        "rank_score": 5,
                        "created_at": 1,
                        "modified_at": null
                    },
                    {
                        "id": "R-2",
                        "name": "Folder",
                        "owner_id": "U-1",
                        "owner_name": "Owner",
                        "record_type": "directory",
                        "path": ["Inventory"],
                        "asset_uri": null,
                        "thumbnail_uri": null,
                        "category": "unknown",
                        "rank_score": 1,
                        "created_at": 1,
                        "modified_at": null
                    }
                ],
                "processing_time": 0.1
            }"#,
        )
        .unwrap();
        let items: Vec<DiscoverItem> = search
            .results
            .into_iter()
            .filter_map(normalize_resdex)
            .collect();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(
            item.thumbnail.as_deref(),
            Some("https://assets.resonite.com/abc")
        );
        assert_eq!(item.path.as_deref(), Some("Inventory\\Stuff"));
        assert_eq!(item.category(), DiscoverCategory::Avatars);
        assert_eq!(item.record_uri().as_deref(), Some("resrec:///U-1/R-1"));
        assert!(item.source_resdex);
    }

    #[test]
    fn resdex_categories_map_to_discovery_sections() {
        assert_eq!(
            resdex_category_hint("avatar"),
            Some(DiscoverCategory::Avatars)
        );
        assert_eq!(
            resdex_category_hint("model"),
            Some(DiscoverCategory::Models)
        );
        assert_eq!(
            resdex_category_hint("world"),
            Some(DiscoverCategory::Worlds)
        );
        assert_eq!(
            resdex_category_hint("texture"),
            Some(DiscoverCategory::Visuals)
        );
        assert_eq!(
            resdex_category_hint("photo"),
            Some(DiscoverCategory::Visuals)
        );
        assert_eq!(resdex_category_hint("uix"), Some(DiscoverCategory::Other));
        assert_eq!(resdex_category_hint("unknown"), None);
    }

    #[test]
    fn categories_follow_record_and_object_types() {
        assert_eq!(
            detect_category("world", None, &[], "Somewhere"),
            DiscoverCategory::Worlds
        );
        assert_eq!(
            detect_category("object", Some("common_avatar"), &[], "Person"),
            DiscoverCategory::Avatars
        );
        assert_eq!(
            detect_category("object", Some("texture"), &[], "Wall"),
            DiscoverCategory::Visuals
        );
        assert_eq!(
            detect_category("object", None, &["Audio".into()], "Clip"),
            DiscoverCategory::Audio
        );
    }

    #[test]
    fn category_prefers_hint_over_resolved_cache_and_detection() {
        let item = DiscoverItem {
            title: "Avatar world".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            record_type: "world".into(),
            object_type: Some("common_avatar".into()),
            tags: vec!["audio".into()],
            category_hint: Some(DiscoverCategory::Other),
            resolved_category: Some(DiscoverCategory::Visuals),
            ..Default::default()
        };
        assert_eq!(item.category(), DiscoverCategory::Other);
    }

    #[test]
    fn finalized_unipocket_item_caches_detected_category() {
        let item = UpItem {
            id: "up-1".into(),
            title: Localized {
                en: "Dragon".into(),
                ..Default::default()
            },
            description: Localized::default(),
            tags: vec![UpTag {
                en: "avatar".into(),
                ..Default::default()
            }],
            object: UpObject {
                id: "R-1".into(),
                owner_id: "U-1".into(),
                owner_name: "Owner".into(),
                name: "Fallback".into(),
                path: "Inventory\\Things".into(),
                record_type: "object".into(),
                ..Default::default()
            },
            updated_at: "2026-01-01".into(),
        };
        let normalized = normalize_unipocket(item, Language::En).unwrap();
        assert_eq!(normalized.category_hint, None);
        assert_eq!(normalized.resolved_category, None);
        let expected = detect_category(
            &normalized.record_type,
            normalized.object_type.as_deref(),
            &normalized.tags,
            &normalized.title,
        );
        assert_eq!(expected, DiscoverCategory::Avatars);

        let merged = merge_sources(vec![normalized], Vec::new());
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].category_hint, None);
        assert_eq!(merged[0].resolved_category, Some(expected));
        assert_eq!(merged[0].category(), expected);
    }

    #[test]
    fn demo_items_cache_their_detected_categories() {
        for language in [Language::En, Language::Ja, Language::Zh] {
            for item in demo_items(language) {
                assert_eq!(item.category_hint, None);
                let expected = detect_category(
                    &item.record_type,
                    item.object_type.as_deref(),
                    &item.tags,
                    &item.title,
                );
                assert_eq!(item.resolved_category, Some(expected));
                assert_eq!(item.category(), expected);
            }
        }
    }

    #[test]
    fn merge_sources_recomputes_category_after_tags_are_combined() {
        let first = DiscoverItem {
            title: "Curated".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            record_type: "object".into(),
            source_unipocket: true,
            resolved_category: Some(DiscoverCategory::Other),
            ..Default::default()
        };
        assert_eq!(first.category(), DiscoverCategory::Other);
        let second = DiscoverItem {
            title: "Raw".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            record_type: "object".into(),
            tags: vec!["audio".into()],
            source_resdex: true,
            ..Default::default()
        };
        // The first item alone classifies as Other; the merged tags make it
        // Audio, so a pre-merge cached value must not survive.
        let merged = merge_sources(vec![first], vec![second]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].tags, vec!["audio".to_string()]);
        assert_eq!(merged[0].resolved_category, Some(DiscoverCategory::Audio));
        assert_eq!(merged[0].category(), DiscoverCategory::Audio);
    }

    #[test]
    fn unfinalized_items_fall_back_to_detection() {
        let item = DiscoverItem {
            title: "Rain".into(),
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            record_type: "object".into(),
            tags: vec!["sound".into()],
            ..Default::default()
        };
        assert_eq!(item.category_hint, None);
        assert_eq!(item.resolved_category, None);
        assert_eq!(item.category(), DiscoverCategory::Audio);
    }

    #[test]
    fn demo_items_have_no_remote_thumbnails() {
        for language in [Language::En, Language::Ja, Language::Zh] {
            let items = demo_items(language);
            assert!(!items.is_empty());
            assert!(
                items.iter().all(|item| item.thumbnail.is_none()),
                "demo items must not point at remote thumbnails"
            );
        }
    }
}
