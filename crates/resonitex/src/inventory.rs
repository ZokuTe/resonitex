//! Turning a local file into a Resonite inventory object.
//!
//! Resonite does not accept arbitrary files as spawnable inventory items: the
//! record's `assetUri` must point at a BRSON DataTree. The wrappers below are
//! verbatim Resonite object dumps (MIT-licensed, from Cyberia) with placeholders
//! for the source asset, file name, and image aspect ratio.

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read, Write};

use chrono::Utc;
use resonite_api::models::{DBAsset, Record, RecordVersion};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const BRSON_HEADER: &[u8; 9] = b"FrDT\0\0\0\0\x03";
const DATATREE_VERSION: &str = "2026.8.7.887";
const FILE_OBJECT_TEMPLATE: &str = include_str!("../assets/resonite/file-object.json");
const IMAGE_OBJECT_TEMPLATE: &str = include_str!("../assets/resonite/image-object.json");
pub const DELETE_CONFIRMATION: &str = "DELETE";
pub const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;
const FILE_THUMBNAIL_URI: &str =
    "resdb:///8ed80703e48c3d1556093927b67298f3d5e10315e9f782ec56fc49d6366f09b7.webp";

#[derive(Debug)]
pub struct PreparedAsset {
    pub data: Vec<u8>,
    pub hash: String,
    pub uri: String,
    pub bytes: u64,
}

impl PreparedAsset {
    fn new(data: Vec<u8>, filename: &str, mime_type: &str) -> Result<Self, String> {
        if data.is_empty() {
            return Err("The file is empty.".into());
        }
        let hash = hex::encode(Sha256::digest(&data));
        let extension = safe_extension(filename, mime_type);
        Ok(Self {
            bytes: data.len() as u64,
            uri: format!("resdb:///{hash}.{extension}"),
            hash,
            data,
        })
    }
}

/// Record plus the assets that must exist before the record can be saved.
#[derive(Debug)]
pub struct InventoryUpload {
    pub record: Record,
    pub assets: Vec<PreparedAsset>,
}

pub fn prepare_upload(
    owner_id: &str,
    machine_id: &str,
    parent_path: &str,
    filename: &str,
    mime_type: &str,
    data: Vec<u8>,
) -> Result<InventoryUpload, String> {
    if data.len() > MAX_UPLOAD_BYTES {
        return Err("Files larger than 25 MiB are not supported.".into());
    }
    let filename = clean_filename(filename)?;
    let source = PreparedAsset::new(data, &filename, mime_type)?;
    let (assets, asset_uri, thumbnail_uri, display_name, extra_tags) =
        if mime_type.starts_with("image/") {
            let wrapper = build_image_object_asset(&source, &filename)?;
            let asset_uri = wrapper.uri.clone();
            let thumbnail_uri = Some(source.uri.clone());
            let extra_tags = vec!["image".to_string(), format!("texture_asset:{}", source.uri)];
            (
                vec![source, wrapper],
                asset_uri,
                thumbnail_uri,
                file_stem(&filename),
                extra_tags,
            )
        } else {
            let wrapper = build_file_object_asset(&source, &filename)?;
            let asset_uri = wrapper.uri.clone();
            let thumbnail_uri = Some(FILE_THUMBNAIL_URI.to_string());
            let extra_tags = vec![
                "raw_file".to_string(),
                format!("raw_file_asset:{}", source.uri),
                format!("resonitex_file_size:{}", source.bytes),
                format!("resonitex_file_mime:{}", encode_tag(mime_type)),
            ];
            (
                vec![source, wrapper],
                asset_uri,
                thumbnail_uri,
                filename.clone(),
                extra_tags,
            )
        };

    let now = Utc::now();
    let tags = {
        let mut tags = vec![display_name.clone(), "inventory".into(), "resonitex".into()];
        tags.extend(extra_tags);
        tags
    };
    let record = Record {
        id: format!("R-{}", uuid::Uuid::new_v4()),
        owner_id: Some(owner_id.to_string()),
        owner_name: None,
        asset_uri: Some(asset_uri),
        thumbnail_uri,
        name: display_name,
        description: None,
        record_type: Some("object".into()),
        path: Some(parent_path.to_string()),
        tags,
        version: Some(RecordVersion {
            global_version: 0,
            local_version: 1,
            last_modifying_user_id: Some(owner_id.to_string()),
            last_modifying_machine_id: Some(machine_id.to_string()),
        }),
        asset_manifest: assets
            .iter()
            .map(|asset| DBAsset {
                hash: asset.hash.clone(),
                bytes: asset.bytes,
            })
            .collect(),
        is_public: false,
        is_for_patrons: false,
        is_listed: false,
        is_read_only: false,
        is_deleted: false,
        creation_time: Some(now),
        last_modification_time: Some(now),
        first_publish_time: None,
        visits: 0,
        rating: 0.0,
        random_order: 0,
    };
    Ok(InventoryUpload { record, assets })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordCategory {
    Visible,
    BrokenPath,
    MessageItem,
    Special,
    Deleted,
}

impl RecordCategory {
    pub(crate) fn sort_rank(self) -> u8 {
        match self {
            Self::BrokenPath => 0,
            Self::MessageItem => 1,
            Self::Special => 2,
            Self::Deleted => 3,
            Self::Visible => 4,
        }
    }
}

/// Chat attachments and voice clips are records tagged with both
/// `message_item` and a non-empty `message_id:<id>` tag. The same predicate
/// drives their category, detail warning and delete warning, so avatars or
/// other items that merely carry generic `voice`/`message` tags are not
/// misclassified.
pub(crate) fn is_message_item(record: &Record) -> bool {
    let has_marker = record.tags.iter().any(|tag| tag == "message_item");
    let has_id = record.tags.iter().any(|tag| {
        tag.strip_prefix("message_id:")
            .is_some_and(|id| !id.trim().is_empty())
    });
    has_marker && has_id
}

/// The `path` every record inside the folder `parent_path` named `name` has.
pub(crate) fn child_record_path(parent_path: &str, name: &str) -> String {
    if parent_path.is_empty() {
        name.to_string()
    } else {
        format!("{parent_path}\\{name}")
    }
}

/// Every folder path that can be reached from the personal Inventory root.
///
/// A folder is a `directory` record whose own `path` is reachable; its
/// `path\name` then becomes reachable too. Links are shown as folders in the
/// Inventory but never make a local path reachable.
pub(crate) fn reachable_folders(records: &[Record]) -> BTreeSet<String> {
    let mut reachable = BTreeSet::new();
    reachable.insert("Inventory".to_string());
    loop {
        let mut changed = false;
        for record in records {
            if !record.is_directory() || record.is_deleted || record.name.is_empty() {
                continue;
            }
            let Some(path) = record
                .path
                .as_deref()
                .filter(|path| !path.trim().is_empty())
            else {
                continue;
            };
            if !reachable.contains(path) {
                continue;
            }
            let child = child_record_path(path, &record.name);
            if reachable.insert(child) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    reachable
}

pub(crate) fn record_category(record: &Record, reachable: &BTreeSet<String>) -> RecordCategory {
    if record.is_deleted {
        return RecordCategory::Deleted;
    }
    if is_message_item(record) {
        return RecordCategory::MessageItem;
    }
    let Some(path) = record
        .path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
    else {
        return RecordCategory::Special;
    };
    if reachable.contains(path) {
        RecordCategory::Visible
    } else {
        RecordCategory::BrokenPath
    }
}

/// Deletion order for several selected records: every record below selected
/// folders (and selected descendants) is included once, deepest paths first so
/// children are removed before their folder.
pub(crate) fn delete_order_many(records: &[Record], ids: &[String]) -> Vec<String> {
    let mut selected = BTreeSet::new();
    for id in ids {
        for record_id in delete_order(records, id) {
            selected.insert(record_id);
        }
    }
    let depths: HashMap<&str, usize> = records
        .iter()
        .map(|record| {
            (
                record.id.as_str(),
                record
                    .path
                    .as_deref()
                    .map_or(0, |path| path.matches('\\').count()),
            )
        })
        .collect();
    let mut ordered: Vec<String> = selected.into_iter().collect();
    ordered.sort_by(|a, b| {
        let depth_a = depths.get(a.as_str()).copied().unwrap_or(0);
        let depth_b = depths.get(b.as_str()).copied().unwrap_or(0);
        depth_b.cmp(&depth_a).then_with(|| a.cmp(b))
    });
    ordered
}

/// The directory records that must exist before `target_path` becomes
/// reachable, shallowest first. Paths outside `Inventory`, paths with names
/// that cannot be used as folder records verbatim, and paths already reachable
/// return an empty list.
pub(crate) fn missing_ancestors(records: &[Record], target_path: &str) -> Vec<(String, String)> {
    let reachable = reachable_folders(records);
    missing_ancestors_from(records, &reachable, target_path)
}

pub(crate) fn missing_ancestors_from(
    records: &[Record],
    reachable: &BTreeSet<String>,
    target_path: &str,
) -> Vec<(String, String)> {
    let segments: Vec<&str> = target_path.split('\\').collect();
    if segments.first().copied() != Some("Inventory")
        || segments.len() < 2
        || segments.iter().any(|segment| segment.is_empty())
    {
        return Vec::new();
    }
    // `new_directory` trims and validates names. A segment that would be
    // normalized differently cannot recreate the broken path verbatim.
    if segments[1..]
        .iter()
        .any(|segment| !matches!(clean_filename(segment), Ok(clean) if clean == *segment))
    {
        return Vec::new();
    }
    let existing: BTreeSet<(String, String)> = records
        .iter()
        .filter(|record| record.is_directory() && !record.is_deleted && !record.name.is_empty())
        .filter_map(|record| {
            record
                .path
                .as_deref()
                .map(|path| (path.to_string(), record.name.clone()))
        })
        .collect();
    let mut current = "Inventory".to_string();
    let mut missing = Vec::new();
    for segment in &segments[1..] {
        let candidate = child_record_path(&current, segment);
        let already_exists = reachable.contains(&candidate)
            || existing.contains(&(current.clone(), (*segment).to_string()));
        if !already_exists {
            missing.push((current.clone(), (*segment).to_string()));
        }
        current = candidate;
    }
    missing
}

/// Record ids to delete when removing `id`: every record below a directory
/// (deepest first) and then the record itself. Links and items delete alone.
pub(crate) fn delete_order(records: &[Record], id: &str) -> Vec<String> {
    let Some(target) = records.iter().find(|record| record.id == id) else {
        return vec![id.to_string()];
    };
    if !target.is_directory() {
        return vec![id.to_string()];
    }
    // A pathless or nameless directory has no well-defined child prefix;
    // treating one as a root could match unrelated records.
    let Some(parent) = target
        .path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
    else {
        return vec![id.to_string()];
    };
    if target.name.trim().is_empty() {
        return vec![id.to_string()];
    }
    let prefix = child_record_path(parent, &target.name);
    let nested_prefix = format!("{prefix}\\");
    let mut children: Vec<&Record> = records
        .iter()
        .filter(|record| {
            record.id != target.id
                && record
                    .path
                    .as_deref()
                    .is_some_and(|path| path == prefix || path.starts_with(&nested_prefix))
        })
        .collect();
    children.sort_by(|a, b| {
        let depth_a = a
            .path
            .as_deref()
            .map_or(0, |path| path.matches('\\').count());
        let depth_b = b
            .path
            .as_deref()
            .map_or(0, |path| path.matches('\\').count());
        depth_b.cmp(&depth_a).then_with(|| a.id.cmp(&b.id))
    });
    let mut ids: Vec<String> = children
        .into_iter()
        .map(|record| record.id.clone())
        .collect();
    ids.push(target.id.clone());
    ids
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageMediaKind {
    Image,
    File,
    Voice,
}

/// Build the record and assets for an image, file or voice message. Unlike an
/// inventory upload, the record has no path and carries `message_item` /
/// `message_id` tags so Resonite and other clients treat it as an attachment.
pub fn prepare_message_media(
    owner_id: &str,
    machine_id: &str,
    message_id: &str,
    filename: &str,
    mime_type: &str,
    data: Vec<u8>,
    duration_ms: Option<u64>,
) -> Result<(InventoryUpload, MessageMediaKind), String> {
    let filename = clean_filename(filename)?;
    let source = PreparedAsset::new(data, &filename, mime_type)?;
    let kind = if mime_type.starts_with("audio/") && duration_ms.is_some() {
        MessageMediaKind::Voice
    } else if mime_type.starts_with("image/") {
        MessageMediaKind::Image
    } else {
        MessageMediaKind::File
    };

    let (assets, asset_uri, thumbnail_uri, display_name, mut tags, record_type) = match kind {
        MessageMediaKind::Image => {
            let wrapper = build_image_object_asset(&source, &filename)?;
            let asset_uri = wrapper.uri.clone();
            let thumbnail_uri = Some(source.uri.clone());
            let extra_tags = vec!["image".to_string(), format!("texture_asset:{}", source.uri)];
            (
                vec![source, wrapper],
                asset_uri,
                thumbnail_uri,
                file_stem(&filename),
                extra_tags,
                "object",
            )
        }
        MessageMediaKind::File => {
            let wrapper = build_file_object_asset(&source, &filename)?;
            let asset_uri = wrapper.uri.clone();
            let thumbnail_uri = Some(FILE_THUMBNAIL_URI.to_string());
            let extra_tags = vec![
                "document".to_string(),
                "raw_file".to_string(),
                format!("raw_file_asset:{}", source.uri),
                format!("resonitex_file_size:{}", source.bytes),
                format!("resonitex_file_mime:{}", encode_tag(mime_type)),
            ];
            (
                vec![source, wrapper],
                asset_uri,
                thumbnail_uri,
                filename.clone(),
                extra_tags,
                "object",
            )
        }
        MessageMediaKind::Voice => {
            let asset_uri = source.uri.clone();
            let mut tags = vec!["voice".to_string(), "message".to_string()];
            if let Some(duration) = duration_ms {
                tags.push(format!("resonitex_voice_duration_ms:{duration}"));
            }
            (
                vec![source],
                asset_uri,
                None,
                "Voice Message".to_string(),
                tags,
                "audio",
            )
        }
    };
    tags.splice(
        0..0,
        [
            display_name.clone(),
            "message_item".to_string(),
            format!("message_id:{message_id}"),
            "resonitex".to_string(),
        ],
    );

    let now = Utc::now();
    let record = Record {
        id: format!("R-{}", uuid::Uuid::new_v4()),
        owner_id: Some(owner_id.to_string()),
        owner_name: None,
        asset_uri: Some(asset_uri),
        thumbnail_uri,
        name: display_name,
        description: None,
        record_type: Some(record_type.to_string()),
        path: None,
        tags,
        version: Some(RecordVersion {
            global_version: 0,
            local_version: 1,
            last_modifying_user_id: Some(owner_id.to_string()),
            last_modifying_machine_id: Some(machine_id.to_string()),
        }),
        asset_manifest: assets
            .iter()
            .map(|asset| DBAsset {
                hash: asset.hash.clone(),
                bytes: asset.bytes,
            })
            .collect(),
        is_public: false,
        is_for_patrons: false,
        is_listed: false,
        is_read_only: false,
        is_deleted: false,
        creation_time: Some(now),
        last_modification_time: Some(now),
        first_publish_time: None,
        visits: 0,
        rating: 0.0,
        random_order: 0,
    };
    Ok((InventoryUpload { record, assets }, kind))
}

pub fn new_directory(owner_id: &str, parent_path: &str, name: &str) -> Result<Record, String> {
    let name = clean_filename(name)?;
    let now = Utc::now();
    Ok(Record {
        id: format!("R-{}", uuid::Uuid::new_v4()),
        owner_id: Some(owner_id.to_string()),
        owner_name: None,
        asset_uri: None,
        thumbnail_uri: None,
        name,
        description: None,
        record_type: Some("directory".into()),
        path: Some(parent_path.to_string()),
        tags: Vec::new(),
        version: Some(RecordVersion {
            global_version: 0,
            local_version: 1,
            last_modifying_user_id: Some(owner_id.to_string()),
            last_modifying_machine_id: None,
        }),
        asset_manifest: Vec::new(),
        is_public: false,
        is_for_patrons: false,
        is_listed: false,
        is_read_only: false,
        is_deleted: false,
        creation_time: Some(now),
        last_modification_time: Some(now),
        first_publish_time: None,
        visits: 0,
        rating: 0.0,
        random_order: 0,
    })
}

pub fn new_link(
    owner_id: &str,
    parent_path: &str,
    name: &str,
    uri: &str,
) -> Result<Record, String> {
    let name = clean_filename(name)?;
    if !uri.starts_with("resrec:///") {
        return Err("Only resrec inventory links can be saved.".into());
    }
    let now = Utc::now();
    Ok(Record {
        id: format!("R-{}", uuid::Uuid::new_v4()),
        owner_id: Some(owner_id.to_string()),
        owner_name: None,
        asset_uri: Some(uri.to_string()),
        thumbnail_uri: None,
        name,
        description: None,
        record_type: Some("link".into()),
        path: Some(parent_path.to_string()),
        tags: vec!["resonitex".into(), "link".into()],
        version: Some(RecordVersion {
            global_version: 0,
            local_version: 1,
            last_modifying_user_id: Some(owner_id.to_string()),
            last_modifying_machine_id: None,
        }),
        asset_manifest: Vec::new(),
        is_public: false,
        is_for_patrons: false,
        is_listed: false,
        is_read_only: false,
        is_deleted: false,
        creation_time: Some(now),
        last_modification_time: Some(now),
        first_publish_time: None,
        visits: 0,
        rating: 0.0,
        random_order: 0,
    })
}

pub fn mime_for(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "txt" => "text/plain",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn clean_filename(filename: &str) -> Result<String, String> {
    let filename = filename.trim();
    if filename.is_empty() || filename.chars().count() > 255 {
        return Err("Invalid file name.".into());
    }
    if filename
        .chars()
        .any(|c| c.is_control() || c == '/' || c == '\\')
        || matches!(filename, "." | "..")
    {
        return Err("Invalid file name.".into());
    }
    Ok(filename.to_string())
}

fn safe_extension(filename: &str, mime_type: &str) -> String {
    let from_name = filename.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    let clean: String = from_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(16)
        .collect::<String>()
        .to_ascii_lowercase();
    if !clean.is_empty() {
        return clean;
    }
    match mime_type {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "audio/ogg" => "ogg",
        "audio/webm" => "webm",
        "audio/mpeg" => "mp3",
        "application/pdf" => "pdf",
        _ => "bin",
    }
    .to_string()
}

fn file_stem(filename: &str) -> String {
    match filename.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => filename.to_string(),
    }
}

fn encode_tag(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn build_image_object_asset(
    source: &PreparedAsset,
    filename: &str,
) -> Result<PreparedAsset, String> {
    let (width, height) = image_dimensions(&source.data).unwrap_or((1, 1));
    let ratio = f64::from(height.max(1)) / f64::from(width.max(1));
    let (size_x, size_y) = if ratio > 1.0 {
        (ratio, 1.0)
    } else {
        (1.0, ratio)
    };
    let stem = file_stem(filename);
    let wrapper = render_object_template(
        IMAGE_OBJECT_TEMPLATE,
        &[
            ("__ASSET_URI__", json!(source.uri)),
            ("__FILENAME__", json!(stem)),
            ("__RATIO_X__", json!(size_x)),
            ("__RATIO_Y__", json!(size_y)),
        ],
    )?;
    PreparedAsset::new(
        encode_brson_datatree(wrapper)?,
        &format!("{stem}.brson"),
        "application/octet-stream",
    )
}

fn build_file_object_asset(
    source: &PreparedAsset,
    filename: &str,
) -> Result<PreparedAsset, String> {
    let stem = file_stem(filename);
    let extension_label = filename
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_uppercase())
        .unwrap_or_default();
    let wrapper = render_object_template(
        FILE_OBJECT_TEMPLATE,
        &[
            ("__ASSET_URI__", json!(source.uri)),
            ("__FILE_STEM__", json!(stem)),
            ("__FILE_EXT_UPPER__", json!(extension_label)),
            ("__FILENAME__", json!(filename)),
        ],
    )?;
    PreparedAsset::new(
        encode_brson_datatree(wrapper)?,
        &format!("{stem}.brson"),
        "application/octet-stream",
    )
}

fn substitute_template(
    value: &mut Value,
    subs: &[(&str, Value)],
    named: &mut HashMap<String, String>,
) {
    match value {
        Value::String(text) => {
            if text == "__UUID__" {
                *text = uuid::Uuid::new_v4().to_string();
                return;
            }
            let variable = text
                .strip_prefix("__VAR_")
                .and_then(|rest| rest.strip_suffix("__"))
                .map(str::to_string);
            if let Some(variable) = variable {
                *text = named
                    .entry(variable)
                    .or_insert_with(|| uuid::Uuid::new_v4().to_string())
                    .clone();
                return;
            }
            let mut replacement = None;
            for (placeholder, substitution) in subs {
                match substitution {
                    Value::String(with) => {
                        if text.contains(placeholder) {
                            *text = text.replace(placeholder, with);
                        }
                    }
                    other if text == placeholder => {
                        replacement = Some(other.clone());
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(replacement) = replacement {
                *value = replacement;
            }
        }
        Value::Array(items) => {
            for item in items {
                substitute_template(item, subs, named);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                substitute_template(item, subs, named);
            }
        }
        _ => {}
    }
}

fn render_object_template(template: &str, subs: &[(&str, Value)]) -> Result<Value, String> {
    let mut value: Value = serde_json::from_str(template).map_err(|error| error.to_string())?;
    substitute_template(&mut value, subs, &mut HashMap::new());
    Ok(value)
}

fn canonical_component_type(name: &str) -> String {
    if name.starts_with('[') {
        return name.to_string();
    }
    if let Some((base, generic)) = name.split_once("`1[[") {
        if let Some(argument) = generic
            .strip_suffix("]]")
            .and_then(|value| value.split(',').next())
        {
            return format!("[FrooxEngine]{base}<[FrooxEngine]{argument}>");
        }
    }
    format!("[FrooxEngine]{name}")
}

fn index_component_types(value: &mut Value, types: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                index_component_types(item, types);
            }
        }
        Value::Object(map) => {
            if map.contains_key("Data") {
                if let Some(Value::String(name)) = map.get("Type") {
                    if name.starts_with("FrooxEngine.") || name.starts_with("[FrooxEngine]") {
                        let canonical = canonical_component_type(name);
                        let index = types
                            .iter()
                            .position(|existing| existing == &canonical)
                            .unwrap_or_else(|| {
                                types.push(canonical);
                                types.len() - 1
                            });
                        map.insert("Type".into(), json!(index));
                    }
                }
            }
            for child in map.values_mut() {
                index_component_types(child, types);
            }
        }
        _ => {}
    }
}

fn normalize_component_indexes(value: &mut bson::Bson) -> Result<(), String> {
    match value {
        bson::Bson::Array(items) => {
            for item in items {
                normalize_component_indexes(item)?;
            }
        }
        bson::Bson::Document(document) => {
            if let Some(component_type) = document.get_mut("Type") {
                if let bson::Bson::Int64(index) = component_type {
                    *component_type = bson::Bson::Int32(
                        i32::try_from(*index).map_err(|_| "BRSON component type index overflow")?,
                    );
                }
            }
            for (_, child) in document.iter_mut() {
                normalize_component_indexes(child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn brson_feature_flags() -> bson::Document {
    let mut flags = bson::Document::new();
    for name in [
        "ColorManagement",
        "ResetGUID",
        "ProtoFlux",
        "TEXTURE_QUALITY",
        "TypeManagement",
        "ALIGNER_FILTERING",
        "PhotonDust",
        "Awwdio",
        "NetCore",
        "RESONITE_LINK",
    ] {
        flags.insert(name, bson::Bson::Int64(0));
    }
    flags
}

/// Media embedded inside a Resonite object wrapper.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BrsonMedia {
    /// The source texture referenced by a wrapped image object.
    pub image_uri: Option<String>,
    /// The source file referenced by a wrapped generic-file object.
    pub file_uri: Option<String>,
}

/// Decode a BRSON DataTree and pull out the wrapped image or file source.
///
/// Resonite stores inventory items as a compressed BSON object tree. Image and
/// file wrappers point at their real asset through a `StaticTexture2D` or
/// `StaticBinary` component's `URL.Data` field; inspecting that field is the
/// only reliable way to know whether an arbitrary item is a wrapped image.
pub(crate) fn inspect_brson(data: &[u8]) -> Result<BrsonMedia, String> {
    const HEADER_LEN: usize = 9;
    const MAX_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
    if data.len() <= HEADER_LEN || !data.starts_with(b"FrDT") {
        return Err("Invalid BRSON header".into());
    }
    let mut decompressed = Vec::new();
    brotli::Decompressor::new(&data[HEADER_LEN..], 4096)
        .take(MAX_DECOMPRESSED_BYTES + 1)
        .read_to_end(&mut decompressed)
        .map_err(|error| format!("BRSON decompression failed: {error}"))?;
    if decompressed.len() as u64 > MAX_DECOMPRESSED_BYTES {
        return Err("BRSON payload is too large".into());
    }
    let document = bson::Document::from_reader(Cursor::new(&decompressed))
        .map_err(|error| format!("BRSON decode failed: {error}"))?;
    let types: Vec<String> = document
        .get("Types")
        .and_then(|value| match value {
            bson::Bson::Array(items) => Some(
                items
                    .iter()
                    .filter_map(|item| match item {
                        bson::Bson::String(name) => Some(name.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let mut media = BrsonMedia::default();
    if let Some(object) = document.get("Object") {
        inspect_brson_node(object, &types, &mut media);
    }
    Ok(media)
}

fn inspect_brson_node(value: &bson::Bson, types: &[String], media: &mut BrsonMedia) {
    match value {
        bson::Bson::Document(document) => {
            if let (Some(component_type), Some(component_data)) =
                (document.get("Type"), document.get("Data"))
            {
                let type_name = match component_type {
                    bson::Bson::String(name) => Some(name.as_str()),
                    bson::Bson::Int32(index) => usize::try_from(*index)
                        .ok()
                        .and_then(|index| types.get(index))
                        .map(String::as_str),
                    bson::Bson::Int64(index) => usize::try_from(*index)
                        .ok()
                        .and_then(|index| types.get(index))
                        .map(String::as_str),
                    _ => None,
                };
                if let Some(type_name) = type_name {
                    let lower = type_name.to_ascii_lowercase();
                    if media.image_uri.is_none() && lower.contains("statictexture2d") {
                        media.image_uri = component_url_data(component_data);
                    } else if media.file_uri.is_none() && lower.contains("staticbinary") {
                        media.file_uri = component_url_data(component_data);
                    }
                }
            }
            for (_, child) in document.iter() {
                inspect_brson_node(child, types, media);
            }
        }
        bson::Bson::Array(items) => {
            for item in items {
                inspect_brson_node(item, types, media);
            }
        }
        _ => {}
    }
}

fn component_url_data(value: &bson::Bson) -> Option<String> {
    let bson::Bson::Document(data) = value else {
        return None;
    };
    let bson::Bson::Document(url) = data.get("URL")? else {
        return None;
    };
    let bson::Bson::String(raw) = url.get("Data")? else {
        return None;
    };
    let uri = raw.trim().strip_prefix('@').unwrap_or(raw.trim()).trim();
    (uri.starts_with("resdb://") || uri.starts_with("https://") || uri.starts_with("http://"))
        .then(|| uri.to_string())
}

fn encode_brson_datatree(mut rendered: Value) -> Result<Vec<u8>, String> {
    let mut types = Vec::new();
    index_component_types(&mut rendered["Object"], &mut types);

    let mut type_versions = bson::Document::new();
    if let Some(versions) = rendered["TypeVersions"].as_object() {
        for (name, version) in versions {
            let version = version
                .as_i64()
                .ok_or_else(|| format!("Invalid DataTree type version for {name}"))?;
            type_versions.insert(
                canonical_component_type(name),
                bson::Bson::Int32(
                    i32::try_from(version).map_err(|_| "DataTree type version overflow")?,
                ),
            );
        }
    }

    let mut object = bson::serialize_to_bson(&rendered["Object"])
        .map_err(|error| format!("BRSON object encoding failed: {error}"))?;
    normalize_component_indexes(&mut object)?;
    let mut root = bson::Document::new();
    root.insert("VersionNumber", DATATREE_VERSION);
    root.insert("FeatureFlags", brson_feature_flags());
    root.insert("Types", types);
    root.insert("TypeVersions", type_versions);
    root.insert("Object", object);
    let bson = root
        .to_vec()
        .map_err(|error| format!("BRSON serialization failed: {error}"))?;

    let mut output = BRSON_HEADER.to_vec();
    {
        let mut compressor = brotli::CompressorWriter::new(&mut output, 4096, 6, 22);
        compressor
            .write_all(&bson)
            .and_then(|_| compressor.flush())
            .map_err(|error| format!("BRSON compression failed: {error}"))?;
    }
    Ok(output)
}

pub(crate) fn image_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    fn be_u16(data: &[u8], at: usize) -> Option<u32> {
        Some(u32::from(u16::from_be_bytes([
            *data.get(at)?,
            *data.get(at + 1)?,
        ])))
    }
    fn le_u16(data: &[u8], at: usize) -> Option<u32> {
        Some(u32::from(u16::from_le_bytes([
            *data.get(at)?,
            *data.get(at + 1)?,
        ])))
    }

    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let width = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        let height = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
        return (width > 0 && height > 0).then_some((width, height));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return Some((le_u16(data, 6)?, le_u16(data, 8)?));
    }
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(&b"WEBP"[..]) {
        return match data.get(12..16)? {
            b"VP8X" => {
                let width = 1
                    + u32::from(*data.get(24)?)
                    + (u32::from(*data.get(25)?) << 8)
                    + (u32::from(*data.get(26)?) << 16);
                let height = 1
                    + u32::from(*data.get(27)?)
                    + (u32::from(*data.get(28)?) << 8)
                    + (u32::from(*data.get(29)?) << 16);
                Some((width, height))
            }
            b"VP8 " if data.get(23..26) == Some(&[0x9d, 0x01, 0x2a][..]) => {
                Some((le_u16(data, 26)? & 0x3fff, le_u16(data, 28)? & 0x3fff))
            }
            _ => None,
        };
    }
    if data.starts_with(&[0xff, 0xd8]) {
        let mut cursor = 2;
        while cursor + 9 <= data.len() {
            if data[cursor] != 0xff {
                return None;
            }
            let marker = data[cursor + 1];
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return Some((be_u16(data, cursor + 7)?, be_u16(data, cursor + 5)?));
            }
            cursor += 2 + be_u16(data, cursor + 2)? as usize;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_upload_has_a_wrapper_and_source_manifest() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
        let upload = prepare_upload(
            "U-me",
            "machine",
            "Inventory\\Screenshots",
            "shot.png",
            "image/png",
            png.to_vec(),
        )
        .expect("upload");
        assert_eq!(upload.assets.len(), 2);
        assert_eq!(upload.assets[0].data, png.to_vec());
        assert!(upload.assets[1].data.starts_with(b"FrDT"));
        assert_eq!(
            upload.record.thumbnail_uri,
            Some(upload.assets[0].uri.clone())
        );
        assert_eq!(upload.record.asset_uri, Some(upload.assets[1].uri.clone()));
        assert!(upload.record.thumbnail_uri.is_some());
        assert!(
            upload
                .record
                .tags
                .iter()
                .any(|tag| tag.starts_with("texture_asset:resdb:///"))
        );
        assert_eq!(upload.record.asset_manifest.len(), 2);
        assert_eq!(
            upload.record.path.as_deref(),
            Some("Inventory\\Screenshots")
        );
    }

    #[test]
    fn inspect_brson_unwraps_image_and_file_sources() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
        let upload = prepare_upload(
            "U-me",
            "machine",
            "Inventory",
            "shot.png",
            "image/png",
            png.to_vec(),
        )
        .expect("image upload");
        let media = inspect_brson(&upload.assets[1].data).expect("inspect image wrapper");
        assert_eq!(media.image_uri, Some(upload.assets[0].uri.clone()));
        assert_eq!(media.file_uri, None);

        let upload = prepare_upload(
            "U-me",
            "machine",
            "Inventory",
            "notes.txt",
            "text/plain",
            b"hello".to_vec(),
        )
        .expect("file upload");
        let media = inspect_brson(&upload.assets[1].data).expect("inspect file wrapper");
        assert_eq!(media.image_uri, None);
        assert_eq!(media.file_uri, Some(upload.assets[0].uri.clone()));

        assert!(inspect_brson(b"not a brson payload").is_err());
    }

    #[test]
    fn file_upload_keeps_the_original_name_and_raw_asset_tag() {
        let upload = prepare_upload(
            "U-me",
            "machine",
            "Inventory",
            "notes.txt",
            "text/plain",
            b"hello".to_vec(),
        )
        .expect("upload");
        assert_eq!(upload.record.name, "notes.txt");
        assert_eq!(upload.assets.len(), 2);
        assert_eq!(upload.assets[0].data, b"hello".to_vec());
        assert!(upload.assets[1].data.starts_with(b"FrDT"));
        assert_eq!(upload.record.asset_uri, Some(upload.assets[1].uri.clone()));
        assert_eq!(
            upload.record.thumbnail_uri.as_deref(),
            Some(FILE_THUMBNAIL_URI)
        );
        assert!(
            upload
                .record
                .tags
                .iter()
                .any(|tag| tag.starts_with("raw_file_asset:resdb:///"))
        );
    }

    #[test]
    fn message_media_is_tagged_and_voiced_as_audio() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
        let (upload, kind) = prepare_message_media(
            "U-me",
            "machine",
            "MSG-1",
            "shot.png",
            "image/png",
            png.to_vec(),
            None,
        )
        .expect("image media");
        assert_eq!(kind, MessageMediaKind::Image);
        assert_eq!(upload.assets.len(), 2);
        assert_eq!(upload.assets[0].data, png.to_vec());
        assert!(upload.assets[1].data.starts_with(b"FrDT"));
        assert_eq!(upload.record.asset_uri, Some(upload.assets[1].uri.clone()));
        assert_eq!(upload.record.path, None);
        assert!(upload.record.tags.iter().any(|tag| tag == "message_item"));
        assert!(
            upload
                .record
                .tags
                .iter()
                .any(|tag| tag == "message_id:MSG-1")
        );

        let (upload, kind) = prepare_message_media(
            "U-me",
            "machine",
            "MSG-2",
            "voice.wav",
            "audio/wav",
            vec![0; 16],
            Some(900),
        )
        .expect("voice media");
        assert_eq!(kind, MessageMediaKind::Voice);
        assert_eq!(upload.assets.len(), 1);
        assert_eq!(upload.assets[0].data, vec![0; 16]);
        assert_eq!(upload.record.asset_uri, Some(upload.assets[0].uri.clone()));
        assert_eq!(upload.record.record_type.as_deref(), Some("audio"));
        assert_eq!(upload.record.name, "Voice Message");
        assert!(upload.record.thumbnail_uri.is_none());
    }

    #[test]
    fn links_keep_the_resrec_uri_and_parent_path() {
        let record = new_link(
            "U-me",
            "Inventory\\Shared",
            "Resonite Essentials",
            "resrec:///G-Resonite/Inventory/Resonite Essentials",
        )
        .expect("link");
        assert_eq!(record.record_type.as_deref(), Some("link"));
        assert_eq!(record.path.as_deref(), Some("Inventory\\Shared"));
        assert_eq!(
            record.asset_uri.as_deref(),
            Some("resrec:///G-Resonite/Inventory/Resonite Essentials")
        );
    }

    #[test]
    fn rejects_path_traversal_names() {
        assert!(
            prepare_upload(
                "U-me",
                "m",
                "Inventory",
                "../evil.txt",
                "text/plain",
                b"x".to_vec()
            )
            .is_err()
        );
    }

    fn rec(id: &str, name: &str, kind: &str, path: Option<&str>) -> Record {
        Record {
            id: id.into(),
            owner_id: Some("U-me".into()),
            name: name.into(),
            record_type: Some(kind.into()),
            path: path.map(str::to_string),
            ..Record::default()
        }
    }

    #[test]
    fn all_record_categories_classify_paths_and_deleted_records() {
        let records = vec![
            rec("R-root", "Notes", "object", Some("Inventory")),
            rec("R-a", "Avatars", "directory", Some("Inventory")),
            rec("R-b", "Sub", "directory", Some("Inventory\\Avatars")),
            rec("R-item", "Hat", "object", Some("Inventory\\Avatars\\Sub")),
            rec("R-link", "Shared", "link", Some("Inventory")),
            rec(
                "R-link-child",
                "Inside",
                "object",
                Some("Inventory\\Shared"),
            ),
            rec("R-miss", "Lost", "object", Some("Inventory\\Missing")),
            rec("R-special", "Icon", "texture", None),
            rec("R-blank", "Blank", "object", Some(" ")),
            {
                let mut message = rec("R-message", "Shot", "object", None);
                message.tags = vec!["message_item".into(), "message_id:MSG-1".into()];
                message
            },
            {
                // Avatars and other objects can carry generic voice/message tags.
                let mut avatar = rec("R-avatar", "Komachi", "object", Some("Inventory"));
                avatar.tags = vec!["voice".into(), "message".into(), "body".into()];
                avatar
            },
            {
                let mut tagged_audio = rec("R-tagged-audio", "Clip", "audio", Some("Inventory"));
                tagged_audio.tags = vec!["voice".into(), "message".into()];
                tagged_audio
            },
            {
                // Voice clips also need both message tags.
                let mut voice = rec("R-voice", "Voice", "audio", None);
                voice.tags = vec![
                    "message_item".into(),
                    "message_id:MSG-2".into(),
                    "voice".into(),
                    "message".into(),
                ];
                voice
            },
            {
                // A missing or empty message id does not count.
                let mut partial = rec("R-partial", "Marker only", "object", None);
                partial.tags = vec!["message_item".into()];
                partial
            },
            {
                let mut id_only = rec("R-id-only", "Id only", "object", None);
                id_only.tags = vec!["message_id:MSG-3".into()];
                id_only
            },
            {
                let mut empty_id = rec("R-empty-id", "Empty id", "object", None);
                empty_id.tags = vec!["message_item".into(), "message_id: ".into()];
                empty_id
            },
            {
                let mut message = rec("R-path-message", "Tagged", "object", Some("Inventory"));
                message.tags = vec!["message_item".into(), "message_id:MSG-4".into()];
                message
            },
            {
                let mut deleted = rec("R-deleted", "Old", "object", Some("Inventory"));
                deleted.is_deleted = true;
                deleted
            },
            {
                let mut deleted_message = rec("R-deleted-message", "Old shot", "object", None);
                deleted_message.is_deleted = true;
                deleted_message.tags = vec!["message_item".into(), "message_id:MSG-5".into()];
                deleted_message
            },
        ];
        let reachable = reachable_folders(&records);
        assert!(reachable.contains("Inventory"));
        assert!(reachable.contains("Inventory\\Avatars"));
        assert!(reachable.contains("Inventory\\Avatars\\Sub"));
        assert!(!reachable.contains("Inventory\\Shared"));
        let category = |id: &str| {
            record_category(
                records.iter().find(|record| record.id == id).unwrap(),
                &reachable,
            )
        };
        assert_eq!(category("R-root"), RecordCategory::Visible);
        assert_eq!(category("R-a"), RecordCategory::Visible);
        assert_eq!(category("R-b"), RecordCategory::Visible);
        assert_eq!(category("R-item"), RecordCategory::Visible);
        assert_eq!(category("R-link"), RecordCategory::Visible);
        assert_eq!(category("R-link-child"), RecordCategory::BrokenPath);
        assert_eq!(category("R-miss"), RecordCategory::BrokenPath);
        assert_eq!(category("R-special"), RecordCategory::Special);
        assert_eq!(category("R-blank"), RecordCategory::Special);
        assert_eq!(category("R-message"), RecordCategory::MessageItem);
        assert_eq!(category("R-voice"), RecordCategory::MessageItem);
        // Avatars/objects with generic voice/message tags stay visible.
        assert_eq!(category("R-avatar"), RecordCategory::Visible);
        assert_eq!(category("R-tagged-audio"), RecordCategory::Visible);
        assert_eq!(category("R-partial"), RecordCategory::Special);
        assert_eq!(category("R-id-only"), RecordCategory::Special);
        assert_eq!(category("R-empty-id"), RecordCategory::Special);
        // Message tags win over a path category.
        assert_eq!(category("R-path-message"), RecordCategory::MessageItem);
        // Deleted wins over message item.
        assert_eq!(category("R-deleted"), RecordCategory::Deleted);
        assert_eq!(category("R-deleted-message"), RecordCategory::Deleted);
        assert!(is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-message")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-special")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-avatar")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-tagged-audio")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-partial")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-id-only")
                .unwrap()
        ));
        assert!(!is_message_item(
            records
                .iter()
                .find(|record| record.id == "R-empty-id")
                .unwrap()
        ));
    }

    #[test]
    fn missing_ancestors_are_shallowest_first_and_limited_to_inventory() {
        let mut records = vec![
            rec("R-a", "A", "directory", Some("Inventory")),
            rec("R-b", "B", "directory", Some("Inventory\\A")),
        ];
        assert_eq!(
            missing_ancestors(&records, "Inventory\\A\\B\\C\\D"),
            vec![
                ("Inventory\\A\\B".to_string(), "C".to_string()),
                ("Inventory\\A\\B\\C".to_string(), "D".to_string()),
            ]
        );
        assert!(missing_ancestors(&records, "Inventory\\A\\B").is_empty());
        assert!(missing_ancestors(&records, "Elsewhere\\A").is_empty());
        assert!(missing_ancestors(&records, "Inventory\\\\A").is_empty());
        records.push(rec("R-x", "X", "directory", Some("Inventory")));
        assert_eq!(
            missing_ancestors(&records, "Inventory\\X\\Y"),
            vec![("Inventory\\X".to_string(), "Y".to_string())]
        );
    }

    #[test]
    fn deleted_directory_records_do_not_make_children_visible() {
        let mut folder = rec("R-old", "Old", "directory", Some("Inventory"));
        folder.is_deleted = true;
        let records = vec![
            folder,
            rec("R-kid", "Kid", "object", Some("Inventory\\Old")),
        ];
        let reachable = reachable_folders(&records);
        assert!(!reachable.contains("Inventory\\Old"));
        assert_eq!(
            record_category(&records[0], &reachable),
            RecordCategory::Deleted
        );
        assert_eq!(
            record_category(&records[1], &reachable),
            RecordCategory::BrokenPath
        );
    }

    #[test]
    fn missing_ancestors_reuse_unreachable_folders_and_reject_unsafe_names() {
        let records = vec![
            // Exists but is currently unreachable because Z is missing.
            rec("R-a", "A", "directory", Some("Inventory\\Z")),
            rec("R-bad", " Bad", "directory", Some("Inventory")),
        ];
        assert_eq!(
            missing_ancestors(&records, "Inventory\\Z\\A\\B"),
            vec![
                ("Inventory".to_string(), "Z".to_string()),
                ("Inventory\\Z\\A".to_string(), "B".to_string()),
            ]
        );
        assert!(missing_ancestors(&records, "Inventory\\ Bad\\Kid").is_empty());
        assert!(missing_ancestors(&records, "Inventory\\..\\Kid").is_empty());
        assert!(missing_ancestors(&records, "Inventory\\A\\").is_empty());
        assert!(missing_ancestors(&records, "Inventory").is_empty());
    }

    #[test]
    fn delete_order_does_not_expand_a_pathless_directory() {
        let records = vec![
            rec("R-pathless", "Inventory", "directory", None),
            rec("R-root", "Root", "object", Some("Inventory")),
            rec("R-child", "Child", "object", Some("Inventory\\Child")),
            rec("R-plain", "Plain", "directory", Some("Inventory")),
        ];
        assert_eq!(delete_order(&records, "R-pathless"), vec!["R-pathless"]);
        assert_eq!(delete_order(&records, "R-plain"), vec!["R-plain"]);
        // A directory with a prefix-colliding sibling only takes its subtree.
        let records = vec![
            rec("R-a", "A", "directory", Some("Inventory")),
            rec("R-ab", "AB", "directory", Some("Inventory")),
            rec("R-a-child", "One", "object", Some("Inventory\\A")),
            rec("R-ab-child", "Two", "object", Some("Inventory\\AB")),
        ];
        assert_eq!(delete_order(&records, "R-a"), vec!["R-a-child", "R-a"]);
    }

    #[test]
    fn delete_order_removes_deepest_descendants_before_their_folder() {
        let records = vec![
            rec("R-a", "Root Folder", "directory", Some("Inventory")),
            rec("R-b", "Nested", "directory", Some("Inventory\\Root Folder")),
            rec(
                "R-grandchild",
                "Deep",
                "object",
                Some("Inventory\\Root Folder\\Nested"),
            ),
            rec("R-child", "Near", "object", Some("Inventory\\Root Folder")),
            rec("R-other", "Other", "object", Some("Inventory")),
            rec("R-link", "Link", "link", Some("Inventory")),
        ];
        let ids = delete_order(&records, "R-a");
        assert_eq!(ids.last().map(String::as_str), Some("R-a"));
        assert!(!ids.contains(&"R-other".to_string()));
        assert!(!ids.contains(&"R-link".to_string()));
        let pos = |id: &str| ids.iter().position(|candidate| candidate == id).unwrap();
        assert!(pos("R-grandchild") < pos("R-b"));
        assert!(pos("R-b") < pos("R-a"));
        assert!(pos("R-child") < pos("R-a"));
        assert_eq!(ids.len(), 4);
        assert_eq!(delete_order(&records, "R-child"), vec!["R-child"]);
        assert_eq!(delete_order(&records, "R-link"), vec!["R-link"]);
        assert_eq!(delete_order(&records, "R-missing"), vec!["R-missing"]);
    }

    #[test]
    fn delete_order_many_dedupes_and_keeps_descendants_before_parents() {
        let records = vec![
            rec("R-a", "Folder", "directory", Some("Inventory")),
            rec("R-b", "Nested", "directory", Some("Inventory\\Folder")),
            rec(
                "R-deep",
                "Deep",
                "object",
                Some("Inventory\\Folder\\Nested"),
            ),
            rec("R-child", "Near", "object", Some("Inventory\\Folder")),
            rec("R-msg", "Shot", "object", None),
            rec("R-other", "Other", "object", Some("Inventory")),
        ];
        let ids = delete_order_many(
            &records,
            &["R-a".into(), "R-deep".into(), "R-msg".into(), "R-a".into()],
        );
        assert_eq!(ids.len(), 5);
        let pos = |id: &str| ids.iter().position(|candidate| candidate == id).unwrap();
        assert!(pos("R-deep") < pos("R-b"));
        assert!(pos("R-b") < pos("R-a"));
        assert!(pos("R-child") < pos("R-a"));
        assert!(!ids.contains(&"R-other".to_string()));
        assert!(ids.contains(&"R-msg".to_string()));
    }

    #[test]
    fn prepare_upload_rejects_one_byte_over_the_limit() {
        let error = prepare_upload(
            "U-me",
            "m",
            "Inventory",
            "huge.txt",
            "text/plain",
            vec![0; MAX_UPLOAD_BYTES + 1],
        )
        .expect_err("oversized upload");
        assert_eq!(error, "Files larger than 25 MiB are not supported.");
    }
}
