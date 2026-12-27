//! Invidious API client, ported from `src/renderer/helpers/api/invidious.js`
//! and its helpers (`invidious-feed-parsers.js`, `invidious-channel-videos.js`,
//! `invidious-comments.js`, `invidious-playlists.js`, `invidiousErrors.js`,
//! `invidious-image-url.js`).
//!
//! Responses stay `serde_json::Value`: the renderer consumes the instance's
//! JSON shape directly, and the parsers below only rewrite the fields the
//! JavaScript rewrites, preserving everything else.
//!
//! The Yattee backend that shares `invidious.js` is not ported here; it lives
//! in `yattee.js` and was outside this module's sources. There is no Invidious
//! trending endpoint in the sources either, only `popular`.
//!
//! Transport is a local trait until `crate::http` lands; the coordinator
//! merges it with that module's `Transport`/`HttpError`.

use std::collections::HashSet;
use std::fmt;

use serde_json::{json, Map, Value};

/// Minimal HTTP transport the client needs. One GET that parses JSON.
///
/// The error split mirrors what `invidiousAPICall` distinguishes in JS:
/// a rejected `fetch`, a non-OK response (with its JSON body when it has
/// one), and an OK response whose body is not JSON.
pub trait Transport {
    fn get_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> std::result::Result<Value, HttpError>;
}

#[derive(Clone, PartialEq)]
pub enum HttpError {
    /// `fetch` rejected: DNS, connection, CORS. The JS `TypeError` case.
    Network(String),
    /// The request was cancelled (`AbortError`).
    Aborted,
    /// Non-2xx response. `json` is the parsed body when it was JSON;
    /// Invidious reports API errors that way even on error statuses.
    Status { status: u16, json: Option<Value> },
    /// 2xx response whose body is not JSON, e.g. a bot-check page.
    InvalidJson(String),
}

/// Redacted: causes can echo the request URL (instance credentials
/// included) and the error body is instance-supplied JSON, so
/// `Debug` reports only the variant and status.
impl fmt::Debug for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::Network(_) => f.debug_tuple("Network").field(&"<redacted>").finish(),
            HttpError::Aborted => f.write_str("Aborted"),
            HttpError::Status { status, json } => f
                .debug_struct("Status")
                .field("status", status)
                .field("json", &json.as_ref().map(|_| "<redacted>"))
                .finish(),
            HttpError::InvalidJson(_) => f.debug_tuple("InvalidJson").field(&"<redacted>").finish(),
        }
    }
}

/// Errors as the renderer surfaces them. `message_key` gives the i18n key the
/// JS builds the message from; `instance` and `status` are its parameters.
#[derive(Clone, PartialEq)]
pub enum InvidiousError {
    /// No instance configured (`Invidious.Errors.Not configured`).
    NotConfigured {
        instance: String,
    },
    /// Fetch failed (`Invidious.Errors.Unreachable`, or the `Web` variant).
    Unreachable {
        instance: String,
        cause: String,
    },
    /// Non-OK response without a JSON error payload
    /// (`Invidious.Errors.Server error`).
    ServerError {
        instance: String,
        status: u16,
    },
    /// OK response that is not JSON (`Invidious.Errors.Invalid response`).
    InvalidResponse {
        instance: String,
        cause: String,
    },
    /// The instance's own `error` field, shown as-is.
    Api(String),
    Aborted,
}

/// Redacted: the instance URL can carry credentials (userinfo, a
/// secret path prefix, a query token) and causes can echo it, so
/// `Debug` reports only the variant and status. The values
/// themselves are unchanged for `message_key` parameters.
impl fmt::Debug for InvidiousError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InvidiousError::NotConfigured { .. } => f
                .debug_struct("NotConfigured")
                .field("instance", &"<redacted>")
                .finish(),
            InvidiousError::Unreachable { .. } => f
                .debug_struct("Unreachable")
                .field("instance", &"<redacted>")
                .field("cause", &"<redacted>")
                .finish(),
            InvidiousError::ServerError { status, .. } => f
                .debug_struct("ServerError")
                .field("instance", &"<redacted>")
                .field("status", status)
                .finish(),
            InvidiousError::InvalidResponse { .. } => f
                .debug_struct("InvalidResponse")
                .field("instance", &"<redacted>")
                .field("cause", &"<redacted>")
                .finish(),
            InvidiousError::Api(_) => f.debug_tuple("Api").field(&"<redacted>").finish(),
            InvidiousError::Aborted => f.write_str("Aborted"),
        }
    }
}

/// Scheme and host of an instance URL for `Display`: userinfo, path,
/// query, and fragment can all carry credentials, so they never
/// print. Anything that is not an absolute URL prints redacted.
fn instance_origin(instance: &str) -> String {
    let Some((origin, _)) = split_origin(instance) else {
        return "<redacted>".to_string();
    };
    let Some((scheme, authority)) = origin.split_once("://") else {
        return "<redacted>".to_string();
    };
    let host = authority.rsplit('@').next().unwrap_or(authority);
    if host.is_empty() {
        return "<redacted>".to_string();
    }
    format!("{scheme}://{host}")
}

impl InvidiousError {
    pub fn message_key(&self, is_web: bool) -> &'static str {
        match self {
            InvidiousError::NotConfigured { .. } => "Invidious.Errors.Not configured",
            InvidiousError::Unreachable { .. } if is_web => "Invidious.Errors.Unreachable Web",
            InvidiousError::Unreachable { .. } => "Invidious.Errors.Unreachable",
            InvidiousError::ServerError { .. } => "Invidious.Errors.Server error",
            InvidiousError::InvalidResponse { .. } => "Invidious.Errors.Invalid response",
            InvidiousError::Api(_) | InvidiousError::Aborted => "",
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            InvidiousError::ServerError { status, .. } => Some(*status),
            _ => None,
        }
    }
}

impl fmt::Display for InvidiousError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InvidiousError::NotConfigured { .. } => write!(f, "no Invidious instance configured"),
            // Only the instance origin prints, and the cause never
            // does: both can carry the instance's credentials. The
            // `Api` message stays as-is; the renderer shows it, and
            // callers match on its text.
            InvidiousError::Unreachable { instance, .. } => {
                write!(f, "instance {} unreachable", instance_origin(instance))
            }
            InvidiousError::ServerError { instance, status } => {
                write!(
                    f,
                    "instance {} answered HTTP {status}",
                    instance_origin(instance)
                )
            }
            InvidiousError::InvalidResponse { instance, .. } => {
                write!(
                    f,
                    "instance {} sent a non-JSON response",
                    instance_origin(instance)
                )
            }
            InvidiousError::Api(message) => write!(f, "{message}"),
            InvidiousError::Aborted => write!(f, "request aborted"),
        }
    }
}

impl std::error::Error for InvidiousError {}

pub type Result<T> = std::result::Result<T, InvidiousError>;

/// `isFailedChannelLookup`: the lookup failed before the server could say
/// whether the channel exists, so another backend may still find it. The
/// API's own errors mean there is no channel.
pub fn is_failed_channel_lookup(error: &InvidiousError) -> bool {
    match error {
        // Wrapped fetch/parse failures carry a `cause` in JS.
        InvidiousError::Unreachable { .. } | InvidiousError::InvalidResponse { .. } => true,
        InvidiousError::Aborted => true,
        InvidiousError::ServerError { status, .. } => *status != 400 && *status != 404,
        InvidiousError::NotConfigured { .. } | InvidiousError::Api(_) => false,
    }
}

pub struct InvidiousClient<T: Transport> {
    transport: T,
    /// Instance base URL without a trailing slash; may carry a path prefix.
    instance_url: String,
    /// Full `Authorization` header value for this instance, if any. The JS
    /// re-checks that the request URL belongs to the server that owns the
    /// credentials; this client is bound to one instance, so it always sends.
    authorization: Option<String>,
    /// Whether the instance proxies YouTube images (Yattee servers don't).
    proxy_images: bool,
}

impl<T: Transport> InvidiousClient<T> {
    pub fn new(transport: T, instance_url: &str) -> Self {
        InvidiousClient {
            transport,
            instance_url: instance_url.trim_end_matches('/').to_string(),
            authorization: None,
            proxy_images: true,
        }
    }

    pub fn with_authorization(mut self, authorization: Option<String>) -> Self {
        self.authorization = authorization;
        self
    }

    pub fn with_proxy_images(mut self, proxy_images: bool) -> Self {
        self.proxy_images = proxy_images;
        self
    }

    pub fn instance_url(&self) -> &str {
        &self.instance_url
    }

    fn headers(&self) -> Vec<(&str, &str)> {
        match &self.authorization {
            Some(value) => vec![("Authorization", value.as_str())],
            None => Vec::new(),
        }
    }

    /// `invidiousAPICall`: builds `{instance}/api/v1/{resource}/{id}` plus an
    /// optional sub-resource and query, then maps transport failures and the
    /// instance's `error` field the way the JS does. The trailing `?` and the
    /// slash after an empty id are kept, matching the JS URL exactly.
    fn api_call(
        &self,
        resource: &str,
        id: &str,
        sub_resource: Option<&str>,
        params: &[(&str, String)],
    ) -> Result<Value> {
        if self.instance_url.is_empty() {
            return Err(InvidiousError::NotConfigured {
                instance: self.instance_url.clone(),
            });
        }
        // The id is one path segment; a supplied id carrying
        // `../` or encoded separators must not walk the request
        // (with its Authorization header) to another endpoint.
        let mut url = format!(
            "{}/api/v1/{resource}/{}",
            self.instance_url,
            encode_path_segment(id)
        );
        if let Some(sub) = sub_resource {
            url.push('/');
            url.push_str(sub);
        }
        url.push('?');
        url.push_str(&encode_params(params));

        let json = match self.transport.get_json(&url, &self.headers()) {
            Ok(json) => json,
            // Non-OK with a JSON body: the JS returns the body and lets the
            // `error` check below decide.
            Err(HttpError::Status {
                json: Some(json), ..
            }) => json,
            Err(HttpError::Status { status, json: None }) => {
                return Err(InvidiousError::ServerError {
                    instance: self.instance_url.clone(),
                    status,
                });
            }
            Err(HttpError::Network(cause)) => {
                return Err(InvidiousError::Unreachable {
                    instance: self.instance_url.clone(),
                    cause,
                });
            }
            Err(HttpError::InvalidJson(cause)) => {
                return Err(InvidiousError::InvalidResponse {
                    instance: self.instance_url.clone(),
                    cause,
                });
            }
            Err(HttpError::Aborted) => return Err(InvidiousError::Aborted),
        };

        // JS `if (data.error)`: null/""/false/0 are not errors.
        if let Some(error) = json.get("error").filter(|error| {
            !error.is_null()
                && error.as_str() != Some("")
                && error.as_bool() != Some(false)
                && error.as_f64() != Some(0.0)
        }) {
            // An empty community tab is not an error worth showing.
            // https://github.com/iv-org/invidious/issues/3814
            if error.as_str() == Some("This channel hasn't posted yet") {
                return Ok(json!({ "comments": [] }));
            }
            return Err(InvidiousError::Api(match error {
                Value::String(message) => message.clone(),
                other => other.to_string(),
            }));
        }
        Ok(json)
    }

    /// Direct fetch for the helpers that bypass `invidiousAPICall` in JS
    /// (history metadata, category, availability). Their JS error handling
    /// differs per caller, so this returns the raw transport result.
    fn direct_get(&self, path_and_query: &str) -> std::result::Result<Value, HttpError> {
        let url = format!("{}{path_and_query}", self.instance_url);
        self.transport.get_json(&url, &self.headers())
    }

    fn map_direct_error(&self, error: HttpError) -> InvidiousError {
        match error {
            HttpError::Network(cause) => InvidiousError::Unreachable {
                instance: self.instance_url.clone(),
                cause,
            },
            HttpError::InvalidJson(cause) => InvidiousError::InvalidResponse {
                instance: self.instance_url.clone(),
                cause,
            },
            HttpError::Status { status, .. } => InvidiousError::ServerError {
                instance: self.instance_url.clone(),
                status,
            },
            HttpError::Aborted => InvidiousError::Aborted,
        }
    }

    /// `getProxyUrl`: route a stream URL through the instance.
    pub fn proxy_url(&self, uri: &str) -> String {
        let Some((origin, rest)) = split_origin(uri) else {
            return uri.to_string();
        };
        let pathname = rest.split(['?', '#']).next().unwrap_or("");
        // Instances can be served under a path, so the origin alone does not
        // show whether the URL already goes through the instance.
        if origin == self.instance_url
            || format!("{origin}{pathname}").starts_with(&format!("{}/", self.instance_url))
        {
            return uri.to_string();
        }
        let mut url = uri.to_string();
        if !query_has_param(uri, "host") {
            // Invidious requires the host param filled with the stream origin.
            // `URL.origin` in the JS drops userinfo; the string origin
            // here keeps it, and it must not ride into the `host`
            // parameter sent to (and logged by) the instance. A
            // password containing `&` would otherwise inject extra
            // query parameters.
            let host = origin.strip_prefix("https://").unwrap_or(origin);
            let host = encode_path_segment(host.rsplit('@').next().unwrap_or(host));
            let separator = if uri.contains('?') { '&' } else { '?' };
            // URLSearchParams appends before any fragment.
            match url.find('#') {
                Some(hash) => url.insert_str(hash, &format!("{separator}host={host}")),
                None => url.push_str(&format!("{separator}host={host}")),
            }
        }
        url.replacen(origin, &self.instance_url, 1)
    }

    pub fn resolve_url(&self, url: &str) -> Result<Value> {
        self.api_call("resolveurl", "", None, &[("url", url.to_string())])
    }

    /// Channel ID for a channel URL (usernames and handles), or `None` when
    /// the address has no channel. With `throw_on_request_failure`, a lookup
    /// that failed before the server could answer propagates instead.
    pub fn get_channel_id(
        &self,
        url: &str,
        throw_on_request_failure: bool,
    ) -> Result<Option<String>> {
        match self.resolve_url(url) {
            Ok(response) => {
                if response.get("pageType").and_then(Value::as_str) == Some("WEB_PAGE_TYPE_CHANNEL")
                {
                    Ok(response
                        .get("ucid")
                        .and_then(Value::as_str)
                        .map(str::to_string))
                } else {
                    Ok(None)
                }
            }
            Err(error) => {
                if error == InvidiousError::Aborted
                    || (throw_on_request_failure && is_failed_channel_lookup(&error))
                {
                    Err(error)
                } else {
                    Ok(None)
                }
            }
        }
    }

    pub fn get_channel_info(&self, channel_id: &str) -> Result<Value> {
        let mut channel = self.api_call("channels", channel_id, None, &[])?;
        if let Some(tabs) = channel.get_mut("tabs").and_then(Value::as_array_mut) {
            for tab in tabs.iter_mut() {
                match tab.as_str() {
                    Some("streams") => *tab = json!("live"),
                    Some("posts") => *tab = json!("community"),
                    _ => {}
                }
            }
        }
        Ok(channel)
    }

    fn channel_tab(
        &self,
        tab: &str,
        channel_id: &str,
        continuation: Option<&str>,
        sort_by: Option<&str>,
    ) -> Result<Value> {
        let mut params = Vec::new();
        if let Some(continuation) = continuation.filter(|c| !c.is_empty()) {
            params.push(("continuation", continuation.to_string()));
        }
        if let Some(sort_by) = sort_by.filter(|s| !s.is_empty()) {
            params.push(("sort_by", sort_by.to_string()));
        }
        self.api_call("channels", channel_id, Some(tab), &params)
    }

    pub fn get_channel_videos(
        &self,
        channel_id: &str,
        sort_by: Option<&str>,
        continuation: Option<&str>,
        enrich_publication_dates: bool,
        now_ms: i64,
    ) -> Result<Value> {
        let mut response = self.channel_tab("videos", channel_id, continuation, sort_by)?;
        if let Some(videos) = response.get_mut("videos").and_then(Value::as_array_mut) {
            normalize_many_video_attributes(videos, Some(channel_id));
            set_multiple_published_timestamps(videos, now_ms);
            if enrich_publication_dates {
                let enriched = enrich_fallback_publication_dates(videos, now_ms, |video_id| {
                    self.get_video_information(video_id)
                });
                *videos = enriched;
            }
        }
        Ok(response)
    }

    pub fn get_channel_shorts(
        &self,
        channel_id: &str,
        sort_by: Option<&str>,
        continuation: Option<&str>,
    ) -> Result<Value> {
        let mut response = self.channel_tab("shorts", channel_id, continuation, sort_by)?;
        if let Some(videos) = response.get_mut("videos").and_then(Value::as_array_mut) {
            mark_shorts(videos);
        }
        Ok(response)
    }

    pub fn get_channel_live(
        &self,
        channel_id: &str,
        sort_by: Option<&str>,
        continuation: Option<&str>,
        now_ms: i64,
    ) -> Result<Value> {
        let mut response = self.channel_tab("streams", channel_id, continuation, sort_by)?;
        if let Some(videos) = response.get_mut("videos").and_then(Value::as_array_mut) {
            normalize_many_video_attributes(videos, Some(channel_id));
            set_multiple_published_timestamps(videos, now_ms);
        }
        Ok(response)
    }

    pub fn get_channel_playlists(
        &self,
        channel_id: &str,
        sort_by: Option<&str>,
        continuation: Option<&str>,
    ) -> Result<Value> {
        self.channel_tab("playlists", channel_id, continuation, sort_by)
    }

    fn channel_playlist_tab(
        &self,
        tab: &str,
        flag: &str,
        channel_id: &str,
        continuation: Option<&str>,
    ) -> Result<Value> {
        let mut response = self.channel_tab(tab, channel_id, continuation, None)?;
        if let Some(playlists) = response.get_mut("playlists").and_then(Value::as_array_mut) {
            for playlist in playlists.iter_mut() {
                if let Some(object) = playlist.as_object_mut() {
                    object.insert(flag.to_string(), json!(true));
                }
            }
        }
        Ok(response)
    }

    pub fn get_channel_releases(
        &self,
        channel_id: &str,
        continuation: Option<&str>,
    ) -> Result<Value> {
        self.channel_playlist_tab("releases", "isAlbum", channel_id, continuation)
    }

    pub fn get_channel_podcasts(
        &self,
        channel_id: &str,
        continuation: Option<&str>,
    ) -> Result<Value> {
        self.channel_playlist_tab("podcasts", "isPodcast", channel_id, continuation)
    }

    pub fn get_channel_courses(
        &self,
        channel_id: &str,
        continuation: Option<&str>,
    ) -> Result<Value> {
        self.channel_playlist_tab("courses", "isCourse", channel_id, continuation)
    }

    pub fn get_channel_shows(&self, channel_id: &str, continuation: Option<&str>) -> Result<Value> {
        self.channel_playlist_tab("shows", "isShow", channel_id, continuation)
    }

    pub fn search_channel(
        &self,
        channel_id: &str,
        query: &str,
        page: u32,
        now_ms: i64,
    ) -> Result<Value> {
        let mut response = self.api_call(
            "channels",
            channel_id,
            Some("search"),
            &[("q", query.to_string()), ("page", page.to_string())],
        )?;
        if let Some(items) = response.as_array_mut() {
            for item in items.iter_mut() {
                if item.get("type").and_then(Value::as_str) == Some("video") {
                    normalize_one_video_attributes(item, Some(channel_id));
                    set_published_timestamp(item, now_ms);
                }
            }
        }
        Ok(response)
    }

    pub fn get_playlist_info(
        &self,
        playlist_id: &str,
        page: Option<u32>,
        now_ms: i64,
    ) -> Result<Value> {
        let params: Vec<(&str, String)> = match page {
            Some(page) => vec![("page", page.to_string())],
            None => Vec::new(),
        };
        let mut playlist = self.api_call("playlists", playlist_id, None, &params)?;
        parse_playlist_info(&mut playlist, now_ms);
        Ok(playlist)
    }

    /// Only the related-videos metadata, tagged `type: "video"`.
    pub fn get_related_videos(&self, video_id: &str, now_ms: i64) -> Result<Vec<Value>> {
        let response = self.api_call(
            "videos",
            video_id,
            None,
            &[("fields", "recommendedVideos".to_string())],
        )?;
        let mut videos = response
            .get("recommendedVideos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        normalize_many_video_attributes(&mut videos, None);
        set_multiple_published_timestamps(&mut videos, now_ms);
        for video in videos.iter_mut() {
            if let Some(object) = video.as_object_mut() {
                object.insert("type".to_string(), json!("video"));
            }
        }
        Ok(videos)
    }

    /// Streams for a muted preview; empty for live/upcoming/post-live-DVR.
    pub fn get_preview_formats(&self, video_id: &str) -> Result<Vec<Value>> {
        let response = self.api_call(
            "videos",
            video_id,
            None,
            &[(
                "fields",
                "videoId,liveNow,isUpcoming,isPostLiveDvr,adaptiveFormats,formatStreams"
                    .to_string(),
            )],
        )?;
        let flag = |name: &str| response.get(name).and_then(Value::as_bool) == Some(true);
        if response.get("videoId").and_then(Value::as_str) != Some(video_id)
            || flag("liveNow")
            || flag("isUpcoming")
            || flag("isPostLiveDvr")
        {
            return Ok(Vec::new());
        }
        let mut formats = Vec::new();
        for field in ["adaptiveFormats", "formatStreams"] {
            if let Some(items) = response.get(field).and_then(Value::as_array) {
                formats.extend(items.iter().cloned());
            }
        }
        Ok(formats)
    }

    pub fn get_video_information(&self, video_id: &str) -> Result<Value> {
        let mut video = self.api_call("videos", video_id, None, &[])?;
        // Invidious reports false when YouTube omits the player microformat,
        // which also supplies the category and allowed regions.
        // Age-restricted videos fail outright. `musicMediaType` classification
        // lives in `player/musicMediaType.js`, outside this module's sources.
        let no_microformat = video.get("isFamilyFriendly").and_then(Value::as_bool) == Some(false)
            && video
                .get("genre")
                .map(|genre| genre.as_str() == Some("") || genre.is_null())
                .unwrap_or(true)
            && video
                .get("allowedRegions")
                .and_then(Value::as_array)
                .map(|regions| regions.is_empty())
                .unwrap_or(true);
        if no_microformat {
            if let Some(object) = video.as_object_mut() {
                object.insert("isFamilyFriendly".to_string(), Value::Null);
            }
        }
        Ok(video)
    }

    /// Returns the raw response and the renderer's parsed comment shape.
    pub fn get_comments(
        &self,
        video_id: &str,
        continuation: Option<&str>,
        sort_newest: bool,
        now_ms: i64,
    ) -> Result<(Value, Vec<Value>)> {
        let response = self.api_call(
            "comments",
            video_id,
            None,
            &[
                ("continuation", continuation.unwrap_or("").to_string()),
                (
                    "sort_by",
                    if sort_newest { "new" } else { "top" }.to_string(),
                ),
            ],
        )?;
        let comment_data = self.parse_comment_data(&response, now_ms);
        Ok((response, comment_data))
    }

    pub fn get_comment_replies(
        &self,
        video_id: &str,
        reply_token: &str,
        now_ms: i64,
    ) -> Result<(Vec<Value>, Option<Value>)> {
        let response = self.api_call(
            "comments",
            video_id,
            None,
            &[("continuation", reply_token.to_string())],
        )?;
        let continuation = response.get("continuation").cloned();
        Ok((self.parse_comment_data(&response, now_ms), continuation))
    }

    fn parse_comment_data(&self, response: &Value, now_ms: i64) -> Vec<Value> {
        parse_comment_data(response, &self.instance_url, self.proxy_images, now_ms)
    }

    pub fn get_search_suggestions(&self, query: &str) -> Result<Value> {
        self.api_call("search/suggestions", "", None, &[("q", query.to_string())])
    }

    pub fn get_popular_feed(&self, now_ms: i64) -> Result<Vec<Value>> {
        let response = self.api_call("popular", "", None, &[])?;
        Ok(parse_popular_feed(&response, now_ms))
    }

    pub fn get_search_results(
        &self,
        query: &str,
        page: u32,
        settings: &SearchSettings,
        now_ms: i64,
    ) -> Result<SearchResults> {
        let response = self.api_call(
            "search",
            "",
            None,
            &[
                ("q", query.to_string()),
                ("page", page.to_string()),
                (
                    "sort",
                    if settings.prioritize == "popularity" {
                        "views".to_string()
                    } else {
                        settings.prioritize.clone()
                    },
                ),
                ("date", settings.time.clone()),
                ("duration", duration_param(&settings.duration).to_string()),
                ("type", settings.result_type.clone()),
                ("features", settings.features.join(",")),
            ],
        )?;
        Ok(parse_search_results(&response, now_ms))
    }

    pub fn get_community_posts(
        &self,
        channel_id: &str,
        continuation: Option<&str>,
        now_ms: i64,
    ) -> Result<(Vec<Value>, Option<Value>)> {
        let params: Vec<(&str, String)> = match continuation.filter(|c| !c.is_empty()) {
            Some(continuation) => vec![("continuation", continuation.to_string())],
            None => Vec::new(),
        };
        let response = self.api_call("channels", channel_id, Some("community"), &params)?;
        let posts = response
            .get("comments")
            .and_then(Value::as_array)
            .map(|comments| {
                comments
                    .iter()
                    .map(|post| {
                        parse_community_data(post, &self.instance_url, self.proxy_images, now_ms)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok((posts, response.get("continuation").cloned()))
    }

    /// One community post, or `None` when it was deleted or never existed.
    /// `author_id` is resolved from the post URL when missing.
    pub fn get_community_post(
        &self,
        post_id: &str,
        author_id: Option<&str>,
        now_ms: i64,
    ) -> Result<Option<Value>> {
        let author_id = match author_id {
            Some(author_id) => Some(author_id.to_string()),
            None => match self.resolve_url(&format!("https://www.youtube.com/post/{post_id}")) {
                Ok(response) => response
                    .get("ucid")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                Err(error) => {
                    // YouTube cannot resolve deleted/nonexistent post links.
                    if error.to_string().contains("returned status code 404") {
                        return Ok(None);
                    }
                    return Err(error);
                }
            },
        };
        let params: Vec<(&str, String)> = match &author_id {
            Some(author_id) => vec![("ucid", author_id.clone())],
            None => Vec::new(),
        };
        let response = self.api_call("post", post_id, None, &params)?;
        let first = response
            .get("comments")
            .and_then(Value::as_array)
            .and_then(|comments| comments.first())
            .cloned()
            .unwrap_or(Value::Null);
        let mut post = parse_community_data(&first, &self.instance_url, self.proxy_images, now_ms);
        if let Some(object) = post.as_object_mut() {
            // Instances that can't read the author from the post's link
            // resolve it themselves and report it on the response.
            let resolved = author_id
                .map(Value::String)
                .or_else(|| response.get("authorId").cloned())
                .unwrap_or(Value::Null);
            object.insert("authorId".to_string(), resolved);
        }
        Ok(Some(post))
    }

    pub fn get_community_post_comments(
        &self,
        post_id: &str,
        author_id: &str,
        now_ms: i64,
    ) -> Result<(Value, Vec<Value>)> {
        let response = self.api_call(
            "post",
            post_id,
            Some("comments"),
            &[("ucid", author_id.to_string())],
        )?;
        let comment_data = self.parse_comment_data(&response, now_ms);
        Ok((response, comment_data))
    }

    pub fn get_community_post_comment_replies(
        &self,
        post_id: &str,
        reply_token: &str,
        author_id: &str,
        now_ms: i64,
    ) -> Result<(Vec<Value>, Option<Value>)> {
        let response = self.api_call(
            "post",
            post_id,
            Some("comments"),
            &[
                ("ucid", author_id.to_string()),
                ("continuation", reply_token.to_string()),
            ],
        )?;
        let continuation = response.get("continuation").cloned();
        Ok((self.parse_comment_data(&response, now_ms), continuation))
    }

    pub fn get_hashtag(&self, hashtag: &str, page: u32, now_ms: i64) -> Result<Vec<Value>> {
        // The caller passes the decoded tag (the JS view runs
        // `decodeURIComponent` on the route param); `api_call`
        // encodes it as one path segment, so a raw space, `#`,
        // `?`, or `/` cannot split or truncate the URL.
        let response = self.api_call("hashtag", hashtag, None, &[("page", page.to_string())])?;
        let mut results = response
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        normalize_many_video_attributes(&mut results, None);
        set_multiple_published_timestamps(&mut results, now_ms);
        Ok(results)
    }

    /// History-repair metadata. The JS runs `checkHistoryRepairResponse`
    /// (outside this module's sources) over the raw response first.
    pub fn get_history_metadata(&self, video_id: &str) -> Result<Value> {
        let fields =
            "videoId,title,author,authorId,description,lengthSeconds,published,liveNow,isUpcoming";
        let query = encode_params(&[("fields", fields.to_string())]);
        self.direct_get(&format!("/api/v1/videos/{video_id}?{query}"))
            .map_err(|error| self.map_direct_error(error))
    }

    /// The category of a video, such as "Music".
    pub fn get_video_category(&self, video_id: &str) -> Result<String> {
        let response = self
            .direct_get(&format!("/api/v1/videos/{video_id}?fields=genre"))
            .map_err(|error| match error {
                HttpError::Status { status, .. } => {
                    InvidiousError::Api(format!("Category request failed with HTTP {status}"))
                }
                other => self.map_direct_error(other),
            })?;
        match response.get("genre").and_then(Value::as_str) {
            Some(genre) => Ok(genre.to_string()),
            None => Err(InvidiousError::Api(
                "Video category unavailable".to_string(),
            )),
        }
    }

    /// Whether a video exists and is listed. Server and rate-limit failures
    /// say nothing about the video itself, so they throw; 403/404/410 bodies
    /// are returned for the caller to classify.
    pub fn get_video_availability(&self, video_id: &str) -> Result<Value> {
        match self.direct_get(&format!(
            "/api/v1/videos/{video_id}?fields=videoId,isListed"
        )) {
            Ok(json) => Ok(json),
            Err(HttpError::Status {
                status,
                json: Some(json),
            }) if [403, 404, 410].contains(&status) => Ok(json),
            Err(HttpError::Status { status, .. }) => Err(InvidiousError::Api(format!(
                "Availability check failed with HTTP {status}"
            ))),
            Err(other) => Err(self.map_direct_error(other)),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchSettings {
    pub prioritize: String,
    pub time: String,
    pub duration: String,
    pub result_type: String,
    pub features: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub struct SearchResults {
    /// `None` when the instance answered `null`, as the JS reports it.
    pub results: Option<Vec<Value>>,
    pub valid_results_count: usize,
    pub raw_results_count: usize,
}

/// Redacted: result entries are instance-supplied JSON (stream and
/// thumbnail URLs included), so `Debug` reports only their count.
impl fmt::Debug for SearchResults {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchResults")
            .field("results_len", &self.results.as_ref().map(Vec::len))
            .field("valid_results_count", &self.valid_results_count)
            .field("raw_results_count", &self.raw_results_count)
            .finish()
    }
}

fn duration_param(duration: &str) -> &'static str {
    match duration {
        "" => "",
        "under_three_mins" => "short",
        "three_to_twenty_mins" => "medium",
        "over_twenty_mins" => "long",
        // The JS map lookup yields `undefined`, which URLSearchParams
        // stringifies; keep the wire format identical.
        _ => "undefined",
    }
}

/// `URLSearchParams.toString()`: form-urlencoded, space as `+`, only
/// alphanumerics and `* - . _` left literal.
fn encode_params(params: &[(&str, String)]) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", encode_component(key), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Percent-encode one URL path segment: only RFC 3986 unreserved
/// characters stay literal, everything else (space as `%20`, not the
/// query string's `+`) is UTF-8 percent-encoded.
fn encode_path_segment(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Splits `scheme://authority` from the rest of an absolute URL.
fn split_origin(uri: &str) -> Option<(&str, &str)> {
    let scheme_end = uri.find("://")? + 3;
    let rest = &uri[scheme_end..];
    let authority_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some((&uri[..scheme_end + authority_len], &rest[authority_len..]))
}

fn query_has_param(uri: &str, name: &str) -> bool {
    let Some(query) = uri.split('?').nth(1) else {
        return false;
    };
    let query = query.split('#').next().unwrap_or("");
    query
        .split('&')
        .any(|pair| pair.split('=').next() == Some(name))
}

// ---------------------------------------------------------------------------
// Parsers (invidious-feed-parsers.js and friends). All take `now_ms` where
// the JS reads `Date.now()`, so tests are deterministic.
// ---------------------------------------------------------------------------

/// `youtubeImageUrlToInvidious`: route YouTube image hosts through the
/// instance's `/ggpht` proxy. `instance: None` uses the client's instance
/// only when `proxy_images` is on, mirroring the JS closure.
pub fn youtube_image_url_to_invidious(
    url: Option<&str>,
    instance: Option<&str>,
    proxy_images: bool,
) -> Option<String> {
    let url = url?;
    // Can be prefixed with `https://` or `//` (protocol relative).
    let url = match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    };
    let Some(instance) = instance else {
        return Some(url);
    };
    if !proxy_images {
        return Some(url);
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Some(url);
    };
    let host_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..host_len];
    if is_youtube_image_host(host) {
        Some(format!("{instance}/ggpht{}", &rest[host_len..]))
    } else {
        Some(url)
    }
}

/// `^(?:yt[34]\.ggpht\.com|yt3\.googleusercontent\.com|i\d*\.ytimg\.com)$`
fn is_youtube_image_host(host: &str) -> bool {
    if host == "yt3.ggpht.com" || host == "yt4.ggpht.com" || host == "yt3.googleusercontent.com" {
        return true;
    }
    match host.strip_suffix(".ytimg.com") {
        Some(prefix) => prefix.starts_with('i') && prefix[1..].bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

/// `invidiousImageUrlToInvidious`: make relative `/ggpht/` URLs absolute.
pub fn invidious_image_url_to_invidious(url: &str, instance: &str) -> String {
    url.replace("/ggpht/", &format!("{instance}/ggpht/"))
}

fn rewrite_thumbnail_urls(thumbnails: &mut [Value], instance: &str, proxy_images: bool) {
    for thumbnail in thumbnails.iter_mut() {
        if let Some(object) = thumbnail.as_object_mut() {
            if let Some(url) = object.get("url").and_then(Value::as_str) {
                let rewritten =
                    youtube_image_url_to_invidious(Some(url), Some(instance), proxy_images);
                object.insert("url".to_string(), json!(rewritten));
            }
        }
    }
}

pub fn normalize_one_video_attributes(video: &mut Value, fallback_author_id: Option<&str>) {
    let Some(object) = video.as_object_mut() else {
        return;
    };
    if object.get("authorId").and_then(Value::as_str) == Some("") {
        object.insert(
            "authorId".to_string(),
            fallback_author_id
                .map(|id| json!(id))
                .unwrap_or(Value::Null),
        );
    }
    let is_premiere = object.get("liveNow").and_then(Value::as_bool) == Some(true)
        && object
            .get("premiereTimestamp")
            .and_then(Value::as_f64)
            .map(|timestamp| timestamp > 0.0)
            .unwrap_or(false);
    object.insert("isPremiere".to_string(), json!(is_premiere));
}

pub fn normalize_many_video_attributes(videos: &mut [Value], fallback_author_id: Option<&str>) {
    // An empty fallback means "unknown", reported as null.
    let fallback = fallback_author_id.filter(|id| !id.is_empty());
    for video in videos.iter_mut() {
        normalize_one_video_attributes(video, fallback);
    }
}

pub fn set_published_timestamp(video: &mut Value, now_ms: i64) {
    let Some(object) = video.as_object_mut() else {
        return;
    };
    if object.get("liveNow").and_then(Value::as_bool) == Some(true) {
        object.insert("published".to_string(), json!(now_ms));
    } else if object.get("isUpcoming").and_then(Value::as_bool) == Some(true) {
        // Invidious reports the time it parsed the page for upcoming entries,
        // not their announcement, so the feed tracks the premiere time.
        let premiere = object
            .get("premiereTimestamp")
            .and_then(Value::as_f64)
            .map(seconds_to_ms);
        object.insert("published".to_string(), premiere.unwrap_or(Value::Null));
    } else if let Some(published) = object.get("published").and_then(Value::as_f64) {
        object.insert("published".to_string(), seconds_to_ms(published));
    }
}

pub fn set_multiple_published_timestamps(videos: &mut [Value], now_ms: i64) {
    for video in videos.iter_mut() {
        set_published_timestamp(video, now_ms);
    }
}

fn seconds_to_ms(seconds: f64) -> Value {
    let ms = seconds * 1000.0;
    if ms.fract() == 0.0 && ms.abs() < 9_007_199_254_740_992.0 {
        json!(ms as i64)
    } else {
        json!(ms)
    }
}

fn mark_shorts(videos: &mut [Value]) {
    // Workaround for Invidious sending incorrect information:
    // https://github.com/iv-org/invidious/issues/3801
    for video in videos.iter_mut() {
        if let Some(object) = video.as_object_mut() {
            object.insert("isUpcoming".to_string(), json!(false));
            object.insert("isShort".to_string(), json!(true));
            object.remove("published");
            object.remove("premiereTimestamp");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedType {
    Videos,
    Shorts,
    Live,
    Posts,
}

/// Normalizes a raw Invidious channel response fetched by a background
/// worker into the subscription-feed shape.
pub fn normalize_subscription_feed(
    feed_type: FeedType,
    response: &Value,
    channel_id: &str,
    instance: &str,
    proxy_images: bool,
    now_ms: i64,
) -> Vec<Value> {
    if feed_type == FeedType::Posts {
        return response
            .get("comments")
            .and_then(Value::as_array)
            .map(|comments| {
                comments
                    .iter()
                    .map(|post| parse_community_data(post, instance, proxy_images, now_ms))
                    .collect()
            })
            .unwrap_or_default();
    }
    let mut videos = response
        .get("videos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if feed_type == FeedType::Shorts {
        mark_shorts(&mut videos);
    } else {
        normalize_many_video_attributes(&mut videos, Some(channel_id));
        set_multiple_published_timestamps(&mut videos, now_ms);
    }
    videos
}

/// `parseInvidiousCommunityData`.
pub fn parse_community_data(
    data: &Value,
    instance: &str,
    proxy_images: bool,
    now_ms: i64,
) -> Value {
    let mut author_thumbnails = data
        .get("authorThumbnails")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rewrite_thumbnail_urls(&mut author_thumbnails, instance, proxy_images);
    json!({
        // use #/ to support channel YT links.
        "postText": data.get("contentHtml").and_then(Value::as_str)
            .unwrap_or("").replace("href=\"/", "href=\"#/"),
        "postId": data.get("commentId").cloned().unwrap_or(Value::Null),
        "authorThumbnails": author_thumbnails,
        "publishedTime": calculate_published_date(
            data.get("publishedText").and_then(Value::as_str), now_ms),
        "voteCount": data.get("likeCount").cloned().unwrap_or(Value::Null),
        "postContent": parse_community_attachments(
            data.get("attachment"), instance, proxy_images),
        "commentCount": data.get("replyCount").cloned().unwrap_or(Value::Null),
        "authorId": data.get("authorId").cloned().unwrap_or(Value::Null),
        "author": data.get("author").cloned().unwrap_or(Value::Null),
        "type": "community",
    })
}

fn parse_community_attachments(data: Option<&Value>, instance: &str, proxy_images: bool) -> Value {
    let Some(data) = data.filter(|data| !data.is_null()) else {
        return Value::Null;
    };
    // Only seen when a video was made private; not supported on local API.
    if let Some(error) = data.get("error").filter(|error| !error.is_null()) {
        return json!({ "type": "error", "message": error });
    }
    let rewrite_list = |value: Option<&Value>| -> Value {
        let mut thumbnails = value.and_then(Value::as_array).cloned().unwrap_or_default();
        rewrite_thumbnail_urls(&mut thumbnails, instance, proxy_images);
        json!(thumbnails)
    };
    match data.get("type").and_then(Value::as_str) {
        Some("image") => json!({
            "type": "image",
            "content": rewrite_list(data.get("imageThumbnails")),
        }),
        Some("video") => {
            let mut content = data.clone();
            if let Some(object) = content.as_object_mut() {
                if object.contains_key("videoThumbnails") {
                    let rewritten = rewrite_list(object.get("videoThumbnails"));
                    object.insert("videoThumbnails".to_string(), rewritten);
                }
            }
            json!({ "type": "video", "content": content })
        }
        Some("multiImage") => {
            let content: Vec<Value> = data
                .get("images")
                .and_then(Value::as_array)
                .map(|images| images.iter().map(|list| rewrite_list(Some(list))).collect())
                .unwrap_or_default();
            json!({ "type": "multiImage", "content": content })
        }
        Some(kind @ ("poll" | "quiz")) => {
            let choices: Vec<Value> = data
                .get("choices")
                .and_then(Value::as_array)
                .map(|choices| {
                    choices
                        .iter()
                        .map(|choice| {
                            let mut parsed = Map::new();
                            parsed.insert(
                                "text".to_string(),
                                choice.get("text").cloned().unwrap_or(Value::Null),
                            );
                            if kind == "quiz" {
                                parsed.insert(
                                    "isCorrect".to_string(),
                                    choice.get("isCorrect").cloned().unwrap_or(Value::Null),
                                );
                            }
                            parsed.insert(
                                "image".to_string(),
                                choice
                                    .get("image")
                                    .map(|image| rewrite_list(Some(image)))
                                    .unwrap_or(Value::Null),
                            );
                            Value::Object(parsed)
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "type": kind,
                "totalVotes": data.get("totalVotes").cloned().unwrap_or(json!(0)),
                "content": choices,
            })
        }
        Some("playlist") => json!({ "type": "playlist", "content": data }),
        // Unknown type: the JS logs and returns undefined.
        _ => Value::Null,
    }
}

/// English relative-time parsing from `calculatePublishedDate`
/// (`feed-metadata.js`); the localized `parseRelativeTimeSpan` half is not
/// ported, so non-English `publishedText` yields `None` here.
pub fn calculate_published_date(published_text: Option<&str>, now_ms: i64) -> Option<i64> {
    let text = published_text.filter(|text| !text.is_empty())?;
    // /(\d+)\s?([a-z]+)/i
    let bytes = text.as_bytes();
    let start = bytes.iter().position(|b| b.is_ascii_digit())?;
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let amount: i64 = text[start..end].parse().ok()?;
    let mut unit_start = end;
    if unit_start < bytes.len() && bytes[unit_start] == b' ' {
        unit_start += 1;
    }
    let mut unit_end = unit_start;
    while unit_end < bytes.len() && bytes[unit_end].is_ascii_alphabetic() {
        unit_end += 1;
    }
    if unit_end == unit_start {
        return None;
    }
    let unit = text[unit_start..unit_end].to_lowercase();
    let span_ms = if unit.starts_with("second") || unit == "s" {
        amount * 1_000
    } else if unit.starts_with("minute") || unit == "min" || unit == "m" {
        amount * 60_000
    } else if unit.starts_with("hour") || unit == "h" {
        amount * 3_600_000
    } else if unit.starts_with("day") || unit == "d" {
        amount * 86_400_000
    } else if unit.starts_with("week") || unit == "w" {
        amount * 604_800_000
    } else if unit.starts_with("month") || unit == "mo" {
        amount * 2_592_000_000 // 30-day month
    } else if unit.starts_with("year") || unit == "y" {
        amount * 31_556_952_000
    } else {
        return None;
    };
    Some(now_ms - span_ms)
}

/// English `getRelativeTimeFromDate(date, false, true, now)` for comment
/// timestamps. The renderer localizes via `Intl.RelativeTimeFormat`; it can
/// recompute from the `published` field this parser also emits.
pub fn relative_time_from_date(date_ms: i64, now_ms: i64) -> String {
    if date_ms == 0 {
        return String::new();
    }
    let is_future = date_ms > now_ms;
    let mut diff = (now_ms - date_ms).abs() as f64 / 1000.0;
    let mut unit = "second";
    if diff >= 60.0 {
        diff /= 60.0;
        unit = "minute";
    }
    if unit == "minute" && diff >= 60.0 {
        diff /= 60.0;
        unit = "hour";
    }
    if unit == "hour" && diff >= 24.0 {
        diff /= 24.0;
        unit = "day";
    }
    let diff_days = diff;
    if unit == "day" && diff >= 7.0 {
        diff /= 7.0;
        unit = "week";
    }
    if unit == "week" && diff_days >= 30.0 {
        diff = diff_days / 30.0;
        unit = "month";
    }
    if unit == "month" && diff >= 12.0 {
        diff /= 12.0;
        unit = "year";
    }
    let value = diff.floor() as i64;
    if is_future {
        let value = value.max(1);
        format!("in {value} {unit}{}", if value == 1 { "" } else { "s" })
    } else if value == 0 {
        // Intl.RelativeTimeFormat renders 0 seconds as "now" in en.
        "now".to_string()
    } else {
        format!("{value} {unit}{} ago", if value == 1 { "" } else { "s" })
    }
}

/// `getInvidiousCommentAuthorThumbnail`.
pub fn comment_author_thumbnail(comment: &Value) -> Option<String> {
    if let Some(url) = comment
        .get("authorThumbnail")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
    {
        return Some(url.to_string());
    }
    comment
        .get("authorThumbnails")
        .and_then(Value::as_array)
        .and_then(|thumbnails| thumbnails.last())
        .and_then(|thumbnail| thumbnail.get("url"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// `parseInvidiousCommentData`: the shape the comment list renders.
pub fn parse_comment_data(
    response: &Value,
    instance: &str,
    proxy_images: bool,
    now_ms: i64,
) -> Vec<Value> {
    let image = |url: Option<String>| {
        youtube_image_url_to_invidious(url.as_deref(), Some(instance), proxy_images)
    };
    response
        .get("comments")
        .and_then(Value::as_array)
        .map(|comments| {
            comments
                .iter()
                .map(|comment| {
                    let published_ms = comment
                        .get("published")
                        .and_then(Value::as_f64)
                        .map(seconds_to_ms)
                        .unwrap_or(Value::Null);
                    let replies = comment.get("replies");
                    let reply_token = replies
                        .and_then(|replies| replies.get("continuation"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    json!({
                        "id": comment.get("commentId").cloned().unwrap_or(Value::Null),
                        "authorLink": comment.get("authorId").cloned().unwrap_or(Value::Null),
                        "authorId": comment.get("authorId").cloned().unwrap_or(Value::Null),
                        "authorThumb": image(comment_author_thumbnail(comment)),
                        "author": comment.get("author").cloned().unwrap_or(Value::Null),
                        "authorVerified": comment.get("verified").and_then(Value::as_bool) == Some(true),
                        "likes": comment.get("likeCount").cloned().unwrap_or(Value::Null),
                        "text": linkify(&invidious_image_url_to_invidious(
                            comment.get("contentHtml").and_then(Value::as_str).unwrap_or(""),
                            instance)),
                        "translationText": comment.get("content").cloned().unwrap_or(Value::Null),
                        "dataType": "invidious",
                        "isOwner": comment.get("authorIsChannelOwner").cloned().unwrap_or(Value::Null),
                        "isPinned": comment.get("isPinned").cloned().unwrap_or(Value::Null),
                        "numReplies": replies
                            .and_then(|replies| replies.get("replyCount"))
                            .cloned().unwrap_or(json!(0)),
                        "hasReplyToken": !reply_token.is_null()
                            && reply_token.as_str() != Some(""),
                        "replyToken": if reply_token.is_null() { json!("") } else { reply_token },
                        "showReplies": false,
                        "replies": [],
                        "isHearted": comment.get("creatorHeart").is_some(),
                        // Invidious has no channel avatar for collaboration
                        // videos to fall back on.
                        "creatorThumbnail": image(comment.get("creatorHeart")
                            .and_then(|heart| heart.get("creatorThumbnail"))
                            .and_then(Value::as_str).map(str::to_string))
                            .unwrap_or_default(),
                        "isMember": comment.get("isSponsor").cloned().unwrap_or(Value::Null),
                        "memberIconUrl": image(comment.get("sponsorIconUrl")
                            .and_then(Value::as_str).map(str::to_string)),
                        "time": published_ms.as_i64()
                            .map(|ms| relative_time_from_date(ms, now_ms))
                            .unwrap_or_default(),
                        "published": published_ms,
                        "isEdited": comment.get("isEdited").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Minimal stand-in for the `autolinker` package on comment HTML: wraps bare
/// http(s) URLs outside tags in anchors. Autolinker also handles emails,
/// hashtags and mentions; comment HTML from Invidious already links those.
fn linkify(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(tag_end) = rest.strip_prefix('<').and_then(|_| rest.find('>')) {
            out.push_str(&rest[..=tag_end]);
            rest = &rest[tag_end + 1..];
            continue;
        }
        let next_tag = rest.find('<').unwrap_or(rest.len());
        out.push_str(&linkify_text(&rest[..next_tag]));
        rest = &rest[next_tag..];
    }
    out
}

fn linkify_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let start = ["http://", "https://"]
            .iter()
            .filter_map(|scheme| rest.find(scheme))
            .min();
        let Some(start) = start else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        let url_end = rest[start..]
            .find(|c: char| c.is_whitespace() || c == '<' || c == '"' || c == '\'')
            .map(|offset| start + offset)
            .unwrap_or(rest.len());
        let mut url = &rest[start..url_end];
        // Trailing sentence punctuation is not part of the URL.
        while let Some(stripped) = url.strip_suffix(['.', ',', ';', ':', '!', '?', ')', ']']) {
            if stripped.ends_with("://") {
                break;
            }
            url = stripped;
        }
        out.push_str(&format!("<a href=\"{url}\">{url}</a>"));
        rest = &rest[start + url.len()..];
    }
}

/// Playlist response normalization from `invidiousGetPlaylistInfo`, in place.
pub fn parse_playlist_info(playlist: &mut Value, now_ms: i64) {
    let Some(object) = playlist.as_object_mut() else {
        return;
    };
    let mut videos = object
        .get("videos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let page_video_count = videos.len();
    videos = filter_unavailable_playlist_videos(&videos);
    // RD playlists redirect to /mixes, which returns only title, mixId and
    // videos. Expose the batch as a playlist to page and player alike.
    if let Some(mix_id) = object.get("mixId").filter(|id| !id.is_null()).cloned() {
        let video_count = videos.len();
        object.insert("playlistId".to_string(), mix_id);
        object.insert("author".to_string(), json!(""));
        object.insert("authorId".to_string(), json!(""));
        object.insert("authorThumbnails".to_string(), json!([]));
        object.insert("description".to_string(), json!(""));
        object.insert("descriptionHtml".to_string(), json!(""));
        object.insert("videoCount".to_string(), json!(video_count));
        object.insert("viewCount".to_string(), json!(-1));
        object.insert("updated".to_string(), Value::Null);
    }
    normalize_many_video_attributes(&mut videos, None);
    set_multiple_published_timestamps(&mut videos, now_ms);
    object.insert("pageVideoCount".to_string(), json!(page_video_count));
    object.insert("videos".to_string(), json!(videos));
}

/// Invidious includes unavailable playlist videos with no usable metadata.
/// Filtering them also prevents thumbnail requests that can stall the
/// instance.
pub fn filter_unavailable_playlist_videos(videos: &[Value]) -> Vec<Value> {
    videos
        .iter()
        .filter(|video| {
            !(video.get("title").and_then(Value::as_str) == Some("")
                && video.get("author").and_then(Value::as_str) == Some("")
                && video.get("authorId").map(Value::is_null).unwrap_or(true))
        })
        .cloned()
        .collect()
}

fn playlist_video_identity(video: &Value) -> Option<String> {
    if let Some(index) = video.get("index").and_then(Value::as_i64) {
        if index >= 0 {
            let video_id = video.get("videoId").and_then(Value::as_str).unwrap_or("");
            return Some(format!("index:{index}:video:{video_id}"));
        }
    }
    match video.get("videoId").and_then(Value::as_str) {
        Some(video_id) if !video_id.is_empty() => Some(format!("video:{video_id}")),
        _ => None,
    }
}

/// Invidious playlist pages overlap, so append only entries that have not
/// already appeared. Playlist position is part of the identity because a
/// playlist can intentionally contain the same video more than once.
pub fn merge_playlist_videos(current: &[Value], next: &[Value]) -> Vec<Value> {
    let mut identities: HashSet<String> =
        current.iter().filter_map(playlist_video_identity).collect();
    let mut merged = current.to_vec();
    for video in next {
        match playlist_video_identity(video) {
            None => merged.push(video.clone()),
            Some(identity) => {
                if identities.insert(identity) {
                    merged.push(video.clone());
                }
            }
        }
    }
    merged
}

/// Invidious advances playlist pages by at least 100 positions even though
/// responses may overlap and may contain up to 200 entries.
/// `response_video_count` counts before unavailable entries are filtered.
pub fn has_more_playlist_pages(
    video_count: i64,
    loaded_page: i64,
    loaded_video_count: i64,
    response_video_count: i64,
) -> bool {
    response_video_count > 0 && loaded_video_count < video_count && loaded_page * 100 < video_count
}

const FALLBACK_PUBLICATION_DATE_MAX_AGE_MS: i64 = 5 * 60 * 1000;

/// YouTube sometimes omits publication and view metadata from channel cards.
/// Invidious represents those missing values as the current time and zero
/// views. `published` here is already milliseconds (post-normalization).
pub fn uses_fallback_publication_date(video: &Value, fetched_at_ms: i64) -> bool {
    video.get("liveNow").and_then(Value::as_bool) != Some(true)
        && video.get("isUpcoming").and_then(Value::as_bool) != Some(true)
        && video.get("viewCount").and_then(Value::as_f64) == Some(0.0)
        && video
            .get("published")
            .and_then(Value::as_f64)
            .map(|published| {
                (fetched_at_ms as f64 - published).abs()
                    <= FALLBACK_PUBLICATION_DATE_MAX_AGE_MS as f64
            })
            .unwrap_or(false)
}

/// Fetches exact video metadata only for channel entries using Invidious'
/// fallback. The JS caps concurrent detail fetches at 3 across calls; this
/// synchronous version fetches sequentially, which is stricter.
pub fn enrich_fallback_publication_dates(
    videos: &[Value],
    fetched_at_ms: i64,
    fetch_video_details: impl Fn(&str) -> Result<Value>,
) -> Vec<Value> {
    videos
        .iter()
        .map(|video| {
            if !uses_fallback_publication_date(video, fetched_at_ms) {
                return video.clone();
            }
            let mut fallback = video.clone();
            if let Some(object) = fallback.as_object_mut() {
                object.insert(
                    "isInvidiousPublicationDateFallback".to_string(),
                    json!(true),
                );
            }
            let video_id = video.get("videoId").and_then(Value::as_str).unwrap_or("");
            let Ok(details) = fetch_video_details(video_id) else {
                return fallback;
            };
            let Some(published) = details.get("published").and_then(Value::as_f64) else {
                return fallback;
            };
            let mut enriched = video.clone();
            if let Some(object) = enriched.as_object_mut() {
                object.insert("published".to_string(), seconds_to_ms(published));
                for field in ["publishedText", "viewCount", "viewCountText"] {
                    object.insert(
                        field.to_string(),
                        details.get(field).cloned().unwrap_or(Value::Null),
                    );
                }
                object.insert(
                    "isInvidiousPublicationDateEnriched".to_string(),
                    json!(true),
                );
            }
            enriched
        })
        .collect()
}

/// Popular feed items the renderer can show, timestamps normalized.
pub fn parse_popular_feed(response: &Value, now_ms: i64) -> Vec<Value> {
    let mut items: Vec<Value> = response
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    matches!(
                        item.get("type").and_then(Value::as_str),
                        Some("video" | "shortVideo" | "channel" | "playlist")
                    )
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    for item in items.iter_mut() {
        if matches!(
            item.get("type").and_then(Value::as_str),
            Some("video" | "shortVideo")
        ) {
            normalize_one_video_attributes(item, None);
            set_published_timestamp(item, now_ms);
        }
    }
    items
}

/// Search response filtering and counts from `getInvidiousSearchResults`.
pub fn parse_search_results(response: &Value, now_ms: i64) -> SearchResults {
    let Some(items) = response.as_array() else {
        return SearchResults {
            results: None,
            valid_results_count: 0,
            raw_results_count: 0,
        };
    };
    let raw_results_count = items.len();
    let mut results: Vec<Value> = items
        .iter()
        .filter(|item| {
            matches!(
                item.get("type").and_then(Value::as_str),
                Some("video" | "channel" | "playlist" | "hashtag")
            )
        })
        .cloned()
        .collect();
    for item in results.iter_mut() {
        if item.get("type").and_then(Value::as_str) == Some("video") {
            normalize_one_video_attributes(item, None);
            set_published_timestamp(item, now_ms);
        }
    }
    SearchResults {
        valid_results_count: results.len(),
        results: Some(results),
        raw_results_count,
    }
}

/// `convertInvidiousToLocalFormat`: only the properties DASH manifest
/// generation needs, in the `youtubei.js` `Misc.Format` shape.
pub fn convert_to_local_format(format: &Value) -> Value {
    let split_range = |value: Option<&Value>| -> (Value, Value) {
        let text = value.and_then(Value::as_str).unwrap_or("");
        let mut parts = text.split('-');
        let start = parts.next().unwrap_or("");
        let end = parts.next().unwrap_or("");
        (json!(start), json!(end))
    };
    let (init_start, init_end) = split_range(format.get("init"));
    let (index_start, index_end) = split_range(format.get("index"));
    let url = format.get("url").and_then(Value::as_str).unwrap_or("");
    let duration_ms = query_param(url, "dur")
        .and_then(|dur| dur.parse::<f64>().ok())
        .map(|dur| (dur * 1000.0) as i64);
    let mime_type = format.get("type").and_then(Value::as_str).unwrap_or("");

    let mut local = Map::new();
    let mut put = |key: &str, value: Value| {
        local.insert(key.to_string(), value);
    };
    put("itag", format.get("itag").cloned().unwrap_or(Value::Null));
    put("mimeType", json!(mime_type));
    put(
        "bitrate",
        format.get("bitrate").cloned().unwrap_or(Value::Null),
    );
    put("width", format.get("width").cloned().unwrap_or(Value::Null));
    put(
        "height",
        format.get("height").cloned().unwrap_or(Value::Null),
    );
    put("initRange", json!({ "start": init_start, "end": init_end }));
    put(
        "indexRange",
        json!({ "start": index_start, "end": index_end }),
    );
    put("url", json!(url));
    put(
        "approxDurationMs",
        duration_ms.map(|ms| json!(ms)).unwrap_or(Value::Null),
    );
    if mime_type.starts_with("audio/") {
        for field in ["audioQuality", "audioSampleRate", "audioChannels"] {
            put(field, format.get(field).cloned().unwrap_or(Value::Null));
        }
    } else {
        put("fps", format.get("fps").cloned().unwrap_or(Value::Null));
        put(
            "qualityLabel",
            format.get("qualityLabel").cloned().unwrap_or(Value::Null),
        );
        if let Some(color_info) = format.get("colorInfo").filter(|value| !value.is_null()) {
            put("colorInfo", color_info.clone());
        }
    }

    let mut local = Value::Object(local);
    if mime_type.starts_with("audio/") {
        if let Some(xtags) = query_param(url, "xtags") {
            let tags: Vec<&str> = xtags.split(':').collect();
            let language = tags
                .iter()
                .find(|tag| tag.starts_with("lang="))
                .and_then(|tag| tag.split('=').nth(1))
                .filter(|lang| !lang.is_empty());
            let audio_content = tags
                .iter()
                .find(|tag| tag.starts_with("acont="))
                .and_then(|tag| tag.split('=').nth(1));
            let is_dubbed = audio_content == Some("dubbed");
            let is_descriptive = audio_content == Some("descriptive");
            let is_secondary = audio_content == Some("secondary");
            let is_auto_dubbed = audio_content == Some("dubbed-auto");
            let is_drc = tags.contains(&"drc=1");
            if let Some(object) = local.as_object_mut() {
                object.insert(
                    "language".to_string(),
                    language.map(|lang| json!(lang)).unwrap_or(Value::Null),
                );
                object.insert("is_drc".to_string(), json!(is_drc));
                object.insert("is_dubbed".to_string(), json!(is_dubbed));
                object.insert("is_descriptive".to_string(), json!(is_descriptive));
                object.insert("is_secondary".to_string(), json!(is_secondary));
                object.insert("is_auto_dubbed".to_string(), json!(is_auto_dubbed));
                object.insert(
                    "is_original".to_string(),
                    json!(
                        audio_content == Some("original")
                            || (!is_dubbed
                                && !is_descriptive
                                && !is_secondary
                                && !is_auto_dubbed
                                && !is_drc)
                    ),
                );
            }
        }
    }
    local
}

/// `mapInvidiousLegacyFormat`.
pub fn map_legacy_format(format: &Value) -> Value {
    let size = format.get("size").and_then(Value::as_str).unwrap_or("");
    let mut parts = size.split('x');
    let width = parts.next().and_then(|part| part.parse::<i64>().ok());
    let height = parts.next().and_then(|part| part.parse::<i64>().ok());
    json!({
        "itag": format.get("itag").cloned().unwrap_or(Value::Null),
        "qualityLabel": format.get("qualityLabel").cloned().unwrap_or(Value::Null),
        "fps": format.get("fps").cloned().unwrap_or(Value::Null),
        "bitrate": format.get("bitrate").and_then(|value| match value {
            Value::String(text) => text.parse::<i64>().ok().map(|n| json!(n)),
            other => Some(other.clone()),
        }).unwrap_or(Value::Null),
        "mimeType": format.get("type").cloned().unwrap_or(Value::Null),
        "height": height,
        "width": width,
        "url": format.get("url").cloned().unwrap_or(Value::Null),
    })
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split('?').nth(1)?.split('#').next()?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| percent_decode(value))
    })
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    type RecordedRequest = (String, Vec<(String, String)>);
    use super::*;
    use std::cell::RefCell;

    const INSTANCE: &str = "https://invidious.example";
    const NOW: i64 = 1_800_000_000_000;

    struct FakeTransport {
        responses: RefCell<Vec<std::result::Result<Value, HttpError>>>,
        requests: RefCell<Vec<RecordedRequest>>,
    }

    impl FakeTransport {
        fn new(responses: Vec<std::result::Result<Value, HttpError>>) -> Self {
            FakeTransport {
                responses: RefCell::new(responses),
                requests: RefCell::new(Vec::new()),
            }
        }
    }

    impl Transport for FakeTransport {
        fn get_json(
            &self,
            url: &str,
            headers: &[(&str, &str)],
        ) -> std::result::Result<Value, HttpError> {
            self.requests.borrow_mut().push((
                url.to_string(),
                headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            ));
            self.responses.borrow_mut().remove(0)
        }
    }

    fn client(
        responses: Vec<std::result::Result<Value, HttpError>>,
    ) -> InvidiousClient<FakeTransport> {
        InvidiousClient::new(FakeTransport::new(responses), INSTANCE)
    }

    #[test]
    fn api_call_builds_js_urls_and_sends_authorization() {
        let client = client(vec![Ok(json!({ "suggestions": [] }))])
            .with_authorization(Some("Basic abc".to_string()));
        client.get_search_suggestions("lo fi & co").unwrap();
        let requests = client.transport.requests.borrow();
        assert_eq!(
            requests[0].0,
            "https://invidious.example/api/v1/search/suggestions/?q=lo+fi+%26+co"
        );
        assert_eq!(
            requests[0].1,
            vec![("Authorization".to_string(), "Basic abc".to_string())]
        );
    }

    #[test]
    fn hashtag_is_encoded_as_one_path_segment() {
        // Decoded tags with characters that would break the raw
        // concatenated URL: space, fragment/query/path delimiters, a
        // literal percent or plus, and non-ASCII text.
        let cases = [
            ("lofi", "lofi"),
            ("lo fi beats", "lo%20fi%20beats"),
            ("c#sharp", "c%23sharp"),
            ("a/b?c=d&e", "a%2Fb%3Fc%3Dd%26e"),
            ("100%+", "100%25%2B"),
            ("café", "caf%C3%A9"),
            ("日本語", "%E6%97%A5%E6%9C%AC%E8%AA%9E"),
            ("a_b-c.d~e", "a_b-c.d~e"),
        ];
        let c = client(cases.iter().map(|_| Ok(json!({ "results": [] }))).collect());
        for (tag, _) in &cases {
            assert!(c.get_hashtag(tag, 2, NOW).unwrap().is_empty());
        }
        let requests = c.transport.requests.borrow();
        for (request, (_, encoded)) in requests.iter().zip(&cases) {
            assert_eq!(
                request.0,
                format!("https://invidious.example/api/v1/hashtag/{encoded}?page=2")
            );
        }
    }

    #[test]
    fn api_call_maps_instance_errors() {
        // JSON error payload, even on an error status, is the API error.
        let c = client(vec![Err(HttpError::Status {
            status: 500,
            json: Some(json!({ "error": "Could not extract info" })),
        })]);
        assert_eq!(
            c.get_video_information("abc").unwrap_err(),
            InvidiousError::Api("Could not extract info".to_string())
        );
        // Non-JSON error page keeps its status.
        let c = client(vec![Err(HttpError::Status {
            status: 502,
            json: None,
        })]);
        let error = c.get_video_information("abc").unwrap_err();
        assert_eq!(error.status(), Some(502));
        assert_eq!(error.message_key(false), "Invidious.Errors.Server error");
        // Fetch rejection and non-JSON 200 map to their i18n keys.
        let c = client(vec![Err(HttpError::Network("Failed to fetch".to_string()))]);
        assert_eq!(
            c.get_video_information("abc")
                .unwrap_err()
                .message_key(true),
            "Invidious.Errors.Unreachable Web"
        );
        let c = client(vec![Err(HttpError::InvalidJson(
            "Unexpected token".to_string(),
        ))]);
        assert_eq!(
            c.get_video_information("abc")
                .unwrap_err()
                .message_key(false),
            "Invidious.Errors.Invalid response"
        );
        // Empty community tab resolves instead of throwing.
        let c = client(vec![Ok(
            json!({ "error": "This channel hasn't posted yet" }),
        )]);
        assert_eq!(
            c.get_community_posts("UCx", None, NOW).unwrap().0,
            Vec::<Value>::new()
        );
        // No instance configured.
        let c = InvidiousClient::new(FakeTransport::new(vec![]), "");
        assert_eq!(
            c.get_popular_feed(NOW).unwrap_err().message_key(false),
            "Invidious.Errors.Not configured"
        );
    }

    #[test]
    fn channel_id_lookup_distinguishes_missing_from_failed() {
        let c = client(vec![Ok(json!({
            "pageType": "WEB_PAGE_TYPE_CHANNEL", "ucid": "UCaaaaaaaaaaaaaaaaaaaaaa"
        }))]);
        assert_eq!(
            c.get_channel_id("https://www.youtube.com/@someone", false)
                .unwrap()
                .as_deref(),
            Some("UCaaaaaaaaaaaaaaaaaaaaaa")
        );
        // API error: no channel, even when failures should throw.
        let c = client(vec![Ok(json!({ "error": "not found" }))]);
        assert_eq!(c.get_channel_id("https://x", true).unwrap(), None);
        // 502: failed lookup, throws only when asked.
        let c = client(vec![Err(HttpError::Status {
            status: 502,
            json: None,
        })]);
        assert!(c.get_channel_id("https://x", true).is_err());
        let c = client(vec![Err(HttpError::Status {
            status: 502,
            json: None,
        })]);
        assert_eq!(c.get_channel_id("https://x", false).unwrap(), None);
        // 404 status: the server answered, no channel.
        let c = client(vec![Err(HttpError::Status {
            status: 404,
            json: None,
        })]);
        assert_eq!(c.get_channel_id("https://x", true).unwrap(), None);
    }

    #[test]
    fn channel_info_renames_tabs() {
        let c = client(vec![Ok(
            json!({ "tabs": ["home", "streams", "posts", "videos"] }),
        )]);
        let info = c.get_channel_info("UCx").unwrap();
        assert_eq!(info["tabs"], json!(["home", "live", "community", "videos"]));
        assert_eq!(
            c.transport.requests.borrow()[0].0,
            "https://invidious.example/api/v1/channels/UCx?"
        );
    }

    #[test]
    fn search_results_filter_and_normalize() {
        let response = json!([
            { "type": "video", "videoId": "v1", "authorId": "", "liveNow": false,
              "isUpcoming": false, "published": 1_700_000_000, "premiereTimestamp": 0 },
            { "type": "channel", "authorId": "UCx" },
            { "type": "hashtag", "title": "lofi" },
            { "type": "unknown", "videoId": "v2" }
        ]);
        let parsed = parse_search_results(&response, NOW);
        assert_eq!(parsed.raw_results_count, 4);
        assert_eq!(parsed.valid_results_count, 3);
        let results = parsed.results.unwrap();
        assert_eq!(results[0]["authorId"], Value::Null);
        assert_eq!(results[0]["published"], json!(1_700_000_000_000i64));
        assert_eq!(results[0]["isPremiere"], json!(false));
        // Null response shape.
        let parsed = parse_search_results(&Value::Null, NOW);
        assert_eq!(parsed.results, None);
        assert_eq!(parsed.raw_results_count, 0);
    }

    #[test]
    fn search_request_params_match_js() {
        let c = client(vec![Ok(json!([]))]);
        let settings = SearchSettings {
            prioritize: "popularity".to_string(),
            time: "week".to_string(),
            duration: "under_three_mins".to_string(),
            result_type: "video".to_string(),
            features: vec!["hd".to_string(), "subtitles".to_string()],
        };
        c.get_search_results("test", 2, &settings, NOW).unwrap();
        assert_eq!(
            c.transport.requests.borrow()[0].0,
            "https://invidious.example/api/v1/search/?q=test&page=2&sort=views&date=week&duration=short&type=video&features=hd%2Csubtitles"
        );
    }

    #[test]
    fn popular_feed_keeps_renderable_types() {
        let response = json!([
            { "type": "shortVideo", "videoId": "s1", "authorId": "UCx",
              "liveNow": true, "premiereTimestamp": 1_700_000_000 },
            { "type": "playlist", "playlistId": "PLx" },
            { "type": "hashtag", "title": "nope" }
        ]);
        let items = parse_popular_feed(&response, NOW);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["published"], json!(NOW));
        assert_eq!(items[0]["isPremiere"], json!(true));
    }

    #[test]
    fn playlist_info_filters_unavailable_and_counts_page() {
        let mut playlist = json!({
            "title": "Mix", "playlistId": "PLx", "videoCount": 3,
            "videos": [
                { "title": "Available", "author": "Channel", "authorId": "UCx",
                  "videoId": "v1", "published": 1_700_000_000 },
                { "title": "", "author": "", "authorId": null, "videoId": "gone" },
                { "title": "Untitled channel video", "author": "", "authorId": null,
                  "videoId": "v2", "published": 1_700_000_100 }
            ]
        });
        parse_playlist_info(&mut playlist, NOW);
        assert_eq!(playlist["pageVideoCount"], json!(3));
        assert_eq!(playlist["videos"].as_array().unwrap().len(), 2);
        assert_eq!(
            playlist["videos"][0]["published"],
            json!(1_700_000_000_000i64)
        );
    }

    #[test]
    fn playlist_mix_response_becomes_playlist() {
        let mut playlist = json!({
            "title": "Mix", "mixId": "RDx",
            "videos": [{ "title": "A", "author": "B", "authorId": "UCx", "videoId": "v1" }]
        });
        parse_playlist_info(&mut playlist, NOW);
        assert_eq!(playlist["playlistId"], json!("RDx"));
        assert_eq!(playlist["author"], json!(""));
        assert_eq!(playlist["videoCount"], json!(1));
        assert_eq!(playlist["viewCount"], json!(-1));
        assert_eq!(playlist["updated"], Value::Null);
    }

    #[test]
    fn playlist_merge_and_paging_match_js_tests() {
        let first = vec![
            json!({ "index": 0, "videoId": "same-video", "title": "First occurrence" }),
            json!({ "index": 1, "videoId": "other-video", "title": "Existing item" }),
        ];
        let next = vec![
            json!({ "index": 1, "videoId": "other-video", "title": "Overlapping item" }),
            json!({ "index": 2, "videoId": "same-video", "title": "Second occurrence" }),
        ];
        let merged = merge_playlist_videos(&first, &next);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[2]["title"], json!("Second occurrence"));
        // No positions: fall back to video IDs.
        let merged = merge_playlist_videos(
            &[json!({ "videoId": "first-video" })],
            &[
                json!({ "videoId": "first-video" }),
                json!({ "videoId": "second-video" }),
            ],
        );
        assert_eq!(merged.len(), 2);
        assert!(has_more_playlist_pages(250, 1, 200, 200));
        assert!(!has_more_playlist_pages(250, 2, 250, 200));
        assert!(!has_more_playlist_pages(250, 3, 200, 200));
        assert!(has_more_playlist_pages(300, 1, 0, 100));
        assert!(!has_more_playlist_pages(300, 1, 100, 0));
    }

    #[test]
    fn comments_parse_to_renderer_shape() {
        let response = json!({
            "commentCount": 1,
            "comments": [{
                "commentId": "c1", "author": "Someone", "authorId": "UCx",
                "authorThumbnails": [
                    { "url": "https://yt3.ggpht.com/small" },
                    { "url": "https://yt4.ggpht.com/large" }
                ],
                "verified": true, "likeCount": 42,
                "contentHtml": "see https://example.com/page. and <a href=\"https://x.test\">link</a>",
                "content": "see https://example.com/page.",
                "authorIsChannelOwner": false, "isPinned": true,
                "replies": { "replyCount": 3, "continuation": "token" },
                "creatorHeart": { "creatorThumbnail": "https://i.ytimg.com/heart.jpg" },
                "isSponsor": true, "sponsorIconUrl": "//yt3.googleusercontent.com/icon",
                "published": (NOW / 1000) - 3 * 86_400, "isEdited": false
            }, {
                "commentId": "c2", "author": "NoThumb", "authorId": "UCy",
                "contentHtml": "hi", "published": NOW / 1000
            }]
        });
        let parsed = parse_comment_data(&response, INSTANCE, true, NOW);
        assert_eq!(
            parsed[0]["authorThumb"],
            json!("https://invidious.example/ggpht/large")
        );
        assert_eq!(parsed[0]["authorVerified"], json!(true));
        assert_eq!(parsed[0]["likes"], json!(42));
        assert_eq!(
            parsed[0]["text"],
            json!("see <a href=\"https://example.com/page\">https://example.com/page</a>. and <a href=\"https://x.test\">link</a>")
        );
        assert_eq!(parsed[0]["numReplies"], json!(3));
        assert_eq!(parsed[0]["hasReplyToken"], json!(true));
        assert_eq!(parsed[0]["isHearted"], json!(true));
        assert_eq!(
            parsed[0]["creatorThumbnail"],
            json!("https://invidious.example/ggpht/heart.jpg")
        );
        assert_eq!(
            parsed[0]["memberIconUrl"],
            json!("https://invidious.example/ggpht/icon")
        );
        assert_eq!(parsed[0]["time"], json!("3 days ago"));
        assert_eq!(parsed[1]["authorThumb"], Value::Null);
        assert_eq!(parsed[1]["hasReplyToken"], json!(false));
        assert_eq!(parsed[1]["replyToken"], json!(""));
        assert_eq!(comment_author_thumbnail(&json!({})), None);
        assert_eq!(
            comment_author_thumbnail(&json!({ "authorThumbnails": [] })),
            None
        );
    }

    #[test]
    fn community_posts_parse_attachments_and_counts() {
        let posts = normalize_subscription_feed(
            FeedType::Posts,
            &json!({ "comments": [
                { "commentId": "post-0", "contentHtml": "A <a href=\"/channel/UCx\">update</a>",
                  "authorThumbnails": [{ "url": "https://yt3.ggpht.com/a" }],
                  "publishedText": "1 day ago", "likeCount": 5 },
                { "commentId": "post-1", "contentHtml": "Poll", "authorThumbnails": [],
                  "publishedText": "2 weeks ago", "replyCount": 0,
                  "attachment": { "type": "poll", "totalVotes": 10,
                      "choices": [{ "text": "Yes" }, { "text": "No", "image": [] }] } }
            ]}),
            "UCaaaaaaaaaaaaaaaaaaaaaa",
            INSTANCE,
            true,
            NOW,
        );
        assert_eq!(posts[0]["commentCount"], Value::Null);
        assert_eq!(
            posts[0]["postText"],
            json!("A <a href=\"#/channel/UCx\">update</a>")
        );
        assert_eq!(
            posts[0]["authorThumbnails"][0]["url"],
            json!("https://invidious.example/ggpht/a")
        );
        assert_eq!(posts[0]["publishedTime"], json!(NOW - 86_400_000));
        assert_eq!(posts[1]["commentCount"], json!(0));
        assert_eq!(posts[1]["postContent"]["type"], json!("poll"));
        assert_eq!(posts[1]["postContent"]["totalVotes"], json!(10));
        assert_eq!(posts[1]["publishedTime"], json!(NOW - 2 * 604_800_000));
    }

    #[test]
    fn subscription_feed_normalizes_videos_and_shorts() {
        let channel = "UCaaaaaaaaaaaaaaaaaaaaaa";
        let videos = normalize_subscription_feed(
            FeedType::Videos,
            &json!({ "videos": [
                { "videoId": "upcoming", "authorId": "", "isUpcoming": true,
                  "liveNow": false, "published": NOW / 1000,
                  "premiereTimestamp": NOW / 1000 + 90 * 86_400 },
                { "videoId": "older", "authorId": channel, "isUpcoming": false,
                  "liveNow": false, "published": NOW / 1000 - 5 * 86_400,
                  "premiereTimestamp": 0 }
            ]}),
            channel,
            INSTANCE,
            true,
            NOW,
        );
        assert_eq!(videos[0]["authorId"], json!(channel));
        assert_eq!(videos[0]["published"], json!(NOW + 90 * 86_400_000));
        assert_eq!(videos[1]["published"], json!(NOW - 5 * 86_400_000));

        let shorts = normalize_subscription_feed(
            FeedType::Shorts,
            &json!({ "videos": [
                { "videoId": "s1", "isUpcoming": true, "published": 1, "premiereTimestamp": 2 }
            ]}),
            channel,
            INSTANCE,
            true,
            NOW,
        );
        assert_eq!(shorts[0]["isShort"], json!(true));
        assert_eq!(shorts[0]["isUpcoming"], json!(false));
        assert!(shorts[0].get("published").is_none());
        assert!(shorts[0].get("premiereTimestamp").is_none());
    }

    #[test]
    fn fallback_publication_dates_enrich_like_js_tests() {
        let now = 1_786_536_000_000; // 2026-08-12T16:00:00Z
        let video = json!({
            "videoId": "xLPCqKawpZc", "published": now - 2 * 60_000,
            "viewCount": 0, "liveNow": false, "isUpcoming": false
        });
        assert!(uses_fallback_publication_date(&video, now));
        let mut with_views = video.clone();
        with_views["viewCount"] = json!(1);
        assert!(!uses_fallback_publication_date(&with_views, now));
        let mut old = video.clone();
        old["published"] = json!(now - 6 * 60_000);
        assert!(!uses_fallback_publication_date(&old, now));

        let exact_seconds: i64 = 1_767_132_006; // 2025-12-30T21:00:06Z
        let enriched = enrich_fallback_publication_dates(&[video.clone()], now, |video_id| {
            assert_eq!(video_id, "xLPCqKawpZc");
            Ok(json!({
                "published": exact_seconds, "publishedText": "7 months ago",
                "viewCount": 620_420, "viewCountText": "620K views"
            }))
        });
        assert_eq!(enriched[0]["published"], json!(exact_seconds * 1000));
        assert_eq!(enriched[0]["viewCount"], json!(620_420));
        assert_eq!(
            enriched[0]["isInvidiousPublicationDateEnriched"],
            json!(true)
        );

        let kept = enrich_fallback_publication_dates(&[video], now, |_| {
            Err(InvidiousError::Api("unavailable".to_string()))
        });
        assert_eq!(kept[0]["isInvidiousPublicationDateFallback"], json!(true));
    }

    #[test]
    fn image_urls_route_through_instance() {
        let convert =
            |url: &str| youtube_image_url_to_invidious(Some(url), Some(INSTANCE), true).unwrap();
        assert_eq!(
            convert("https://yt3.ggpht.com/banner"),
            format!("{INSTANCE}/ggpht/banner")
        );
        assert_eq!(
            convert("https://yt4.ggpht.com/avatar"),
            format!("{INSTANCE}/ggpht/avatar")
        );
        assert_eq!(
            convert("https://i9.ytimg.com/vi/x/hq.jpg"),
            format!("{INSTANCE}/ggpht/vi/x/hq.jpg")
        );
        assert_eq!(convert("//yt3.ggpht.com/a"), format!("{INSTANCE}/ggpht/a"));
        // Lookalike hosts and non-https URLs are left alone.
        assert_eq!(
            convert("https://yt3.ggpht.com.evil.test/a"),
            "https://yt3.ggpht.com.evil.test/a"
        );
        assert_eq!(convert("http://yt3.ggpht.com/a"), "http://yt3.ggpht.com/a");
        assert_eq!(
            youtube_image_url_to_invidious(None, Some(INSTANCE), true),
            None
        );
        // Proxying off (Yattee) returns the URL untouched.
        assert_eq!(
            youtube_image_url_to_invidious(Some("https://yt3.ggpht.com/a"), Some(INSTANCE), false)
                .unwrap(),
            "https://yt3.ggpht.com/a"
        );
        assert_eq!(
            invidious_image_url_to_invidious("<img src=\"/ggpht/a\">", INSTANCE),
            "<img src=\"https://invidious.example/ggpht/a\">"
        );
    }

    #[test]
    fn proxy_url_matches_js() {
        let c = client(vec![]);
        assert_eq!(
            c.proxy_url("https://rr1---sn.googlevideo.com/videoplayback?id=1"),
            "https://invidious.example/videoplayback?id=1&host=rr1---sn.googlevideo.com"
        );
        assert_eq!(
            c.proxy_url("https://invidious.example/videoplayback?host=x"),
            "https://invidious.example/videoplayback?host=x"
        );
        // Userinfo in a supplied stream URL must not leak into
        // the host parameter.
        assert_eq!(
            c.proxy_url("https://user:pass@rr1.googlevideo.com/videoplayback?id=1"),
            "https://invidious.example/videoplayback?id=1&host=rr1.googlevideo.com"
        );
        // Existing host param is kept, origin still swapped.
        assert_eq!(
            c.proxy_url("https://rr1.googlevideo.com/v?host=other"),
            "https://invidious.example/v?host=other"
        );
    }

    #[test]
    fn video_information_family_friendly_fix() {
        let c = client(vec![Ok(json!({
            "isFamilyFriendly": false, "genre": "", "allowedRegions": []
        }))]);
        assert_eq!(
            c.get_video_information("jNQXAC9IVRw").unwrap()["isFamilyFriendly"],
            Value::Null
        );
        let c = client(vec![Ok(json!({
            "isFamilyFriendly": false, "genre": "Film & Animation", "allowedRegions": ["US"]
        }))]);
        assert_eq!(
            c.get_video_information("jNQXAC9IVRw").unwrap()["isFamilyFriendly"],
            json!(false)
        );
    }

    #[test]
    fn preview_formats_and_availability() {
        let c = client(vec![Ok(json!({
            "videoId": "v1", "liveNow": false, "isUpcoming": false, "isPostLiveDvr": false,
            "adaptiveFormats": [{ "itag": 140 }], "formatStreams": [{ "itag": 18 }]
        }))]);
        assert_eq!(c.get_preview_formats("v1").unwrap().len(), 2);
        let c = client(vec![Ok(json!({ "videoId": "v1", "liveNow": true }))]);
        assert!(c.get_preview_formats("v1").unwrap().is_empty());

        // 404 body is returned for classification; 500 throws.
        let c = client(vec![Err(HttpError::Status {
            status: 404,
            json: Some(json!({ "error": "Video unavailable" })),
        })]);
        assert_eq!(
            c.get_video_availability("v1").unwrap()["error"],
            json!("Video unavailable")
        );
        let c = client(vec![Err(HttpError::Status {
            status: 500,
            json: Some(json!({ "error": "boom" })),
        })]);
        assert_eq!(
            c.get_video_availability("v1").unwrap_err(),
            InvidiousError::Api("Availability check failed with HTTP 500".to_string())
        );
        let c = client(vec![Ok(json!({ "genre": "Music" }))]);
        assert_eq!(c.get_video_category("v1").unwrap(), "Music");
    }

    #[test]
    fn local_format_conversion() {
        let format = json!({
            "itag": 251, "type": "audio/webm; codecs=\"opus\"", "bitrate": "160000",
            "init": "0-100", "index": "101-200",
            "url": "https://rr1.googlevideo.com/videoplayback?dur=212.5&xtags=lang%3Den%3Aacont%3Doriginal",
            "audioQuality": "AUDIO_QUALITY_MEDIUM", "audioSampleRate": "48000",
            "audioChannels": 2
        });
        let local = convert_to_local_format(&format);
        assert_eq!(local["mimeType"], json!("audio/webm; codecs=\"opus\""));
        assert_eq!(local["initRange"], json!({ "start": "0", "end": "100" }));
        assert_eq!(local["approxDurationMs"], json!(212500));
        assert_eq!(local["language"], json!("en"));
        assert_eq!(local["is_original"], json!(true));
        assert_eq!(local["is_drc"], json!(false));

        let legacy = map_legacy_format(&json!({
            "itag": 18, "qualityLabel": "360p", "fps": 30, "bitrate": "500000",
            "type": "video/mp4", "size": "640x360", "url": "https://x.test/v"
        }));
        assert_eq!(legacy["width"], json!(640));
        assert_eq!(legacy["height"], json!(360));
        assert_eq!(legacy["bitrate"], json!(500000));
    }

    #[test]
    fn error_and_search_debug_and_display_are_redacted() {
        // Credentials ride in the instance userinfo, path, and query,
        // and the cause echoes the full URL back.
        let instance =
            "https://user:secret-marker@invidious.example/secret-marker?key=secret-marker";
        let cause = format!("fetch failed for {instance}/api/v1/videos");
        let errors = [
            InvidiousError::NotConfigured {
                instance: instance.to_string(),
            },
            InvidiousError::Unreachable {
                instance: instance.to_string(),
                cause: cause.clone(),
            },
            InvidiousError::ServerError {
                instance: instance.to_string(),
                status: 502,
            },
            InvidiousError::InvalidResponse {
                instance: instance.to_string(),
                cause,
            },
            InvidiousError::Api("secret-marker".to_string()),
        ];
        for error in &errors {
            let printed = format!("{error:?}");
            assert!(!printed.contains("secret-marker"), "{printed}");
        }
        // Display keeps the origin and status, never the rest. The
        // Api message is the renderer's own text and stays as-is.
        for error in &errors[..4] {
            let printed = error.to_string();
            assert!(!printed.contains("secret-marker"), "{printed}");
        }
        assert_eq!(
            errors[1].to_string(),
            "instance https://invidious.example unreachable"
        );
        assert_eq!(
            errors[2].to_string(),
            "instance https://invidious.example answered HTTP 502"
        );
        assert_eq!(errors[4].to_string(), "secret-marker");
        // Values are unchanged for message_key parameters.
        assert!(matches!(
            &errors[1],
            InvidiousError::Unreachable { instance: kept, .. } if kept == instance
        ));

        let http_errors = [
            HttpError::Network("secret-marker".to_string()),
            HttpError::Status {
                status: 500,
                json: Some(json!({ "error": "secret-marker" })),
            },
            HttpError::InvalidJson("secret-marker".to_string()),
        ];
        for error in &http_errors {
            let printed = format!("{error:?}");
            assert!(!printed.contains("secret-marker"), "{printed}");
        }
        assert!(format!("{:?}", http_errors[1]).contains("500"));

        let results = SearchResults {
            results: Some(vec![json!({ "url": "https://x.test/?key=secret-marker" })]),
            valid_results_count: 1,
            raw_results_count: 1,
        };
        let printed = format!("{results:?}");
        assert!(!printed.contains("secret-marker"), "{printed}");
        assert!(printed.contains("results_len: Some(1)"), "{printed}");
    }
}
