//! Port of `src/renderer/helpers/api/local-comment-response.js`, with the
//! `encodeProtoParams` helper it imports from `protobufParams.js` inlined.
//! The unit tests below mirror `tests/unit/local-comment-response.test.mjs`
//! (the youtubei.js parsing assertions become shape assertions on the
//! normalized tree, which is what the parser consumes).
//!
//! Fetching and `Response` construction stay with the caller, which hands
//! over status, headers, and body and rebuilds the response from
//! [`CommentFetchOutcome`]. Loosely typed Innertube JSON is the small
//! [`Value`] below, preserving object key order like JavaScript.

/// Loosely typed JSON, as parsed Innertube responses arrive.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        match self {
            Value::Object(entries) => entries.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Number(value) => *value != 0.0 && !value.is_nan(),
            Value::String(text) => !text.is_empty(),
            Value::Array(_) | Value::Object(_) => true,
        }
    }
}

/// A comment image attachment as youtubei.js parses it.
#[derive(Clone, Debug, PartialEq)]
pub struct CommentImageAttachment {
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// The image sources array.
    pub image: Value,
    pub unavailable_text: Option<String>,
    pub accessibility_label: Option<String>,
}

/// The attachment shape the comment UI and saved pins share.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedCommentImageAttachment {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub image_sources: Value,
    pub unavailable_text: Option<String>,
    pub accessibility_label: Option<String>,
}

/// Keeps the comment UI and saved pins on the same attachment shape.
pub fn parse_local_comment_image_attachment(
    attachment: Option<&CommentImageAttachment>,
) -> Option<ParsedCommentImageAttachment> {
    let attachment = attachment?;
    Some(ParsedCommentImageAttachment {
        width: attachment.width,
        height: attachment.height,
        image_sources: attachment.image.clone(),
        unavailable_text: attachment.unavailable_text.clone(),
        accessibility_label: attachment.accessibility_label.clone(),
    })
}

/// Marks the threads made from flat replies. Unlike nested replies, they
/// come in one list without their parents, so they nest by their mentions
/// instead.
pub const FLAT_REPLY_RENDERING_PRIORITY: &str = "RENDERING_PRIORITY_FLAT_REPLY";

const SKIPPED_COMMENT_TREE_KEYS: [&str; 12] = [
    "responseContext",
    "frameworkUpdates",
    "trackingParams",
    "thumbnails",
    "commentViewModel",
    "commentRenderer",
    "continuationEndpoint",
    "loggingDirectives",
    "accessibility",
    "accessibilityData",
    "buttonViewModel",
    "icon",
];

fn as_thread(item: Value) -> Value {
    if item.get("commentViewModel").is_some_and(Value::is_truthy) {
        Value::Object(vec![(
            "commentThreadRenderer".to_string(),
            Value::Object(vec![
                ("commentViewModel".to_string(), item),
                (
                    "renderingPriority".to_string(),
                    Value::String(FLAT_REPLY_RENDERING_PRIORITY.to_string()),
                ),
            ]),
        )])
    } else {
        item
    }
}

/// Walks only the subtrees that can contain comment reply renderers or
/// continuation actions, returning whether any node was mutated.
fn normalize_comment_tree(node: &mut Value) -> bool {
    let mut mutated = false;
    match node {
        Value::Array(items) => {
            for item in items {
                if normalize_comment_tree(item) {
                    mutated = true;
                }
            }
            return mutated;
        }
        Value::Object(_) => {}
        _ => return false,
    }

    if let Some(replies) = node.get_mut("commentRepliesRenderer") {
        let needs_threads = replies.get("subThreads").is_none_or(|v| !v.is_truthy())
            && matches!(replies.get("contents"), Some(Value::Array(_)));
        if needs_threads {
            if let Value::Object(entries) = replies {
                if let Some(position) = entries.iter().position(|(k, _)| k == "contents") {
                    let (_, contents) = entries.remove(position);
                    if let Value::Array(items) = contents {
                        entries.push((
                            "subThreads".to_string(),
                            Value::Array(items.into_iter().map(as_thread).collect()),
                        ));
                    }
                }
            }
            mutated = true;
        }
    }
    for key in [
        "appendContinuationItemsAction",
        "reloadContinuationItemsCommand",
    ] {
        if let Some(action) = node.get_mut(key) {
            if let Some(Value::Array(items)) = action.get_mut("continuationItems") {
                if items
                    .iter()
                    .any(|item| item.get("commentViewModel").is_some_and(Value::is_truthy))
                {
                    let taken = std::mem::take(items);
                    *items = taken.into_iter().map(as_thread).collect();
                    mutated = true;
                }
            }
        }
    }
    if let Value::Object(entries) = node {
        for (key, value) in entries.iter_mut() {
            if SKIPPED_COMMENT_TREE_KEYS.contains(&key.as_str()) {
                continue;
            }
            if matches!(value, Value::Array(_) | Value::Object(_)) && normalize_comment_tree(value)
            {
                mutated = true;
            }
        }
    }
    mutated
}

/// YouTube serves both flat and nested comment replies. youtubei.js
/// expects nested threads, including in continuation responses, for both
/// variants.
pub fn normalize_comment_response(data: &mut Value) {
    normalize_comment_tree(data);
}

/// A fetch response, reduced to what normalization reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentFetchResponse {
    pub ok: bool,
    pub status: u16,
    pub status_text: String,
    pub content_type: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// What the caller does with the response afterwards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommentFetchOutcome {
    /// Return the response as it arrived.
    Unchanged,
    /// Build a new response with this status, headers, and body.
    Rebuilt {
        status: u16,
        status_text: String,
        headers: Vec<(String, String)>,
        body: String,
    },
}

/// Normalizes a comment fetch response. `on_response` receives the JSON
/// response before it is normalized.
pub fn normalize_comment_fetch_response(
    response: &CommentFetchResponse,
    on_response: &mut dyn FnMut(&Value),
) -> CommentFetchOutcome {
    if !response.ok
        || !response
            .content_type
            .as_deref()
            .is_some_and(|content_type| content_type.contains("application/json"))
    {
        return CommentFetchOutcome::Unchanged;
    }
    let rebuilt = |headers: Vec<(String, String)>, body: String| CommentFetchOutcome::Rebuilt {
        status: response.status,
        status_text: response.status_text.clone(),
        headers,
        body,
    };
    let mut data = match parse_json(&response.body) {
        Some(data) => data,
        // The session data (`/sw.js_data`) is JSON behind a `)]}'` prefix.
        // Failing here would make youtubei.js generate the session locally,
        // and YouTube serves such sessions their replies flat, without the
        // replied-to reply.
        None => return rebuilt(response.headers.clone(), response.body.clone()),
    };
    on_response(&data);
    if !normalize_comment_tree(&mut data) {
        return rebuilt(response.headers.clone(), response.body.clone());
    }
    let headers = response
        .headers
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("content-length"))
        .cloned()
        .collect();
    rebuilt(headers, stringify_json(&data))
}

/// A protobuf field as YouTube's request parameters use them: a varint, a
/// string, or a nested message, written in the order given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtoField {
    Varint(u32, u32),
    Text(u32, String),
    Message(u32, Vec<ProtoField>),
}

/// Standard base64, URL-encoded, as YouTube's clients send these parameters.
pub fn encode_proto_params(fields: &[ProtoField]) -> String {
    let mut bytes = Vec::new();
    write_proto_fields(&mut bytes, fields);
    encode_uri_component(&base64(&bytes))
}

fn write_proto_fields(out: &mut Vec<u8>, fields: &[ProtoField]) {
    for field in fields {
        match field {
            ProtoField::Varint(number, value) => {
                write_varint(out, (*number << 3) as u64);
                write_varint(out, *value as u64);
            }
            ProtoField::Text(number, text) => {
                write_varint(out, ((*number << 3) | 2) as u64);
                write_varint(out, text.len() as u64);
                out.extend_from_slice(text.as_bytes());
            }
            ProtoField::Message(number, nested) => {
                let mut inner = Vec::new();
                write_proto_fields(&mut inner, nested);
                write_varint(out, ((*number << 3) | 2) as u64);
                write_varint(out, inner.len() as u64);
                out.extend_from_slice(&inner);
            }
        }
    }
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let value = chunk
            .iter()
            .fold(0u32, |acc, &byte| (acc << 8) | byte as u32)
            << (8 * (3 - chunk.len()));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(value >> (18 - 6 * index)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Only the mobile apps offer the Timed sort, so web sessions have no sort
/// button to follow and the comment section's continuation has to be built
/// (GetCommentsSectionParams with sort 2).
pub fn get_timed_comments_continuation(video_id: &str) -> String {
    encode_proto_params(&[
        ProtoField::Message(2, vec![ProtoField::Text(2, video_id.to_string())]),
        ProtoField::Varint(3, 6),
        ProtoField::Message(
            6,
            vec![
                ProtoField::Message(
                    4,
                    vec![
                        ProtoField::Text(4, video_id.to_string()),
                        ProtoField::Varint(6, 2),
                        ProtoField::Varint(15, 2),
                    ],
                ),
                ProtoField::Text(8, "comments-section".to_string()),
            ],
        ),
    ])
}

/// One Timed comment with the video time it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedCommentPayload {
    pub seconds: f64,
    pub comment: Value,
    pub toolbar_state: Option<Value>,
}

/// Pairs the comments of a Timed response with the video time they belong
/// to. The timed list also holds welcome and end messages, which have no
/// comment.
pub fn get_timed_comment_payloads(data: &Value) -> Vec<TimedCommentPayload> {
    let empty = Vec::new();
    let mutations = match data
        .get("frameworkUpdates")
        .and_then(|updates| updates.get("entityBatchUpdate"))
        .and_then(|batch| batch.get("mutations"))
    {
        Some(Value::Array(mutations)) => mutations,
        _ => &empty,
    };
    let payloads: Vec<Value> = mutations
        .iter()
        .map(|mutation| {
            mutation
                .get("payload")
                .cloned()
                .unwrap_or(Value::Object(Vec::new()))
        })
        .collect();
    let mut comments: Vec<(Option<String>, Value)> = Vec::new();
    let mut toolbar_states: Vec<(Option<String>, Value)> = Vec::new();
    for payload in &payloads {
        if let Some(comment) = payload
            .get("commentEntityPayload")
            .filter(|v| v.is_truthy())
        {
            let id = comment
                .get("properties")
                .and_then(|properties| properties.get("commentId"))
                .and_then(Value::as_str)
                .map(str::to_string);
            upsert(&mut comments, id, comment.clone());
        }
        if let Some(state) = payload
            .get("engagementToolbarStateEntityPayload")
            .filter(|v| v.is_truthy())
        {
            let key = state.get("key").and_then(Value::as_str).map(str::to_string);
            upsert(&mut toolbar_states, key, state.clone());
        }
    }

    let mut timed = Vec::new();
    for payload in &payloads {
        let sections = match payload
            .get("timedMarkersListSyncEntity")
            .and_then(|entity| entity.get("timedListData"))
            .and_then(|list| list.get("sections"))
        {
            Some(Value::Array(sections)) => sections.clone(),
            _ => continue,
        };
        for section in &sections {
            let items = match section.get("timedSyncDataList") {
                Some(Value::Array(items)) => items,
                _ => continue,
            };
            for item in items {
                let sync_id = item
                    .get("syncItemId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let Some(comment) = lookup(&comments, &sync_id) else {
                    continue;
                };
                let mut comment = comment.clone();
                if let Some(Value::Array(runs)) = comment
                    .get_mut("properties")
                    .and_then(|properties| properties.get_mut("content"))
                    .and_then(|content| content.get_mut("commandRuns"))
                {
                    for run in runs {
                        if let Some(command) = run
                            .get_mut("onTap")
                            .and_then(|on_tap| on_tap.get_mut("innertubeCommand"))
                        {
                            add_web_command_metadata(command);
                        }
                    }
                }
                let toolbar_key = comment
                    .get("properties")
                    .and_then(|properties| properties.get("toolbarStateKey"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let seconds = match item.get("videoTimeMs") {
                    Some(Value::Number(ms)) => ms / 1000.0,
                    Some(Value::String(ms)) => {
                        ms.trim().parse::<f64>().unwrap_or(f64::NAN) / 1000.0
                    }
                    _ => f64::NAN,
                };
                timed.push(TimedCommentPayload {
                    seconds,
                    comment,
                    toolbar_state: lookup(&toolbar_states, &toolbar_key).cloned(),
                });
            }
        }
    }
    // JavaScript's sort is stable; NaN seconds compare equal there.
    timed.sort_by(|first, second| {
        first
            .seconds
            .partial_cmp(&second.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    timed
}

fn upsert(map: &mut Vec<(Option<String>, Value)>, key: Option<String>, value: Value) {
    if let Some(entry) = map.iter_mut().find(|(existing, _)| *existing == key) {
        entry.1 = value;
    } else {
        map.push((key, value));
    }
}

fn lookup<'a>(map: &'a [(Option<String>, Value)], key: &Option<String>) -> Option<&'a Value> {
    map.iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value)
}

/// Android comment links lack the web metadata that youtubei.js reads link
/// types and URLs from. External links keep their URL in the urlEndpoint.
fn add_web_command_metadata(command: &mut Value) {
    if command.get("commandMetadata").is_some_and(Value::is_truthy) {
        return;
    }
    let metadata = if let Some(watch) = command.get("watchEndpoint").filter(|v| v.is_truthy()) {
        let video_id = watch
            .get("videoId")
            .and_then(Value::as_str)
            .unwrap_or("undefined");
        let start = watch.get("startTimeSeconds").filter(|v| v.is_truthy());
        let url = match start {
            Some(Value::Number(seconds)) => {
                format!("/watch?v={video_id}&t={}s", format_number(*seconds))
            }
            Some(Value::String(seconds)) => format!("/watch?v={video_id}&t={seconds}s"),
            _ => format!("/watch?v={video_id}"),
        };
        Some((url, "WEB_PAGE_TYPE_WATCH"))
    } else if let Some(browse) = command.get("browseEndpoint").filter(|v| v.is_truthy()) {
        let browse_id = browse.get("browseId").and_then(Value::as_str);
        let url = browse
            .get("canonicalBaseUrl")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("/channel/{}", browse_id.unwrap_or("undefined")));
        let page_type = if browse_id.is_some_and(|id| id.starts_with("UC")) {
            "WEB_PAGE_TYPE_CHANNEL"
        } else {
            "WEB_PAGE_TYPE_BROWSE"
        };
        Some((url, page_type))
    } else {
        None
    };
    if let Some((url, page_type)) = metadata {
        if let Value::Object(entries) = command {
            entries.push((
                "commandMetadata".to_string(),
                Value::Object(vec![(
                    "webCommandMetadata".to_string(),
                    Value::Object(vec![
                        ("url".to_string(), Value::String(url)),
                        (
                            "webPageType".to_string(),
                            Value::String(page_type.to_string()),
                        ),
                    ]),
                )]),
            ));
        }
    }
}

// --- Minimal JSON parse/stringify for Value ---

pub fn parse_json(text: &str) -> Option<Value> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let value = parse_json_value(bytes, &mut index)?;
    skip_json_space(bytes, &mut index);
    (index == bytes.len()).then_some(value)
}

fn skip_json_space(bytes: &[u8], index: &mut usize) {
    while *index < bytes.len() && matches!(bytes[*index], b' ' | b'\t' | b'\n' | b'\r') {
        *index += 1;
    }
}

fn parse_json_value(bytes: &[u8], index: &mut usize) -> Option<Value> {
    skip_json_space(bytes, index);
    match *bytes.get(*index)? {
        b'{' => {
            *index += 1;
            let mut entries = Vec::new();
            skip_json_space(bytes, index);
            if bytes.get(*index) == Some(&b'}') {
                *index += 1;
                return Some(Value::Object(entries));
            }
            loop {
                let key = match parse_json_value(bytes, index)? {
                    Value::String(key) => key,
                    _ => return None,
                };
                skip_json_space(bytes, index);
                if bytes.get(*index) != Some(&b':') {
                    return None;
                }
                *index += 1;
                let value = parse_json_value(bytes, index)?;
                entries.push((key, value));
                skip_json_space(bytes, index);
                match bytes.get(*index) {
                    Some(b',') => *index += 1,
                    Some(b'}') => {
                        *index += 1;
                        return Some(Value::Object(entries));
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *index += 1;
            let mut items = Vec::new();
            skip_json_space(bytes, index);
            if bytes.get(*index) == Some(&b']') {
                *index += 1;
                return Some(Value::Array(items));
            }
            loop {
                items.push(parse_json_value(bytes, index)?);
                skip_json_space(bytes, index);
                match bytes.get(*index) {
                    Some(b',') => *index += 1,
                    Some(b']') => {
                        *index += 1;
                        return Some(Value::Array(items));
                    }
                    _ => return None,
                }
            }
        }
        b'"' => parse_json_string(bytes, index).map(Value::String),
        b't' => parse_json_literal(bytes, index, "true", Value::Bool(true)),
        b'f' => parse_json_literal(bytes, index, "false", Value::Bool(false)),
        b'n' => parse_json_literal(bytes, index, "null", Value::Null),
        _ => {
            let start = *index;
            while *index < bytes.len()
                && matches!(
                    bytes[*index],
                    b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                )
            {
                *index += 1;
            }
            std::str::from_utf8(&bytes[start..*index])
                .ok()?
                .parse::<f64>()
                .ok()
                .map(Value::Number)
        }
    }
}

fn parse_json_literal(
    bytes: &[u8],
    index: &mut usize,
    literal: &str,
    value: Value,
) -> Option<Value> {
    if bytes[*index..].starts_with(literal.as_bytes()) {
        *index += literal.len();
        Some(value)
    } else {
        None
    }
}

fn parse_json_string(bytes: &[u8], index: &mut usize) -> Option<String> {
    *index += 1; // opening quote
    let mut out = String::new();
    loop {
        let byte = *bytes.get(*index)?;
        *index += 1;
        match byte {
            b'"' => return Some(out),
            b'\\' => {
                let escape = *bytes.get(*index)?;
                *index += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = parse_hex4(bytes, index)?;
                        if (0xd800..0xdc00).contains(&code) {
                            // Surrogate pair.
                            if bytes.get(*index) == Some(&b'\\')
                                && bytes.get(*index + 1) == Some(&b'u')
                            {
                                *index += 2;
                                let low = parse_hex4(bytes, index)?;
                                let combined = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                                out.push(char::from_u32(combined)?);
                            } else {
                                out.push('\u{fffd}');
                            }
                        } else {
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                    }
                    _ => return None,
                }
            }
            _ => {
                // Reassemble the UTF-8 sequence starting at this byte.
                let start = *index - 1;
                let width = if byte >= 0xf0 {
                    4
                } else if byte >= 0xe0 {
                    3
                } else if byte >= 0xc0 {
                    2
                } else {
                    1
                };
                let end = start + width;
                out.push_str(std::str::from_utf8(bytes.get(start..end)?).ok()?);
                *index = end;
            }
        }
    }
}

fn parse_hex4(bytes: &[u8], index: &mut usize) -> Option<u32> {
    let text = std::str::from_utf8(bytes.get(*index..*index + 4)?).ok()?;
    *index += 4;
    u32::from_str_radix(text, 16).ok()
}

pub fn stringify_json(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&format_number(*number)),
        Value::String(text) => write_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        Value::Object(entries) => {
            out.push('{');
            for (index, (key, entry)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_string(key, out);
                out.push(':');
                write_json(entry, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn format_number(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else if number.is_finite() {
        format!("{number}")
    } else {
        "null".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(entries: Vec<(&str, Value)>) -> Value {
        Value::Object(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    fn text(value: &str) -> Value {
        Value::String(value.to_string())
    }

    fn comment(id: &str) -> Value {
        obj(vec![(
            "commentViewModel",
            obj(vec![("commentId", text(id)), ("commentKey", text(id))]),
        )])
    }

    fn continuation(token: &str) -> Value {
        obj(vec![(
            "continuationItemRenderer",
            obj(vec![(
                "continuationEndpoint",
                obj(vec![(
                    "continuationCommand",
                    obj(vec![("token", text(token))]),
                )]),
            )]),
        )])
    }

    fn thread_comment_ids(sub_threads: &Value) -> Vec<String> {
        match sub_threads {
            Value::Array(items) => items
                .iter()
                .filter_map(|item| {
                    item.get("commentThreadRenderer")?
                        .get("commentViewModel")?
                        .get("commentViewModel")?
                        .get("commentId")?
                        .as_str()
                        .map(str::to_string)
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn flat_replies_become_threads_with_the_flat_priority() {
        let mut data = obj(vec![(
            "commentThreadRenderer",
            obj(vec![
                ("commentViewModel", comment("parent")),
                (
                    "replies",
                    obj(vec![(
                        "commentRepliesRenderer",
                        obj(vec![(
                            "contents",
                            Value::Array(vec![continuation("first")]),
                        )]),
                    )]),
                ),
            ]),
        )]);
        normalize_comment_response(&mut data);
        let replies = data
            .get("commentThreadRenderer")
            .and_then(|thread| thread.get("replies"))
            .and_then(|replies| replies.get("commentRepliesRenderer"))
            .expect("replies renderer");
        assert!(replies.get("contents").is_none());
        let sub_threads = replies.get("subThreads").expect("subThreads");
        // The continuation stays a continuation; flat replies become threads.
        assert_eq!(thread_comment_ids(sub_threads), Vec::<String>::new());

        let mut page = obj(vec![(
            "onResponseReceivedEndpoints",
            Value::Array(vec![obj(vec![(
                "appendContinuationItemsAction",
                obj(vec![(
                    "continuationItems",
                    Value::Array(vec![comment("reply-1"), continuation("second")]),
                )]),
            )])]),
        )]);
        normalize_comment_response(&mut page);
        let items = page
            .get("onResponseReceivedEndpoints")
            .and_then(|endpoints| match endpoints {
                Value::Array(endpoints) => endpoints.first(),
                _ => None,
            })
            .and_then(|endpoint| endpoint.get("appendContinuationItemsAction"))
            .and_then(|action| action.get("continuationItems"))
            .expect("continuation items");
        assert_eq!(thread_comment_ids(items), vec!["reply-1".to_string()]);
        let priority = match items {
            Value::Array(items) => items[0]
                .get("commentThreadRenderer")
                .and_then(|thread| thread.get("renderingPriority"))
                .and_then(Value::as_str)
                .map(str::to_string),
            _ => None,
        };
        assert_eq!(priority.as_deref(), Some(FLAT_REPLY_RENDERING_PRIORITY));
    }

    #[test]
    fn prefixed_session_data_passes_through() {
        let body = ")]}'\n[[\"session\"]]";
        let response = CommentFetchResponse {
            ok: true,
            status: 200,
            status_text: "OK".to_string(),
            content_type: Some("application/json; charset=utf-8".to_string()),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.to_string(),
        };
        let outcome = normalize_comment_fetch_response(&response, &mut |_| {
            panic!("only JSON responses are reported")
        });
        assert_eq!(
            outcome,
            CommentFetchOutcome::Rebuilt {
                status: 200,
                status_text: "OK".to_string(),
                headers: response.headers.clone(),
                body: body.to_string(),
            }
        );
    }

    #[test]
    fn nested_reply_threads_and_unrelated_fields_are_preserved() {
        let mut data = obj(vec![
            (
                "commentThreadRenderer",
                obj(vec![
                    ("commentViewModel", comment("parent")),
                    (
                        "replies",
                        obj(vec![(
                            "commentRepliesRenderer",
                            obj(vec![(
                                "subThreads",
                                Value::Array(vec![obj(vec![(
                                    "commentThreadRenderer",
                                    obj(vec![("commentViewModel", comment("nested"))]),
                                )])]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "frameworkUpdates",
                obj(vec![(
                    "entityBatchUpdate",
                    obj(vec![("mutations", Value::Array(Vec::new()))]),
                )]),
            ),
        ]);
        let expected = data.clone();
        normalize_comment_response(&mut data);
        assert_eq!(data, expected);
    }

    #[test]
    fn inline_flat_replies_need_no_continuation() {
        let mut data = obj(vec![(
            "commentThreadRenderer",
            obj(vec![(
                "replies",
                obj(vec![(
                    "commentRepliesRenderer",
                    obj(vec![("contents", Value::Array(vec![comment("inline")]))]),
                )]),
            )]),
        )]);
        normalize_comment_response(&mut data);
        let sub_threads = data
            .get("commentThreadRenderer")
            .and_then(|thread| thread.get("replies"))
            .and_then(|replies| replies.get("commentRepliesRenderer"))
            .and_then(|renderer| renderer.get("subThreads"))
            .expect("subThreads");
        assert_eq!(thread_comment_ids(sub_threads), vec!["inline".to_string()]);
    }

    #[test]
    fn image_attachments_keep_the_shared_shape() {
        let attachment = CommentImageAttachment {
            width: Some(120.0),
            height: Some(240.0),
            image: Value::Array(vec![obj(vec![(
                "url",
                text("https://i.ytimg.com/c_exp/comment/animated.webp?rs=signed"),
            )])]),
            unavailable_text: Some("GIF unavailable".to_string()),
            accessibility_label: Some("Comment image attachment".to_string()),
        };
        let parsed = parse_local_comment_image_attachment(Some(&attachment)).expect("parsed");
        assert_eq!(parsed.width, Some(120.0));
        assert_eq!(parsed.height, Some(240.0));
        assert_eq!(parsed.unavailable_text.as_deref(), Some("GIF unavailable"));
        assert_eq!(
            parsed.accessibility_label.as_deref(),
            Some("Comment image attachment")
        );
        match &parsed.image_sources {
            Value::Array(sources) => assert_eq!(
                sources[0].get("url").and_then(Value::as_str),
                Some("https://i.ytimg.com/c_exp/comment/animated.webp?rs=signed")
            ),
            other => panic!("expected sources array, got {other:?}"),
        }

        let unavailable = CommentImageAttachment {
            width: None,
            height: None,
            image: Value::Array(Vec::new()),
            unavailable_text: Some("Image unavailable".to_string()),
            accessibility_label: None,
        };
        let parsed = parse_local_comment_image_attachment(Some(&unavailable)).expect("parsed");
        assert_eq!(parsed.image_sources, Value::Array(Vec::new()));
        assert_eq!(
            parsed.unavailable_text.as_deref(),
            Some("Image unavailable")
        );
        assert_eq!(parse_local_comment_image_attachment(None), None);
    }

    #[test]
    fn timed_comments_pair_with_their_video_time() {
        let timed_comment = |id: &str, likes: &str| {
            obj(vec![(
                "commentEntityPayload",
                obj(vec![
                    ("key", text(&format!("{id}-key"))),
                    (
                        "properties",
                        obj(vec![
                            ("commentId", text(id)),
                            (
                                "content",
                                obj(vec![
                                    ("content", text(&format!("Comment {id} 0:42 @mention"))),
                                    (
                                        "commandRuns",
                                        Value::Array(vec![
                                            obj(vec![(
                                                "onTap",
                                                obj(vec![(
                                                    "innertubeCommand",
                                                    obj(vec![(
                                                        "watchEndpoint",
                                                        obj(vec![
                                                            ("videoId", text("video")),
                                                            (
                                                                "startTimeSeconds",
                                                                Value::Number(42.0),
                                                            ),
                                                        ]),
                                                    )]),
                                                )]),
                                            )]),
                                            obj(vec![(
                                                "onTap",
                                                obj(vec![(
                                                    "innertubeCommand",
                                                    obj(vec![(
                                                        "browseEndpoint",
                                                        obj(vec![
                                                            ("browseId", text("UCmention")),
                                                            ("canonicalBaseUrl", text("/@mention")),
                                                        ]),
                                                    )]),
                                                )]),
                                            )]),
                                        ]),
                                    ),
                                ]),
                            ),
                            ("toolbarStateKey", text(&format!("{id}-toolbar"))),
                        ]),
                    ),
                    ("toolbar", obj(vec![("likeCountNotliked", text(likes))])),
                ]),
            )])
        };
        let data = obj(vec![(
            "frameworkUpdates",
            obj(vec![(
                "entityBatchUpdate",
                obj(vec![(
                    "mutations",
                    Value::Array(vec![
                        obj(vec![("payload", timed_comment("second", "5"))]),
                        obj(vec![("payload", timed_comment("first", "1K"))]),
                        obj(vec![(
                            "payload",
                            obj(vec![(
                                "engagementToolbarStateEntityPayload",
                                obj(vec![
                                    ("key", text("first-toolbar")),
                                    ("heartState", text("TOOLBAR_HEART_STATE_HEARTED")),
                                ]),
                            )]),
                        )]),
                        obj(vec![(
                            "payload",
                            obj(vec![(
                                "timedMarkersListSyncEntity",
                                obj(vec![(
                                    "timedListData",
                                    obj(vec![(
                                        "sections",
                                        Value::Array(vec![obj(vec![(
                                            "timedSyncDataList",
                                            Value::Array(vec![
                                                obj(vec![
                                                    ("videoTimeMs", text("0")),
                                                    (
                                                        "syncItemId",
                                                        text("timed_comments_welcome_sync_id"),
                                                    ),
                                                ]),
                                                obj(vec![
                                                    ("videoTimeMs", text("42000")),
                                                    ("syncItemId", text("second")),
                                                ]),
                                                obj(vec![
                                                    ("videoTimeMs", text("1500")),
                                                    ("syncItemId", text("first")),
                                                ]),
                                                obj(vec![
                                                    ("videoTimeMs", text("90000")),
                                                    (
                                                        "syncItemId",
                                                        text("timed_comments_end_sync_id"),
                                                    ),
                                                ]),
                                            ]),
                                        )])]),
                                    )]),
                                )]),
                            )]),
                        )]),
                    ]),
                )]),
            )]),
        )]);

        let payloads = get_timed_comment_payloads(&data);
        let summary: Vec<(f64, String)> = payloads
            .iter()
            .map(|payload| {
                (
                    payload.seconds,
                    payload
                        .comment
                        .get("properties")
                        .and_then(|properties| properties.get("commentId"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![(1.5, "first".to_string()), (42.0, "second".to_string())]
        );
        assert_eq!(
            payloads[0]
                .toolbar_state
                .as_ref()
                .and_then(|state| state.get("heartState"))
                .and_then(Value::as_str),
            Some("TOOLBAR_HEART_STATE_HEARTED")
        );
        // Android links gain the web metadata link parsing needs.
        let runs = payloads[0]
            .comment
            .get("properties")
            .and_then(|properties| properties.get("content"))
            .and_then(|content| content.get("commandRuns"))
            .expect("command runs");
        if let Value::Array(runs) = runs {
            let metadata = |run: &Value| {
                run.get("onTap")
                    .and_then(|on_tap| on_tap.get("innertubeCommand"))
                    .and_then(|command| command.get("commandMetadata"))
                    .and_then(|metadata| metadata.get("webCommandMetadata"))
                    .cloned()
            };
            let watch = metadata(&runs[0]).expect("watch metadata");
            assert_eq!(
                watch.get("url").and_then(Value::as_str),
                Some("/watch?v=video&t=42s")
            );
            assert_eq!(
                watch.get("webPageType").and_then(Value::as_str),
                Some("WEB_PAGE_TYPE_WATCH")
            );
            let browse = metadata(&runs[1]).expect("browse metadata");
            assert_eq!(browse.get("url").and_then(Value::as_str), Some("/@mention"));
            assert_eq!(
                browse.get("webPageType").and_then(Value::as_str),
                Some("WEB_PAGE_TYPE_CHANNEL")
            );
        } else {
            panic!("expected command runs array");
        }
        assert!(get_timed_comment_payloads(&obj(Vec::new())).is_empty());
    }

    #[test]
    fn timed_continuation_is_proto_params() {
        // Round-trip through the same field layout the JS builds.
        let encoded = get_timed_comments_continuation("video");
        assert_eq!(
            encoded,
            "EgcSBXZpZGVvGAYyHyILIgV2aWRlbzACeAJCEGNvbW1lbnRzLXNlY3Rpb24%3D"
        );
        assert_eq!(encoded, get_timed_comments_continuation("video"));
        assert_ne!(encoded, get_timed_comments_continuation("other"));
    }
}
