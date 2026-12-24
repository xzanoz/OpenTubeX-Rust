//! Port of `src/twitchGql.js`. The unit tests below mirror
//! `tests/unit/twitch-gql.test.mjs`.
//!
//! Fetch, timers and abort signals stay with the caller: it receives the
//! request (including the timeout to enforce alongside its own signal) and
//! returns the status plus the body text, or the error the fetch or body
//! read ended with. Without a JSON dependency, bodies are the small
//! [`JsonValue`] below, with a hand-written parser and serializer standing
//! in for `JSON.parse` and `JSON.stringify`.

/// The client of Twitch's website, which reads what signed-out viewers can see.
pub const TWITCH_WEB_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";
/// Twitch's TV app, the client whose sign-in works with a code entered on
/// another device. Its tokens work with Twitch's GraphQL API, chat, and Helix.
pub const TWITCH_TV_CLIENT_ID: &str = "ue6666qo983tsx6so1t0vnawi233wa";
pub const TWITCH_GQL_URL: &str = "https://gql.twitch.tv/gql";
pub const TWITCH_GQL_TIMEOUT_MS: u64 = 15_000;

const CHAT_REPLAY_OPERATION: &str = "VideoCommentsByOffsetOrCursor";
const CHAT_REPLAY_SHA256: &str = "b70a3591ff0f4e0313d126c6a1502d79a1c02baebb288227c582044aa76adf6a";
const MAX_CHAT_REPLAY_BYTES: usize = 1_000_000;
const CHAT_REPLAY_TIMEOUT_MS: u64 = 30_000;

/// A JSON value, as `JSON.parse` would produce it. Object entries keep
/// their order; looking a key up takes the last one, as in JS.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn is_object_like(&self) -> bool {
        matches!(self, JsonValue::Array(_) | JsonValue::Object(_))
    }

    /// `JSON.stringify` for the values a request body holds.
    fn stringify(&self) -> String {
        match self {
            JsonValue::Null => "null".to_string(),
            JsonValue::Bool(value) => value.to_string(),
            JsonValue::Number(value) => {
                if value.is_finite() {
                    // JS prints whole numbers without a fraction.
                    if value.fract() == 0.0 && value.abs() < 1e21 {
                        format!("{}", *value as i64)
                    } else {
                        format!("{value}")
                    }
                } else {
                    "null".to_string()
                }
            }
            JsonValue::String(value) => escape_json_string(value),
            JsonValue::Array(values) => {
                let inner: Vec<String> = values.iter().map(JsonValue::stringify).collect();
                format!("[{}]", inner.join(","))
            }
            JsonValue::Object(entries) => {
                let inner: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| {
                        format!("{}:{}", escape_json_string(key), value.stringify())
                    })
                    .collect();
                format!("{{{}}}", inner.join(","))
            }
        }
    }
}

fn escape_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32))
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// Why a request failed. `Unauthorized` is JS's `TwitchUnauthorizedError`:
/// the sign-in ended, for example because the user disconnected the app on
/// Twitch. The other variants carry the JS error's message.
#[derive(Clone, Debug, PartialEq)]
pub enum TwitchGqlError {
    Unauthorized,
    Aborted,
    Timeout,
    TooLarge,
    Message(String),
}

impl TwitchGqlError {
    pub fn message(&self) -> String {
        match self {
            TwitchGqlError::Unauthorized => "The Twitch sign-in is no longer valid".to_string(),
            TwitchGqlError::Aborted => "AbortError".to_string(),
            TwitchGqlError::Timeout => "TimeoutError".to_string(),
            TwitchGqlError::TooLarge => "The response is too large".to_string(),
            TwitchGqlError::Message(message) => message.clone(),
        }
    }
}

/// What the caller sends: a POST to [`TWITCH_GQL_URL`] with these headers
/// and body, giving up after `timeout_ms` or when its own signal aborts.
#[derive(Clone, PartialEq)]
pub struct GqlHttpRequest {
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub timeout_ms: u64,
}

/// The `Authorization` header carries the account token, so `Debug`
/// redacts its value (whatever the header name's case) instead of
/// letting a logged request leak it. Other headers print as they are.
impl std::fmt::Debug for GqlHttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(name, value)| {
                let value = if name.eq_ignore_ascii_case("authorization") {
                    "<redacted>"
                } else {
                    value.as_str()
                };
                (name.as_str(), value)
            })
            .collect();
        f.debug_struct("GqlHttpRequest")
            .field("headers", &headers)
            .field("body", &self.body)
            .field("timeout_ms", &self.timeout_ms)
            .finish()
    }
}

/// What the caller got back. `body` is the response text, or the error
/// reading it ended with; a body that already failed cannot replace the
/// HTTP outcome, so it is only looked at where the JS reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct GqlHttpResponse {
    pub status: u16,
    pub body: Result<String, TwitchGqlError>,
}

/// A query Twitch's website registered, which Twitch knows by its hash,
/// instead of the query text.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistedQuery {
    pub operation_name: String,
    pub sha256_hash: String,
}

/// One GraphQL request. `token` is an access token of the client, to ask
/// as its account; `retry_anonymous_on_401` asks again as a signed-out
/// viewer when Twitch refuses the token, instead of failing with
/// [`TwitchGqlError::Unauthorized`]. `max_bytes` is the largest response
/// read, when set.
#[derive(Clone, PartialEq)]
pub struct TwitchGqlRequest {
    pub query: Option<String>,
    pub persisted: Option<PersistedQuery>,
    pub variables: JsonValue,
    pub client_id: String,
    pub token: Option<String>,
    pub timeout_ms: u64,
    pub retry_anonymous_on_401: bool,
    pub max_bytes: Option<usize>,
}

/// `Debug` shows only whether a token is present, never the token
/// itself, so a logged request cannot leak the sign-in.
impl std::fmt::Debug for TwitchGqlRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TwitchGqlRequest")
            .field("query", &self.query)
            .field("persisted", &self.persisted)
            .field("variables", &self.variables)
            .field("client_id", &self.client_id)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("timeout_ms", &self.timeout_ms)
            .field("retry_anonymous_on_401", &self.retry_anonymous_on_401)
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl Default for TwitchGqlRequest {
    fn default() -> Self {
        TwitchGqlRequest {
            query: None,
            persisted: None,
            variables: JsonValue::Object(Vec::new()),
            client_id: TWITCH_WEB_CLIENT_ID.to_string(),
            token: None,
            timeout_ms: TWITCH_GQL_TIMEOUT_MS,
            retry_anonymous_on_401: false,
            max_bytes: None,
        }
    }
}

/// Sends a query to Twitch's GraphQL API through `fetcher`. The response
/// can hold errors besides data; a persisted query's answer is the first
/// entry of Twitch's batch, or `None` when the batch has none (JS
/// `undefined`).
pub fn twitch_gql(
    request: &TwitchGqlRequest,
    fetcher: &mut impl FnMut(&str, &GqlHttpRequest) -> Result<GqlHttpResponse, TwitchGqlError>,
) -> Result<Option<JsonValue>, TwitchGqlError> {
    // Twitch's website sends its registered queries in batches, here of one.
    let body = match &request.persisted {
        Some(persisted) => JsonValue::Array(vec![JsonValue::Object(vec![
            (
                "operationName".to_string(),
                JsonValue::String(persisted.operation_name.clone()),
            ),
            ("variables".to_string(), request.variables.clone()),
            (
                "extensions".to_string(),
                JsonValue::Object(vec![(
                    "persistedQuery".to_string(),
                    JsonValue::Object(vec![
                        ("version".to_string(), JsonValue::Number(1.0)),
                        (
                            "sha256Hash".to_string(),
                            JsonValue::String(persisted.sha256_hash.clone()),
                        ),
                    ]),
                )]),
            ),
        ])]),
        None => JsonValue::Object(vec![
            (
                "query".to_string(),
                request
                    .query
                    .clone()
                    .map_or(JsonValue::Null, JsonValue::String),
            ),
            ("variables".to_string(), request.variables.clone()),
        ]),
    };
    let mut headers = vec![("Client-ID".to_string(), request.client_id.clone())];
    if let Some(token) = &request.token {
        if !token.is_empty() {
            headers.push(("Authorization".to_string(), format!("OAuth {token}")));
        }
    }
    headers.push(("Content-Type".to_string(), "application/json".to_string()));
    let http_request = GqlHttpRequest {
        headers,
        body: body.stringify(),
        timeout_ms: request.timeout_ms,
    };
    let response = fetcher(TWITCH_GQL_URL, &http_request)?;
    if response.status == 401 && request.token.as_deref().is_some_and(|t| !t.is_empty()) {
        // The refused body is discarded unread, failed or not. A sign-in
        // that ended still shows what everyone may see.
        if request.retry_anonymous_on_401 {
            let anonymous = TwitchGqlRequest {
                token: None,
                ..request.clone()
            };
            return twitch_gql(&anonymous, fetcher);
        }
        return Err(TwitchGqlError::Unauthorized);
    }
    let result = match request.max_bytes {
        None => read_platform_response(&response)?,
        Some(max_bytes) => read_limited_json(&response, max_bytes)?,
    };
    if request.persisted.is_some() {
        Ok(match result {
            JsonValue::Array(mut entries) if !entries.is_empty() => Some(entries.remove(0)),
            _ => None,
        })
    } else {
        Ok(Some(result))
    }
}

/// `readPlatformResponse` with `nullOn404: false`: a non-OK status fails,
/// and a body that is not a JSON object or array holds no data. A
/// cancelled or timed out body read is not malformed data and passes
/// through.
fn read_platform_response(response: &GqlHttpResponse) -> Result<JsonValue, TwitchGqlError> {
    if !(200..300).contains(&response.status) {
        return Err(TwitchGqlError::Message(format!(
            "Twitch returned HTTP {}",
            response.status
        )));
    }
    let data = match &response.body {
        Ok(text) => parse_json(text).ok(),
        Err(error @ (TwitchGqlError::Aborted | TwitchGqlError::Timeout)) => {
            return Err(error.clone())
        }
        Err(_) => None,
    };
    match data {
        Some(value) if value.is_object_like() => Ok(value),
        _ => Err(TwitchGqlError::Message(
            "Twitch returned no data".to_string(),
        )),
    }
}

fn read_limited_json(
    response: &GqlHttpResponse,
    max_bytes: usize,
) -> Result<JsonValue, TwitchGqlError> {
    if !(200..300).contains(&response.status) {
        return Err(TwitchGqlError::Message(format!(
            "Twitch returned HTTP {}",
            response.status
        )));
    }
    let text = response.body.as_ref().map_err(Clone::clone)?;
    if text.len() > max_bytes {
        return Err(TwitchGqlError::TooLarge);
    }
    // JS lets a JSON.parse failure throw as-is; here it is a message.
    let result = parse_json(text).map_err(TwitchGqlError::Message)?;
    if !result.is_object_like() {
        return Err(TwitchGqlError::Message(
            "Twitch returned no data".to_string(),
        ));
    }
    Ok(result)
}

/// The data of a query, which must have some. Fields such as clips fail on
/// their own, with the rest of the data intact.
pub fn twitch_gql_data(
    request: &TwitchGqlRequest,
    fetcher: &mut impl FnMut(&str, &GqlHttpRequest) -> Result<GqlHttpResponse, TwitchGqlError>,
) -> Result<JsonValue, TwitchGqlError> {
    let data = twitch_gql(request, fetcher)?
        .as_ref()
        .and_then(|result| result.get("data"))
        .cloned();
    match data {
        Some(value) if value.is_object_like() => Ok(value),
        _ => Err(TwitchGqlError::Message(
            "Twitch returned no data".to_string(),
        )),
    }
}

/// A connection's `pageInfo`: whether another page follows, and the
/// cursor it starts after. Twitch's own lists put that cursor on the
/// last edge instead (see `crate::twitch_platform::next_cursor`); this
/// is for connections that name it `endCursor`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TwitchPageInfo {
    pub has_next_page: bool,
    pub end_cursor: Option<String>,
}

impl TwitchPageInfo {
    /// The cursor to ask for the next page with, or `None` on the last
    /// page. A page that claims a next one but names no usable cursor
    /// ends the list too, rather than asking for the same page again.
    pub fn next_cursor(&self) -> Option<&str> {
        if !self.has_next_page {
            return None;
        }
        self.end_cursor
            .as_deref()
            .filter(|cursor| crate::twitch_platform::is_valid_cursor(cursor))
    }
}

/// Reads `pageInfo` off a connection. `None` when the connection or its
/// `pageInfo` is missing or not an object; fields of the wrong type
/// read as absent, as `hasNextPage === true` does in the JS.
pub fn twitch_page_info(connection: &JsonValue) -> Option<TwitchPageInfo> {
    let page_info = connection.get("pageInfo")?;
    if !matches!(page_info, JsonValue::Object(_)) {
        return None;
    }
    Some(TwitchPageInfo {
        has_next_page: page_info.get("hasNextPage") == Some(&JsonValue::Bool(true)),
        end_cursor: match page_info.get("endCursor") {
            Some(JsonValue::String(cursor)) if !cursor.is_empty() => Some(cursor.clone()),
            _ => None,
        },
    })
}

/// `variables` with `after` set to the cursor of the page to load, or
/// null for the first page. An existing `after` is replaced, not
/// repeated; variables that are not an object start from none. Asking
/// for the page after the last one is the caller's to avoid: it stops
/// when [`TwitchPageInfo::next_cursor`] is `None`.
pub fn with_twitch_after(variables: &JsonValue, after: Option<&str>) -> JsonValue {
    let mut entries: Vec<(String, JsonValue)> = match variables {
        JsonValue::Object(entries) => entries
            .iter()
            .filter(|(name, _)| name != "after")
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    entries.push((
        "after".to_string(),
        match after {
            Some(cursor) if !cursor.is_empty() => JsonValue::String(cursor.to_string()),
            _ => JsonValue::Null,
        },
    ));
    JsonValue::Object(entries)
}

/// Where a page of a video's chat replay starts: the cursor of the page,
/// or the second of the video it starts at.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatReplayPosition {
    Cursor(String),
    Seconds(f64),
}

/// A page of a video's chat replay.
pub fn fetch_twitch_chat_replay_page(
    fetcher: &mut impl FnMut(&str, &GqlHttpRequest) -> Result<GqlHttpResponse, TwitchGqlError>,
    video_id: &str,
    position: &ChatReplayPosition,
) -> Result<Option<JsonValue>, TwitchGqlError> {
    let (name, value) = match position {
        ChatReplayPosition::Cursor(cursor) => ("cursor", JsonValue::String(cursor.clone())),
        ChatReplayPosition::Seconds(seconds) => {
            ("contentOffsetSeconds", JsonValue::Number(*seconds))
        }
    };
    let request = TwitchGqlRequest {
        persisted: Some(PersistedQuery {
            operation_name: CHAT_REPLAY_OPERATION.to_string(),
            sha256_hash: CHAT_REPLAY_SHA256.to_string(),
        }),
        variables: JsonValue::Object(vec![
            (
                "videoID".to_string(),
                JsonValue::String(video_id.to_string()),
            ),
            (name.to_string(), value),
        ]),
        timeout_ms: CHAT_REPLAY_TIMEOUT_MS,
        max_bytes: Some(MAX_CHAT_REPLAY_BYTES),
        ..TwitchGqlRequest::default()
    };
    twitch_gql(&request, fetcher)
}

/// A small `JSON.parse`: enough for GraphQL responses, strict about
/// trailing characters. Duplicate keys keep both entries; [`JsonValue::get`]
/// takes the last, as JS property access does.
fn parse_json(source: &str) -> Result<JsonValue, String> {
    let bytes = source.as_bytes();
    let mut pos = 0;
    let value = parse_value(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos != bytes.len() {
        return Err(format!("Unexpected token at position {pos}"));
    }
    Ok(value)
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while bytes.get(*pos).is_some_and(|b| b.is_ascii_whitespace()) {
        *pos += 1;
    }
}

fn parse_value(bytes: &[u8], pos: &mut usize) -> Result<JsonValue, String> {
    skip_ws(bytes, pos);
    match bytes.get(*pos) {
        Some(b'{') => {
            *pos += 1;
            let mut entries = Vec::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b'}') {
                *pos += 1;
                return Ok(JsonValue::Object(entries));
            }
            loop {
                let key = match parse_value(bytes, pos)? {
                    JsonValue::String(key) => key,
                    _ => return Err(format!("Expected a key at position {pos}")),
                };
                skip_ws(bytes, pos);
                if bytes.get(*pos) != Some(&b':') {
                    return Err(format!("Expected ':' at position {pos}"));
                }
                *pos += 1;
                let value = parse_value(bytes, pos)?;
                entries.push((key, value));
                skip_ws(bytes, pos);
                match bytes.get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b'}') => {
                        *pos += 1;
                        return Ok(JsonValue::Object(entries));
                    }
                    _ => return Err(format!("Expected ',' or '}}' at position {pos}")),
                }
            }
        }
        Some(b'[') => {
            *pos += 1;
            let mut values = Vec::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b']') {
                *pos += 1;
                return Ok(JsonValue::Array(values));
            }
            loop {
                values.push(parse_value(bytes, pos)?);
                skip_ws(bytes, pos);
                match bytes.get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b']') => {
                        *pos += 1;
                        return Ok(JsonValue::Array(values));
                    }
                    _ => return Err(format!("Expected ',' or ']' at position {pos}")),
                }
            }
        }
        Some(b'"') => Ok(JsonValue::String(parse_string(bytes, pos)?)),
        Some(_) if bytes[*pos..].starts_with(b"true") => {
            *pos += 4;
            Ok(JsonValue::Bool(true))
        }
        Some(_) if bytes[*pos..].starts_with(b"false") => {
            *pos += 5;
            Ok(JsonValue::Bool(false))
        }
        Some(_) if bytes[*pos..].starts_with(b"null") => {
            *pos += 4;
            Ok(JsonValue::Null)
        }
        Some(_) => parse_number(bytes, pos),
        None => Err("Unexpected end of JSON input".to_string()),
    }
}

fn parse_string(bytes: &[u8], pos: &mut usize) -> Result<String, String> {
    // The opening quote is at `pos`; the source is UTF-8, so bytes between
    // escapes copy through unchanged.
    *pos += 1;
    let mut out = Vec::new();
    loop {
        match bytes.get(*pos) {
            None => return Err("Unterminated string".to_string()),
            Some(b'"') => {
                *pos += 1;
                return String::from_utf8(out).map_err(|_| "Invalid UTF-8".to_string());
            }
            Some(b'\\') => {
                *pos += 1;
                let escaped = bytes.get(*pos).copied().unwrap_or(b'\0');
                *pos += 1;
                match escaped {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let unit = parse_hex4(bytes, pos)?;
                        let character = if (0xd800..0xdc00).contains(&unit) {
                            // A high surrogate pairs with the low one after it.
                            if bytes.get(*pos) == Some(&b'\\') && bytes.get(*pos + 1) == Some(&b'u')
                            {
                                *pos += 2;
                                let low = parse_hex4(bytes, pos)?;
                                let combined =
                                    0x10000 + ((unit - 0xd800) << 10) + low.wrapping_sub(0xdc00);
                                char::from_u32(combined).unwrap_or('\u{fffd}')
                            } else {
                                '\u{fffd}'
                            }
                        } else {
                            char::from_u32(unit).unwrap_or('\u{fffd}')
                        };
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                    }
                    _ => return Err(format!("Invalid escape at position {pos}")),
                }
            }
            Some(byte) => {
                out.push(*byte);
                *pos += 1;
            }
        }
    }
}

fn parse_hex4(bytes: &[u8], pos: &mut usize) -> Result<u32, String> {
    let text = bytes
        .get(*pos..*pos + 4)
        .and_then(|slice| std::str::from_utf8(slice).ok())
        .ok_or("Invalid unicode escape")?;
    let value = u32::from_str_radix(text, 16).map_err(|_| "Invalid unicode escape")?;
    *pos += 4;
    Ok(value)
}

fn parse_number(bytes: &[u8], pos: &mut usize) -> Result<JsonValue, String> {
    let start = *pos;
    while bytes
        .get(*pos)
        .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'))
    {
        *pos += 1;
    }
    std::str::from_utf8(&bytes[start..*pos])
        .ok()
        .and_then(|text| text.parse::<f64>().ok())
        .map(JsonValue::Number)
        .ok_or_else(|| format!("Unexpected token at position {start}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123";

    fn json_response(status: u16, body: &str) -> GqlHttpResponse {
        GqlHttpResponse {
            status,
            body: Ok(body.to_string()),
        }
    }

    fn authorization(request: &GqlHttpRequest) -> Option<String> {
        request
            .headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn asks_again_signed_out_when_twitch_refuses_the_token_where_the_caller_allows_it() {
        let authorizations = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = authorizations.clone();
        let mut fetcher = |_: &str, request: &GqlHttpRequest| {
            seen.borrow_mut().push(authorization(request));
            Ok(if authorization(request).is_some() {
                json_response(401, "")
            } else {
                json_response(200, "{\"data\":{\"user\":null}}")
            })
        };
        let request = TwitchGqlRequest {
            query: Some("{ user }".to_string()),
            token: Some(TOKEN.to_string()),
            retry_anonymous_on_401: true,
            ..TwitchGqlRequest::default()
        };
        let result = twitch_gql(&request, &mut fetcher).unwrap();
        assert_eq!(
            result.unwrap().get("data").unwrap().get("user"),
            Some(&JsonValue::Null)
        );
        assert_eq!(
            *authorizations.borrow(),
            vec![Some(format!("OAuth {TOKEN}")), None]
        );

        let request = TwitchGqlRequest {
            retry_anonymous_on_401: false,
            ..request
        };
        assert_eq!(
            twitch_gql(&request, &mut fetcher),
            Err(TwitchGqlError::Unauthorized)
        );

        // Also when the refused response's body already failed.
        let mut failed_body = |_: &str, _: &GqlHttpRequest| {
            Ok(GqlHttpResponse {
                status: 401,
                body: Err(TwitchGqlError::Message("Connection reset".to_string())),
            })
        };
        assert_eq!(
            twitch_gql(&request, &mut failed_body),
            Err(TwitchGqlError::Unauthorized)
        );
    }

    #[test]
    fn gives_up_when_the_caller_does_and_after_its_own_time_limit() {
        // The caller enforces the signal and `timeout_ms`; here it reports
        // the abort and the timeout the way fetch would reject.
        let mut aborted = |_: &str, _: &GqlHttpRequest| Err(TwitchGqlError::Aborted);
        let request = TwitchGqlRequest {
            query: Some("{ user }".to_string()),
            ..TwitchGqlRequest::default()
        };
        assert_eq!(
            twitch_gql(&request, &mut aborted).unwrap_err().message(),
            "AbortError"
        );

        let mut timed_out = |_: &str, request: &GqlHttpRequest| {
            assert_eq!(request.timeout_ms, 1);
            Err(TwitchGqlError::Timeout)
        };
        let request = TwitchGqlRequest {
            timeout_ms: 1,
            ..request
        };
        assert_eq!(
            twitch_gql(&request, &mut timed_out).unwrap_err().message(),
            "TimeoutError"
        );
    }

    #[test]
    fn loads_chat_replay_pages_with_twitchs_registered_query_up_to_a_size() {
        let mut body = String::new();
        let mut fetcher = |_: &str, request: &GqlHttpRequest| {
            body = request.body.clone();
            Ok(json_response(200, "[{\"data\":{\"video\":null}}]"))
        };
        let page = fetch_twitch_chat_replay_page(
            &mut fetcher,
            "12345",
            &ChatReplayPosition::Cursor("cursor".to_string()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            page.get("data").unwrap().get("video"),
            Some(&JsonValue::Null)
        );
        let sent = parse_json(&body).unwrap();
        let first = match &sent {
            JsonValue::Array(entries) => &entries[0],
            _ => panic!("the persisted query goes in a batch of one"),
        };
        assert_eq!(
            first.get("operationName"),
            Some(&JsonValue::String(
                "VideoCommentsByOffsetOrCursor".to_string()
            ))
        );
        assert_eq!(
            first.get("variables").unwrap().get("videoID"),
            Some(&JsonValue::String("12345".to_string()))
        );
        assert_eq!(
            first.get("variables").unwrap().get("cursor"),
            Some(&JsonValue::String("cursor".to_string()))
        );

        // Also when the response doesn't declare its length: two chunks of
        // 600_000 bytes pass the limit the caller reads up to.
        let oversized = "x".repeat(1_200_000);
        let mut fetcher = |_: &str, _: &GqlHttpRequest| Ok(json_response(200, &oversized));
        let error =
            fetch_twitch_chat_replay_page(&mut fetcher, "12345", &ChatReplayPosition::Seconds(0.0))
                .unwrap_err();
        assert!(error.message().contains("too large"), "{}", error.message());
    }

    #[test]
    fn reads_the_next_pages_cursor_from_page_info() {
        let connection =
            parse_json("{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":\"MzA=\"},\"edges\":[]}")
                .unwrap();
        let page_info = twitch_page_info(&connection).unwrap();
        assert_eq!(
            page_info,
            TwitchPageInfo {
                has_next_page: true,
                end_cursor: Some("MzA=".to_string()),
            }
        );
        assert_eq!(page_info.next_cursor(), Some("MzA="));

        // The last page names no next cursor, whatever endCursor says.
        for body in [
            "{\"pageInfo\":{\"hasNextPage\":false,\"endCursor\":\"MzA=\"}}",
            "{\"pageInfo\":{\"endCursor\":\"MzA=\"}}",
            // Only the boolean counts, as `hasNextPage === true` in the JS.
            "{\"pageInfo\":{\"hasNextPage\":\"true\",\"endCursor\":\"MzA=\"}}",
            "{\"pageInfo\":{\"hasNextPage\":1,\"endCursor\":\"MzA=\"}}",
            "{\"pageInfo\":{\"hasNextPage\":null,\"endCursor\":\"MzA=\"}}",
        ] {
            let page_info = twitch_page_info(&parse_json(body).unwrap()).unwrap();
            assert!(!page_info.has_next_page, "{body}");
            assert_eq!(page_info.next_cursor(), None, "{body}");
        }

        // A next page without a usable cursor ends the list instead of
        // asking for the same page again.
        for body in [
            "{\"pageInfo\":{\"hasNextPage\":true}}",
            "{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":null}}",
            "{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":\"\"}}",
            "{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":30}}",
            "{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":[\"MzA=\"]}}",
            "{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":\"bad cursor\"}}",
        ] {
            let page_info = twitch_page_info(&parse_json(body).unwrap()).unwrap();
            assert!(page_info.has_next_page, "{body}");
            assert_eq!(page_info.next_cursor(), None, "{body}");
        }
        let long = format!(
            "{{\"pageInfo\":{{\"hasNextPage\":true,\"endCursor\":\"{}\"}}}}",
            "a".repeat(301)
        );
        assert_eq!(
            twitch_page_info(&parse_json(&long).unwrap())
                .unwrap()
                .next_cursor(),
            None
        );
        // Every character Twitch's cursors use stays usable.
        let page_info = twitch_page_info(
            &parse_json("{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":\"31|1:=+/.-_\"}}")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(page_info.next_cursor(), Some("31|1:=+/.-_"));

        // No pageInfo to read: not a connection, or not an object.
        for body in [
            "{}",
            "{\"pageInfo\":null}",
            "{\"pageInfo\":[]}",
            "{\"pageInfo\":\"MzA=\"}",
            "[]",
            "null",
            "\"pageInfo\"",
        ] {
            assert_eq!(twitch_page_info(&parse_json(body).unwrap()), None, "{body}");
        }

        // Duplicate keys read as the last one, as in JS.
        let page_info = twitch_page_info(
            &parse_json(
                "{\"pageInfo\":{\"hasNextPage\":true,\"hasNextPage\":false,\
                 \"endCursor\":\"old\",\"endCursor\":\"MzA=\"}}",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(page_info.end_cursor.as_deref(), Some("MzA="));
        assert_eq!(page_info.next_cursor(), None);
    }

    #[test]
    fn builds_the_after_variable_for_the_next_page() {
        let variables = parse_json("{\"login\":\"someone\",\"first\":20}").unwrap();
        assert_eq!(
            with_twitch_after(&variables, Some("MzA=")).stringify(),
            "{\"login\":\"someone\",\"first\":20,\"after\":\"MzA=\"}"
        );
        // The first page asks after nothing.
        assert_eq!(
            with_twitch_after(&variables, None).stringify(),
            "{\"login\":\"someone\",\"first\":20,\"after\":null}"
        );
        assert_eq!(
            with_twitch_after(&variables, Some("")).stringify(),
            "{\"login\":\"someone\",\"first\":20,\"after\":null}"
        );

        // An existing after is replaced once, however often it appears.
        let variables =
            parse_json("{\"after\":\"old\",\"login\":\"someone\",\"after\":\"older\"}").unwrap();
        assert_eq!(
            with_twitch_after(&variables, Some("MzA=")).stringify(),
            "{\"login\":\"someone\",\"after\":\"MzA=\"}"
        );

        // Variables that are not an object start from none.
        for variables in [JsonValue::Null, JsonValue::Array(Vec::new())] {
            assert_eq!(
                with_twitch_after(&variables, Some("MzA=")).stringify(),
                "{\"after\":\"MzA=\"}"
            );
        }

        // Page by page: the cursor read off one page loads the next.
        let connection =
            parse_json("{\"pageInfo\":{\"hasNextPage\":true,\"endCursor\":\"MzA=\"}}").unwrap();
        let page_info = twitch_page_info(&connection).unwrap();
        let next = page_info.next_cursor();
        assert_eq!(
            with_twitch_after(&JsonValue::Object(Vec::new()), next).stringify(),
            "{\"after\":\"MzA=\"}"
        );
    }

    #[test]
    fn debug_never_shows_the_token() {
        let request = TwitchGqlRequest {
            query: Some("{ user }".to_string()),
            token: Some(TOKEN.to_string()),
            ..TwitchGqlRequest::default()
        };
        let shown = format!("{request:?}");
        assert!(!shown.contains(TOKEN), "{shown}");
        assert!(shown.contains("token: Some(\"<redacted>\")"), "{shown}");

        // Even an empty token is redacted, and no token stays `None`.
        let empty = TwitchGqlRequest {
            token: Some(String::new()),
            ..TwitchGqlRequest::default()
        };
        assert!(format!("{empty:?}").contains("token: Some(\"<redacted>\")"));
        let anonymous = TwitchGqlRequest::default();
        assert!(format!("{anonymous:?}").contains("token: None"));

        // The built HTTP request redacts its Authorization value,
        // whatever the header name's case, and keeps the rest.
        for name in ["Authorization", "authorization", "AUTHORIZATION"] {
            let http = GqlHttpRequest {
                headers: vec![
                    ("Client-ID".to_string(), TWITCH_TV_CLIENT_ID.to_string()),
                    (name.to_string(), format!("OAuth {TOKEN}")),
                ],
                body: "{}".to_string(),
                timeout_ms: 1,
            };
            let shown = format!("{http:?}");
            assert!(!shown.contains(TOKEN), "{shown}");
            assert!(shown.contains("<redacted>"), "{shown}");
            assert!(shown.contains(TWITCH_TV_CLIENT_ID), "{shown}");
        }
    }
}
