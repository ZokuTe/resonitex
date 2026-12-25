//! Thin HTTP layer over the public Resonite API.

use crate::error::{Error, Result};
use crate::models::{
    AssetInfo, Contact, LoginResponse, Membership, Message, PlatformInfo, PreprocessDiff, Record,
    Session, SessionQuery, StorageQuota, UploadPlan, UploadedChunk, User, WorldSearch,
    WorldSearchResponse,
};
use crate::status::{
    MAX_STATUS_INCIDENT_PAGES, MAX_STATUS_INCIDENTS, RESONITE_STATUS_HEARTBEAT,
    RESONITE_STATUS_INCIDENTS, RESONITE_STATUS_PAGE, RESONITE_STEAM_APP_ID, STEAM_NEWS_URL,
    StatusFeed, StatusHeartbeatResponse, StatusIncidentHistory, StatusPage, SteamNewsItem,
    SteamNewsResponse,
};
use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use reqwest::header::{
    AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, ETAG, HeaderMap, HeaderName, HeaderValue,
    RETRY_AFTER,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Bytes;

pub const API_BASE: &str = "https://api.resonite.com";
pub const MAX_JSON_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

const ERROR_BODY_LIMIT: usize = 2048;
const MAX_RETRY_DELAY: Duration = Duration::from_secs(10);
const BASE_RETRY_DELAY_MS: u64 = 400;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreprocessPoll {
    #[serde(default)]
    state: Option<String>,
    #[serde(default, alias = "preprocessId")]
    id: Option<String>,
    #[serde(default)]
    fail_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreprocessDone {
    #[serde(default)]
    fail_reason: Option<String>,
    #[serde(default)]
    result_diffs: Vec<PreprocessDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Auth {
    pub user_id: String,
    pub token: String,
}

impl Auth {
    pub fn header_value(&self) -> String {
        format!("res {}:{}", self.user_id, self.token)
    }
}

#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    /// No redirects and no Resonite auth: upload URLs are one-shot signed
    /// endpoints on the archive host.
    archive: reqwest::Client,
    base: String,
    /// SHA-256 of this install's machine id, sent as the `UID` header.
    uid: String,
    auth: Option<Auth>,
}

#[derive(Debug, Clone, Default)]
pub struct OnlineStats {
    pub users: u64,
    pub sessions: u64,
    pub registered_users: u64,
    pub present_users: u64,
    pub away_users: u64,
    pub visible_sessions: u64,
    pub hidden_sessions: u64,
    pub active_sessions: u64,
    pub instance_count: u64,
    pub users_in_vr: u64,
    pub users_in_screen: u64,
    pub users_on_desktop: u64,
    pub users_on_mobile: u64,
    pub users_in_visible_public_sessions: u64,
    pub users_in_visible_semi_accessible_sessions: u64,
    pub users_in_hidden_sessions: u64,
    pub users_in_private_sessions: u64,
    pub users_by_session_access_level: HashMap<String, u64>,
    pub users_by_client_type: HashMap<String, u64>,
    pub captured_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetryPolicy {
    Idempotent,
    Never,
}

struct SendFailure {
    error: Error,
    retryable: bool,
    retry_after: Option<Duration>,
}

impl SendFailure {
    fn deterministic(error: Error) -> Self {
        Self {
            error,
            retryable: false,
            retry_after: None,
        }
    }
}

impl Client {
    pub fn new(uid: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15))
            .build()?;
        let archive = reqwest::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            archive,
            base: API_BASE.to_string(),
            uid,
            auth: None,
        })
    }

    pub fn auth(&self) -> Option<&Auth> {
        self.auth.as_ref()
    }

    pub fn set_auth(&mut self, auth: Option<Auth>) {
        self.auth = auth;
    }

    fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("uid"),
            HeaderValue::from_str(&self.uid).map_err(|e| Error::Decode(e.to_string()))?,
        );
        if let Some(auth) = &self.auth {
            headers.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&auth.header_value())
                    .map_err(|e| Error::Decode(e.to_string()))?,
            );
        }
        Ok(headers)
    }

    async fn send_bytes(
        &self,
        request: reqwest::RequestBuilder,
        policy: RetryPolicy,
        context: &'static str,
    ) -> Result<Bytes> {
        let mut attempt = 0u32;
        let mut next = Some(request);
        loop {
            let Some(request) = next.take() else {
                return Err(Error::Network("request could not be cloned".into()));
            };
            let retry = match policy {
                RetryPolicy::Idempotent => request.try_clone(),
                RetryPolicy::Never => None,
            };
            match self.send_once(request, context).await {
                Ok(bytes) => return Ok(bytes),
                Err(failure)
                    if attempt < 1
                        && policy == RetryPolicy::Idempotent
                        && retry.is_some()
                        && failure.retryable =>
                {
                    let delay = retry_delay(attempt, failure.retry_after);
                    tracing::warn!(
                        attempt,
                        delay_ms = delay.as_millis() as u64,
                        context,
                        error = %failure.error,
                        "retrying API request"
                    );
                    tokio::time::sleep(delay).await;
                    next = retry;
                    attempt += 1;
                }
                Err(failure) => return Err(failure.error),
            }
        }
    }

    async fn send_once(
        &self,
        req: reqwest::RequestBuilder,
        context: &'static str,
    ) -> std::result::Result<Bytes, SendFailure> {
        let headers = self.headers().map_err(SendFailure::deterministic)?;
        let response = req
            .headers(headers)
            .send()
            .await
            .map_err(|error| reqwest_failure(error, context))?;
        let status = response.status();
        let encoding = response
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let declared = response.content_length();
        if !status.is_success() {
            let failure = failure_from_response(response, context).await;
            tracing::debug!(%status, ?encoding, ?declared, context, "api error response");
            return Err(failure);
        }
        let bytes = read_limited_body(response, MAX_JSON_RESPONSE_BYTES)
            .await
            .map_err(|error| SendFailure {
                retryable: matches!(error, Error::Network(_)),
                error,
                retry_after: None,
            })?;
        tracing::debug!(
            %status,
            ?encoding,
            ?declared,
            bytes = bytes.len(),
            context,
            "api response"
        );
        Ok(bytes)
    }

    async fn send_as<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        policy: RetryPolicy,
        context: &'static str,
    ) -> Result<T> {
        let bytes = self.send_bytes(request, policy, context).await?;
        let decoded = decode_json::<T>(&bytes);
        if let Err(error) = &decoded {
            tracing::warn!(
                context,
                bytes = bytes.len(),
                error = %error,
                "api response decode failed"
            );
        }
        decoded
    }

    async fn send_value(
        &self,
        request: reqwest::RequestBuilder,
        policy: RetryPolicy,
        context: &'static str,
    ) -> Result<Value> {
        let bytes = self.send_bytes(request, policy, context).await?;
        let decoded = decode_value(&bytes);
        if let Err(error) = &decoded {
            tracing::warn!(
                context,
                bytes = bytes.len(),
                error = %error,
                "api response decode failed"
            );
        }
        decoded
    }

    async fn send_direct(
        &self,
        request: reqwest::RequestBuilder,
        policy: RetryPolicy,
        context: &'static str,
    ) -> Result<()> {
        self.send_bytes(request, policy, context).await.map(|_| ())
    }

    pub async fn platform(&self) -> Result<PlatformInfo> {
        self.send_as(
            self.http.get(format!("{}/platform", self.base)),
            RetryPolicy::Idempotent,
            "platform",
        )
        .await
    }

    /// Create a user session. `totp` is only required when 2FA is enabled.
    pub async fn login(
        &self,
        username: &str,
        password: &str,
        totp: Option<&str>,
        secret_machine_id: &str,
    ) -> Result<LoginResponse> {
        let mut headers = self.headers()?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Some(code) = totp.map(|code| {
            code.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        }) && !code.is_empty()
        {
            headers.insert(
                HeaderName::from_static("totp"),
                HeaderValue::from_str(&code).map_err(|e| Error::Decode(e.to_string()))?,
            );
        }
        let mut body = json!({
            "authentication": { "$type": "password", "password": password },
            "secretMachineId": secret_machine_id,
            "rememberMe": true,
        });
        if username.contains('@') {
            body["email"] = json!(username);
        } else {
            body["username"] = json!(username);
        }
        let bytes = self
            .send_bytes(
                self.http
                    .post(format!("{}/userSessions", self.base))
                    .headers(headers)
                    .json(&body),
                RetryPolicy::Never,
                "userSessions",
            )
            .await?;
        parse_login(&bytes).inspect_err(|error| {
            tracing::warn!(
                bytes = bytes.len(),
                error = %error,
                "login response decode failed"
            );
        })
    }

    /// Extend and validate the current session. Resonite tracks the last
    /// update time on a session; a token that is never refreshed starts
    /// returning 403 on contacts and messages even though other endpoints
    /// still accept it. This is the same `PATCH /userSessions` keep-alive the
    /// official client sends.
    pub async fn refresh_session(&self) -> Result<()> {
        self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_direct(
            self.http.patch(format!("{}/userSessions", self.base)),
            RetryPolicy::Never,
            "refresh session",
        )
        .await
    }

    pub async fn logout(&self) -> Result<()> {
        let Some(auth) = self.auth.clone() else {
            return Ok(());
        };
        let url = format!("{}/userSessions/{}/{}", self.base, auth.user_id, auth.token);
        self.send_direct(self.http.delete(url), RetryPolicy::Never, "logout")
            .await
    }

    pub async fn me(&self) -> Result<User> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.user_by_id(&auth.user_id).await
    }

    pub async fn user_by_id(&self, id: &str) -> Result<User> {
        self.send_as(
            self.http.get(format!("{}/users/{id}", self.base)),
            RetryPolicy::Idempotent,
            "user lookup",
        )
        .await
    }

    /// Raw user payload, used when a profile update must preserve fields this
    /// crate does not model.
    pub async fn user_raw(&self, id: &str) -> Result<Value> {
        self.send_value(
            self.http.get(format!("{}/users/{id}", self.base)),
            RetryPolicy::Idempotent,
            "user lookup",
        )
        .await
    }

    /// Replace the profile with a raw JSON object. The caller is responsible
    /// for starting from the current profile and changing only edited fields.
    pub async fn update_profile_raw(&self, profile: &Value) -> Result<()> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_direct(
            self.http
                .put(format!("{}/users/{}/profile", self.base, auth.user_id))
                .json(profile),
            RetryPolicy::Idempotent,
            "profile update",
        )
        .await
    }

    pub async fn user_by_name(&self, username: &str) -> Result<User> {
        self.send_as(
            self.http
                .get(format!("{}/users/{username}", self.base))
                .query(&[("byUsername", "true")]),
            RetryPolicy::Idempotent,
            "user lookup",
        )
        .await
    }

    pub async fn search_users(&self, partial: &str) -> Result<Vec<User>> {
        self.send_as(
            self.http
                .get(format!("{}/users", self.base))
                .query(&[("name", partial)]),
            RetryPolicy::Idempotent,
            "user search",
        )
        .await
    }

    pub async fn contacts(&self) -> Result<Vec<Contact>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .get(format!("{}/users/{}/contacts", self.base, auth.user_id)),
            RetryPolicy::Idempotent,
            "contacts",
        )
        .await
    }

    /// Fetch messages between us and `user`. `max_items = None` returns the
    /// full history, latest first.
    pub async fn messages_with(&self, user: &str, max_items: Option<u32>) -> Result<Vec<Message>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        let mut query = vec![("user".to_string(), user.to_string())];
        if let Some(max) = max_items {
            query.push(("maxItems".into(), max.to_string()));
        }
        self.send_as(
            self.http
                .get(format!("{}/users/{}/messages", self.base, auth.user_id))
                .query(&query),
            RetryPolicy::Idempotent,
            "messages",
        )
        .await
    }

    pub async fn recent_messages(&self, max_items: u32) -> Result<Vec<Message>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .get(format!("{}/users/{}/messages", self.base, auth.user_id))
                .query(&[("maxItems", max_items.to_string())]),
            RetryPolicy::Idempotent,
            "messages",
        )
        .await
    }

    pub async fn unread_messages(&self) -> Result<Vec<Message>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .get(format!("{}/users/{}/messages", self.base, auth.user_id))
                .query(&[("unread", "true".to_string())]),
            RetryPolicy::Idempotent,
            "messages",
        )
        .await
    }

    pub async fn sessions(&self, query: &SessionQuery) -> Result<Vec<Session>> {
        self.send_as(
            self.http
                .get(format!("{}/sessions", self.base))
                .query(&query.to_query()),
            RetryPolicy::Idempotent,
            "sessions",
        )
        .await
    }

    /// Paged discovery search used by the world browser. The endpoint is
    /// authenticated but returns public/listed records; `owner_id` narrows it
    /// to "my worlds" or a group's worlds.
    pub async fn search_worlds(&self, search: &WorldSearch) -> Result<WorldSearchResponse> {
        self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .post(format!("{}/records/pagedSearch", self.base))
                .json(search),
            RetryPolicy::Idempotent,
            "world search",
        )
        .await
    }

    /// Groups the signed-in user belongs to, used by the group-world filter.
    pub async fn memberships(&self) -> Result<Vec<Membership>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .get(format!("{}/users/{}/memberships", self.base, auth.user_id)),
            RetryPolicy::Idempotent,
            "memberships",
        )
        .await
    }

    pub async fn session(&self, session_id: &str) -> Result<Session> {
        self.send_as(
            self.http
                .get(format!("{}/sessions/{session_id}", self.base)),
            RetryPolicy::Idempotent,
            "session",
        )
        .await
    }

    pub async fn records(&self, path: Option<&str>) -> Result<Vec<Record>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.records_for(&auth.user_id, path).await
    }

    /// Records for a user or group inventory. Group IDs start with `G-`;
    /// everything else is treated as a user.
    pub async fn records_for(&self, owner: &str, path: Option<&str>) -> Result<Vec<Record>> {
        self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        let owner_type = if owner.starts_with("G-") {
            "groups"
        } else {
            "users"
        };
        let mut request = self
            .http
            .get(format!("{}/{}/{}/records", self.base, owner_type, owner));
        if let Some(path) = path.filter(|path| !path.is_empty()) {
            request = request.query(&[("path", path)]);
        }
        self.send_as(request, RetryPolicy::Idempotent, "records")
            .await
    }

    pub async fn record(&self, record_id: &str) -> Result<Record> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.record_for(&auth.user_id, record_id).await
    }

    pub async fn record_for(&self, owner: &str, record_id: &str) -> Result<Record> {
        self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        let owner_type = if owner.starts_with("G-") {
            "groups"
        } else {
            "users"
        };
        self.send_as(
            self.http.get(format!(
                "{}/{}/{}/records/{record_id}",
                self.base, owner_type, owner
            )),
            RetryPolicy::Idempotent,
            "record",
        )
        .await
    }

    pub async fn save_record(&self, record: &Record) -> Result<Record> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .put(format!(
                    "{}/users/{}/records/{}",
                    self.base, auth.user_id, record.id
                ))
                .json(record),
            RetryPolicy::Idempotent,
            "save record",
        )
        .await
    }

    pub async fn delete_record(&self, record_id: &str) -> Result<()> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_direct(
            self.http.delete(format!(
                "{}/users/{}/records/{record_id}",
                self.base, auth.user_id
            )),
            RetryPolicy::Never,
            "delete record",
        )
        .await
    }

    pub async fn storage(&self) -> Result<StorageQuota> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        self.send_as(
            self.http
                .get(format!("{}/users/{}/storage", self.base, auth.user_id)),
            RetryPolicy::Idempotent,
            "storage",
        )
        .await
    }

    pub async fn asset_info(&self, hash: &str) -> Result<AssetInfo> {
        self.send_as(
            self.http.get(format!("{}/assets/{hash}", self.base)),
            RetryPolicy::Idempotent,
            "asset info",
        )
        .await
    }

    /// Run Resonite's preprocess step for a record and return the assets that
    /// still need uploading. The server names the polling id `id`; accept the
    /// older alias too.
    pub async fn preprocess_record(&self, record: &Record) -> Result<Vec<PreprocessDiff>> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        let path = format!(
            "{}/users/{}/records/{}/preprocess",
            self.base, auth.user_id, record.id
        );
        let mut bytes = self
            .send_bytes(
                self.http.post(&path).json(record),
                RetryPolicy::Never,
                "preprocess",
            )
            .await?;
        let mut poll: PreprocessPoll = decode_json(&bytes)?;
        let mut polls = 0;
        while poll
            .state
            .as_deref()
            .is_some_and(|state| state.eq_ignore_ascii_case("preprocessing"))
        {
            if polls >= 30 {
                return Err(Error::Local("record preprocessing timed out".into()));
            }
            let id = poll
                .id
                .clone()
                .ok_or_else(|| Error::Decode("preprocess response has no id".into()))?;
            tokio::time::sleep(Duration::from_millis(700)).await;
            bytes = self
                .send_bytes(
                    self.http.get(format!("{path}/{id}")),
                    RetryPolicy::Idempotent,
                    "preprocess poll",
                )
                .await?;
            poll = decode_json(&bytes)?;
            polls += 1;
        }
        let state = poll
            .state
            .as_deref()
            .ok_or_else(|| Error::Decode("preprocess response has no state".into()))?;
        if !state.eq_ignore_ascii_case("success") {
            let reason = poll.fail_reason.or_else(|| {
                decode_json::<PreprocessDone>(&bytes)
                    .ok()
                    .and_then(|done| done.fail_reason)
            });
            return Err(Error::Local(
                reason.unwrap_or_else(|| "record preprocessing failed".into()),
            ));
        }
        let done: PreprocessDone = decode_json(&bytes)?;
        Ok(done.result_diffs)
    }

    /// Upload one chunk from a borrowed slice. Prefer [`Self::upload_chunk_bytes`]
    /// when the caller already owns the bytes to avoid copying the chunk.
    pub async fn upload_chunk(
        &self,
        plan: &UploadPlan,
        index: usize,
        chunk: &[u8],
    ) -> Result<Option<UploadedChunk>> {
        self.upload_chunk_bytes(plan, index, Bytes::copy_from_slice(chunk))
            .await
    }

    /// Zero-copy upload of one owned chunk.
    pub async fn upload_chunk_bytes(
        &self,
        plan: &UploadPlan,
        index: usize,
        chunk: Bytes,
    ) -> Result<Option<UploadedChunk>> {
        let mut request = self
            .archive
            .put(&plan.upload_endpoint)
            .header("Upload-Key", &plan.upload_key)
            .header(CONTENT_TYPE, "application/octet-stream");
        if plan.is_direct_upload {
            request = request.header("Upload-Timestamp", &plan.created_on);
        } else {
            request = request.header("Part-Number", (index + 1).to_string());
        }
        let response = request.body(chunk).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(failure_from_response(response, "archive upload")
                .await
                .error);
        }
        if plan.is_direct_upload {
            return Ok(None);
        }
        let header_etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let key = match header_etag {
            Some(key) => key,
            None => {
                let bytes = read_limited_body(response, MAX_JSON_RESPONSE_BYTES).await?;
                serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|value| value.get("ETag")?.as_str().map(str::to_string))
                    .ok_or_else(|| Error::Decode("upload response has no ETag".into()))?
            }
        };
        Ok(Some(UploadedChunk {
            index: index as u64,
            key,
        }))
    }

    /// Upload one asset through Resonite's signed, one-shot upload flow. The
    /// archive host must be `skyfrost-archive.resonite.com`; its signed URL is
    /// never followed through a redirect, and the API token is never sent to it.
    pub async fn upload_asset(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        self.upload_asset_bytes(hash, Bytes::copy_from_slice(bytes))
            .await
    }

    /// Zero-copy variant of [`Self::upload_asset`] for already-owned bytes.
    pub async fn upload_asset_bytes(&self, hash: &str, bytes: Bytes) -> Result<()> {
        let auth = self.auth.as_ref().ok_or(Error::NotSignedIn)?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Local("invalid asset hash".into()));
        }
        let len = bytes.len();
        if len == 0 {
            return Err(Error::Local("asset is empty".into()));
        }
        let upload_path = format!(
            "{}/users/{}/assets/{}/upload?size={}",
            self.base, auth.user_id, hash, len
        );
        let mut plan: UploadPlan = self
            .send_as(
                self.http.post(upload_path).header(CONTENT_LENGTH, 0),
                RetryPolicy::Never,
                "upload plan",
            )
            .await?;
        if plan.hash != hash || plan.total_bytes != len as u64 {
            return Err(Error::Decode("upload plan does not match the asset".into()));
        }
        validate_upload_endpoint(&plan.upload_endpoint)?;

        let chunk_size = if plan.chunk_size == 0 {
            len
        } else {
            usize::try_from(plan.chunk_size).unwrap_or(usize::MAX)
        }
        .max(1);
        let chunk_count = len.div_ceil(chunk_size);
        let uploaded = if plan.is_direct_upload || chunk_count <= 1 {
            let mut uploaded = Vec::new();
            for index in 0..chunk_count {
                let start = index.saturating_mul(chunk_size);
                let end = start.saturating_add(chunk_size).min(len);
                if let Some(done) = self
                    .upload_chunk_bytes(&plan, index, bytes.slice(start..end))
                    .await?
                {
                    uploaded.push(done);
                }
            }
            uploaded
        } else {
            let limit = upload_concurrency(plan.max_upload_concurrency, chunk_count);
            let mut uploaded = Vec::with_capacity(chunk_count);
            let plan_ref = &plan;
            let bytes_ref = &bytes;
            let stream = futures_util::stream::iter(0..chunk_count)
                .map(move |index| {
                    let start = index.saturating_mul(chunk_size);
                    let end = start.saturating_add(chunk_size).min(len);
                    let chunk = bytes_ref.slice(start..end);
                    async move { self.upload_chunk_bytes(plan_ref, index, chunk).await }
                })
                .buffer_unordered(limit);
            let mut stream = std::pin::pin!(stream);
            while let Some(result) = stream.next().await {
                if let Some(done) = result? {
                    uploaded.push(done);
                }
            }
            uploaded.sort_by_key(|chunk| chunk.index);
            uploaded
        };

        if !plan.is_direct_upload {
            plan.chunks = Some(uploaded);
            let url = format!(
                "{}/users/{}/assets/{}/upload/{}",
                self.base, auth.user_id, hash, plan.id
            );
            self.send_direct(
                self.http.patch(url).json(&plan),
                RetryPolicy::Never,
                "upload finalize",
            )
            .await?;
        }

        for attempt in 0..45 {
            let response = self
                .archive
                .head(format!("https://assets.resonite.com/{hash}"))
                .send()
                .await;
            if response.is_ok_and(|response| response.status().is_success()) {
                return Ok(());
            }
            if attempt == 44 {
                return Err(Error::Local(
                    "Resonite did not finish storing the uploaded asset".into(),
                ));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        Ok(())
    }

    /// Fetch raw asset bytes from the public CDN. Callers must pass a validated
    /// 64-character hash, not an arbitrary URL.
    pub async fn asset_bytes(&self, hash: &str) -> Result<Bytes> {
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Local("invalid asset hash".into()));
        }
        let response = self
            .archive
            .get(format!("https://assets.resonite.com/{hash}"))
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(failure_from_response(response, "asset download")
                .await
                .error);
        }
        Ok(response.bytes().await?)
    }

    pub async fn online_stats(&self) -> Result<OnlineStats> {
        let value = self
            .send_value(
                self.http.get(format!("{}/stats/onlineStats", self.base)),
                RetryPolicy::Idempotent,
                "online stats",
            )
            .await?;
        Ok(parse_online_stats(&value))
    }

    /// Public Uptime Kuma page definition plus the heartbeat/uptime feed.
    pub async fn status_feed(&self) -> Result<StatusFeed> {
        let page_future = self.public_json::<StatusPage>(self.http.get(RESONITE_STATUS_PAGE));
        let heartbeat_future =
            self.public_json::<StatusHeartbeatResponse>(self.http.get(RESONITE_STATUS_HEARTBEAT));
        let first_incidents_future =
            self.public_json::<StatusIncidentHistory>(self.http.get(RESONITE_STATUS_INCIDENTS));
        let (page, heartbeats, first_incidents) =
            tokio::join!(page_future, heartbeat_future, first_incidents_future);
        let page = page?;
        let heartbeats = heartbeats?;
        // Incident history is a separate Uptime Kuma endpoint. It is optional:
        // a status page that has never recorded an incident may not expose it.
        let mut incident_history = Vec::new();
        if let Ok(history) = first_incidents {
            let mut has_more = history.has_more;
            incident_history.extend(history.incidents);
            incident_history.truncate(MAX_STATUS_INCIDENTS);
            let mut cursor = history.next_cursor;
            let mut pages = 1;
            while pages < MAX_STATUS_INCIDENT_PAGES
                && incident_history.len() < MAX_STATUS_INCIDENTS
                && has_more
                && cursor.is_some()
            {
                let mut request = self.http.get(RESONITE_STATUS_INCIDENTS);
                if let Some(cursor) = cursor.as_deref() {
                    request = request.query(&[("cursor", cursor)]);
                }
                let Ok(history) = self.public_json::<StatusIncidentHistory>(request).await else {
                    break;
                };
                incident_history.extend(history.incidents);
                incident_history.truncate(MAX_STATUS_INCIDENTS);
                cursor = history.next_cursor;
                has_more = history.has_more;
                pages += 1;
                if !has_more || cursor.is_none() {
                    break;
                }
            }
        }
        incident_history.truncate(MAX_STATUS_INCIDENTS);
        Ok(StatusFeed {
            page,
            heartbeat_list: heartbeats.heartbeat_list,
            uptime_list: heartbeats.uptime_list,
            incident_history,
        })
    }

    /// Steam's public news endpoint for the Resonite app. No API key or
    /// Resonite token is sent.
    pub async fn steam_news(&self) -> Result<Vec<SteamNewsItem>> {
        let value = self
            .public_json::<SteamNewsResponse>(self.http.get(STEAM_NEWS_URL).query(&[
                ("appid", RESONITE_STEAM_APP_ID),
                ("count", "12"),
                ("maxlength", "900"),
                ("format", "json"),
            ]))
            .await?;
        Ok(value.appnews.newsitems)
    }

    async fn public_json<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T> {
        let response = request.send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(failure_from_response(response, "public endpoint")
                .await
                .error);
        }
        let bytes = read_limited_body(response, MAX_JSON_RESPONSE_BYTES).await?;
        let decoded = decode_json::<T>(&bytes);
        if let Err(error) = &decoded {
            tracing::warn!(
                %status,
                bytes = bytes.len(),
                error = %error,
                "public json decode failed"
            );
        }
        decoded
    }
}

fn body_snippet(bytes: &[u8]) -> String {
    let truncated = bytes.len() > ERROR_BODY_LIMIT;
    let slice = if truncated {
        &bytes[..ERROR_BODY_LIMIT]
    } else {
        bytes
    };
    let text = String::from_utf8_lossy(slice);
    let trimmed = text.trim();
    if truncated {
        format!("{trimmed}…")
    } else {
        trimmed.to_string()
    }
}

fn parse_retry_after(value: &str, now: DateTime<Utc>) -> Option<Duration> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds).min(MAX_RETRY_DELAY));
    }
    let date = DateTime::parse_from_rfc2822(value).ok()?;
    let delta = date.with_timezone(&Utc).signed_duration_since(now);
    if delta <= chrono::Duration::zero() {
        return Some(Duration::ZERO);
    }
    Some(
        delta
            .to_std()
            .unwrap_or(MAX_RETRY_DELAY)
            .min(MAX_RETRY_DELAY),
    )
}

fn retry_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    match retry_after {
        Some(delay) => delay.min(MAX_RETRY_DELAY),
        None => Duration::from_millis(BASE_RETRY_DELAY_MS * u64::from(attempt + 1)),
    }
}

fn upload_concurrency(configured: u64, chunk_count: usize) -> usize {
    let limit = configured.clamp(1, 4);
    usize::try_from(limit).unwrap_or(1).min(chunk_count)
}

fn decode_json<T: serde::de::DeserializeOwned>(bytes: &Bytes) -> Result<T> {
    serde_json::from_slice(bytes)
        .map_err(|error| Error::Decode(format!("{error}: {}", body_snippet(bytes))))
}

fn decode_value(bytes: &Bytes) -> Result<Value> {
    if bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Ok(Value::Null);
    }
    decode_json(bytes)
}

async fn read_limited_body(mut response: reqwest::Response, limit: usize) -> Result<Bytes> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(Error::Local(format!("response body exceeds {limit} bytes")));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let Some(new_len) = body.len().checked_add(chunk.len()) else {
            return Err(Error::Local(format!("response body exceeds {limit} bytes")));
        };
        if new_len > limit {
            return Err(Error::Local(format!("response body exceeds {limit} bytes")));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Bytes::from(body))
}

async fn read_error_body(mut response: reqwest::Response, limit: usize) -> Result<Bytes> {
    let mut body = Vec::with_capacity(limit.min(256));
    while body.len() < limit {
        let Some(chunk) = response.chunk().await? else {
            break;
        };
        let remaining = limit - body.len();
        if chunk.len() > remaining {
            body.extend_from_slice(&chunk[..remaining]);
            break;
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Bytes::from(body))
}

fn reqwest_failure(error: reqwest::Error, context: &'static str) -> SendFailure {
    let retryable =
        error.is_connect() || error.is_timeout() || error.is_request() || error.is_body();
    let error = Error::from(error);
    tracing::debug!(context, error = %error, "API request failed");
    SendFailure {
        error,
        retryable,
        retry_after: None,
    }
}

async fn failure_from_response(response: reqwest::Response, context: &'static str) -> SendFailure {
    let status = response.status();
    let retry_after = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| parse_retry_after(value, Utc::now()));
    let bytes = match read_error_body(response, ERROR_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => {
            tracing::warn!(%status, context, "could not read API error response body");
            Bytes::new()
        }
    };
    tracing::debug!(%status, context, bytes = bytes.len(), "API error response");
    let retryable = status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
    SendFailure {
        error: Error::Api {
            status: status.as_u16(),
            body: body_snippet(&bytes),
        },
        retryable,
        retry_after,
    }
}

fn validate_upload_endpoint(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url).map_err(|_| Error::Local("invalid upload URL".into()))?;
    let trusted = parsed.scheme() == "https"
        && parsed.host_str() == Some("skyfrost-archive.resonite.com")
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none();
    if !trusted {
        return Err(Error::Local("untrusted upload URL".into()));
    }
    Ok(())
}

/// The API wraps session data in `{"entity": {...}}`; older deployments return
/// it flat. Accept both.
fn parse_login(bytes: &Bytes) -> Result<LoginResponse> {
    let mut value = decode_value(bytes)?;
    let entity = value.get_mut("entity").map(Value::take).unwrap_or(value);
    serde_json::from_value(entity)
        .map_err(|error| Error::Decode(format!("{error}: {}", body_snippet(bytes))))
}

fn parse_online_stats(value: &Value) -> OnlineStats {
    let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
    let map = |key: &str| -> HashMap<String, u64> {
        value
            .get(key)
            .and_then(Value::as_object)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|(name, count)| count.as_u64().map(|count| (name.clone(), count)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let sum = |key: &str| -> u64 { map(key).values().copied().sum() };
    let visible_sessions = sum("visibleSessionsByAccessLevel");
    let hidden_sessions = sum("hiddenSessionsByAccessLevel");
    let active_sessions =
        sum("activeVisibleSessionsByAccessLevel") + sum("activeHiddenSessionsByAccessLevel");
    let registered_users = number("registeredUsers");
    let present_users = number("presentUsers");
    let away_users = number("awayUsers");
    let users = if registered_users > 0 {
        registered_users
    } else {
        present_users + away_users
    };
    OnlineStats {
        users,
        sessions: visible_sessions + hidden_sessions,
        registered_users,
        present_users,
        away_users,
        visible_sessions,
        hidden_sessions,
        active_sessions,
        instance_count: number("instanceCount"),
        users_in_vr: number("usersInVR"),
        users_in_screen: number("usersInScreen"),
        users_on_desktop: number("usersOnDesktop"),
        users_on_mobile: number("usersOnMobile"),
        users_in_visible_public_sessions: number("usersInVisiblePublicSessions"),
        users_in_visible_semi_accessible_sessions: number("usersInVisibleSemiAccessibleSessions"),
        users_in_hidden_sessions: number("usersInHiddenSessions"),
        users_in_private_sessions: number("usersInPrivateSessions"),
        users_by_session_access_level: map("usersBySessionAccessLevel"),
        users_by_client_type: map("usersByClientType"),
        captured_at: value
            .get("captureTimestamp")
            .and_then(Value::as_str)
            .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
            .map(|time| time.with_timezone(&Utc)),
    }
}

/// Format a timestamp the way the API expects for `fromTime`.
pub fn iso8601(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_accepts_wrapped_and_flat_responses() {
        let wrapped =
            Bytes::from_static(br#"{"entity":{"userId":"U-1","token":"abc="},"success":true}"#);
        assert_eq!(parse_login(&wrapped).unwrap().user_id, "U-1");
        assert_eq!(parse_login(&wrapped).unwrap().token, "abc=");

        let flat = Bytes::from_static(br#"{"userId":"U-2","token":"def="}"#);
        assert_eq!(parse_login(&flat).unwrap().user_id, "U-2");
    }

    #[test]
    fn body_snippet_handles_lossy_utf8_trimming_and_truncation() {
        assert_eq!(body_snippet(b"  hello \n"), "hello");

        let lossy = body_snippet(&[b'a', 0xff, b'b']);
        assert!(lossy.starts_with('a'));
        assert!(lossy.ends_with('b'));
        assert!(lossy.contains('\u{fffd}'));

        let long = vec![b'x'; ERROR_BODY_LIMIT + 500];
        let snippet = body_snippet(&long);
        assert!(snippet.ends_with('…'));
        assert_eq!(
            snippet.chars().filter(|ch| *ch == 'x').count(),
            ERROR_BODY_LIMIT
        );
        assert!(snippet.len() <= ERROR_BODY_LIMIT + '…'.len_utf8());
    }

    #[test]
    fn decode_helpers_validate_json_and_cap_errors() {
        let value: Value = decode_json(&Bytes::from_static(br#"{"ok":true}"#)).unwrap();
        assert_eq!(value["ok"], Value::Bool(true));
        assert_eq!(
            decode_value(&Bytes::from_static(b" \n\t")).unwrap(),
            Value::Null
        );

        let broken = format!("{{\"x\": {}", "y".repeat(ERROR_BODY_LIMIT + 100));
        let error = decode_json::<Value>(&Bytes::from(broken))
            .unwrap_err()
            .to_string();
        assert!(error.contains("line 1 column"), "{error}");
        assert!(error.contains('…'), "{error}");
        assert!(error.len() < ERROR_BODY_LIMIT + 300, "{}", error.len());
    }

    #[test]
    fn retry_after_parses_seconds_http_dates_and_rejects_invalid() {
        let now = DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(parse_retry_after("3", now), Some(Duration::from_secs(3)));
        assert_eq!(parse_retry_after("120", now), Some(Duration::from_secs(10)));
        assert_eq!(parse_retry_after("0", now), Some(Duration::ZERO));
        assert_eq!(
            parse_retry_after("Wed, 01 Jan 2025 00:00:05 GMT", now),
            Some(Duration::from_secs(5))
        );
        assert_eq!(
            parse_retry_after("Wed, 01 Jan 2025 00:01:00 GMT", now),
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            parse_retry_after("Tue, 31 Dec 2024 23:59:55 GMT", now),
            Some(Duration::ZERO)
        );
        assert_eq!(parse_retry_after("not-a-delay", now), None);
        assert_eq!(parse_retry_after("", now), None);
    }

    #[test]
    fn retry_delay_uses_base_backoff_and_honors_retry_after() {
        assert_eq!(retry_delay(0, None), Duration::from_millis(400));
        assert_eq!(retry_delay(1, None), Duration::from_millis(800));
        assert_eq!(
            retry_delay(0, Some(Duration::from_secs(3))),
            Duration::from_secs(3)
        );
        assert_eq!(
            retry_delay(0, Some(Duration::from_secs(30))),
            Duration::from_secs(10)
        );
    }

    #[test]
    fn upload_concurrency_clamps_between_one_and_four() {
        assert_eq!(upload_concurrency(0, 10), 1);
        assert_eq!(upload_concurrency(1, 10), 1);
        assert_eq!(upload_concurrency(3, 10), 3);
        assert_eq!(upload_concurrency(10, 10), 4);
        assert_eq!(upload_concurrency(4, 2), 2);
        assert_eq!(upload_concurrency(4, 0), 0);
    }

    #[test]
    fn preprocess_poll_and_done_decode_typed_fields() {
        let poll: PreprocessPoll = serde_json::from_str(
            r#"{"state":"preprocessing","preprocessId":"p-1","failReason":"later","unused":true}"#,
        )
        .unwrap();
        assert_eq!(poll.state.as_deref(), Some("preprocessing"));
        assert_eq!(poll.id.as_deref(), Some("p-1"));
        assert_eq!(poll.fail_reason.as_deref(), Some("later"));

        let done: PreprocessDone = serde_json::from_str(
            r#"{"state":"success","failReason":null,"resultDiffs":[{"hash":"abc","bytes":3,"isUploaded":false,"extra":1}]}"#,
        )
        .unwrap();
        assert_eq!(done.result_diffs.len(), 1);
        assert_eq!(done.result_diffs[0].hash, "abc");
        assert_eq!(done.result_diffs[0].bytes, 3);
        assert!(!done.result_diffs[0].is_uploaded);
    }

    #[tokio::test]
    async fn builder_errors_are_not_retryable_and_omit_urls() {
        let error = reqwest::Client::new()
            .get("ftp://example.invalid/secret-token?key=abc")
            .send()
            .await
            .unwrap_err();
        assert!(error.is_builder());
        let failure = reqwest_failure(error, "test");
        assert!(!failure.retryable);
        assert!(failure.retry_after.is_none());
        let display = failure.error.to_string();
        assert!(!display.contains("secret-token"), "{display}");
        assert!(!display.contains("example.invalid"), "{display}");
    }
}
