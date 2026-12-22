//! Port of `src/commentPins.js`.
//!
//! Personal comment pins shared by the main and renderer processes: the IDs
//! of the pinned comments of a video or post, with sanitized copies that stay
//! shown when YouTube no longer returns them, plus the sync merge rules.
//!
//! Caller boundary: untyped JS values are represented by [`Value`], whose
//! object entries keep insertion order like a JS object. `None` inputs that
//! the original treats as a non-object are `Value::Null` (or any non-object
//! variant). Numbers are `f64`, exactly as in JS. The `https:` check on image
//! sources accepts an `https:` URL with a non-empty authority or path and no
//! whitespace, which covers the URLs the original's `new URL` accepts here.

use std::collections::BTreeMap;

pub const REPLY_PIN_MARKER_PREFIX: &str = "opentubex-reply-pin:";

const COMMENT_STRING_FIELDS: [&str; 12] = [
    "author",
    "authorId",
    "authorLink",
    "authorThumb",
    "creatorThumbnail",
    "dataType",
    "memberIconUrl",
    "text",
    "time",
    "translatedLanguage",
    "translatedText",
    "translationText",
];
const COMMENT_BOOLEAN_FIELDS: [&str; 11] = [
    "authorVerified",
    "authorVerifiedArtist",
    "hasOwnerReplied",
    "isEdited",
    "isFlatReply",
    "isHearted",
    "isMember",
    "isOwner",
    "isPinned",
    "showReplies",
    "showTranslated",
];
const COMMENT_NUMBER_FIELDS: [&str; 3] = ["likes", "numReplies", "published"];

// The latest time a Date holds. Later times are corrupt, as no clock reaches them.
const MAX_PIN_UPDATED_AT: f64 = 8.64e15;

/// An untyped JS value, as read from storage or sync.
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

    fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    fn is_object(&self) -> bool {
        matches!(self, Value::Object(_))
    }
}

/// `JSON.stringify` for the values this module compares.
pub fn json_stringify(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if !n.is_finite() {
                "null".to_string()
            } else if *n == n.trunc() && n.abs() < 1e21 {
                format!("{}", *n as i128)
            } else {
                // Rust prints the shortest round-trip form, like JS.
                let s = format!("{n}");
                s
            }
        }
        Value::String(s) => json_string(s),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_stringify).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}:{}", json_string(k), json_stringify(v)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// JS `encodeURIComponent`.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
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

/// The time of a change saved over a record of time `saved_at`, which outranks
/// it even when the clock went back.
pub fn next_pin_updated_at(at: f64, saved_at: f64) -> f64 {
    // At the limit, the change ties with the saved record, which merges both.
    at.max(saved_at + 1.0).min(MAX_PIN_UPDATED_AT)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommentPinState {
    pub comment_ids: Vec<String>,
    pub comment_snapshots: Vec<Value>,
    pub updated_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommentPinRecord {
    pub id: String,
    pub state: CommentPinState,
}

pub fn get_reply_pin_marker_prefix(root_comment_id: &str) -> String {
    format!(
        "{REPLY_PIN_MARKER_PREFIX}{}:",
        encode_uri_component(root_comment_id)
    )
}

fn sanitize_image_dimensions(image: &Value) -> Vec<(String, Value)> {
    ["width", "height"]
        .into_iter()
        .filter_map(|field| match image.get(field) {
            Some(Value::Number(n)) if n.is_finite() && *n > 0.0 => {
                Some((field.to_string(), Value::Number(*n)))
            }
            _ => None,
        })
        .collect()
}

fn is_https_url(url: &str) -> bool {
    // `new URL(url).protocol === 'https:'`
    let Some(rest) = url.strip_prefix("https:") else {
        return false;
    };
    !rest.is_empty() && !rest.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn sanitize_image_attachment(attachment: &Value) -> Option<Value> {
    if !attachment.is_object() {
        return None;
    }
    let sources: Vec<Value> = match attachment.get("image").and_then(|i| i.get("sources")) {
        Some(Value::Array(sources)) => sources
            .iter()
            .filter(|source| {
                source.is_object()
                    && source
                        .get("url")
                        .and_then(Value::as_str)
                        .is_some_and(is_https_url)
            })
            .map(|source| {
                let mut entry = vec![(
                    "url".to_string(),
                    Value::String(source.get("url").unwrap().as_str().unwrap().to_string()),
                )];
                entry.extend(sanitize_image_dimensions(source));
                Value::Object(entry)
            })
            .collect(),
        _ => Vec::new(),
    };
    let unavailable = attachment.get("unavailableText").and_then(Value::as_str);
    if sources.is_empty() && unavailable.is_none_or(|t| t.is_empty()) {
        return None;
    }
    let mut snapshot = sanitize_image_dimensions(attachment);
    snapshot.push((
        "image".to_string(),
        Value::Object(vec![("sources".to_string(), Value::Array(sources))]),
    ));
    if let Some(text) = unavailable {
        snapshot.push((
            "unavailableText".to_string(),
            Value::String(text.to_string()),
        ));
    }
    if let Some(label) = attachment
        .get("rendererContext")
        .and_then(|r| r.get("accessibilityContext"))
        .and_then(|a| a.get("label"))
        .and_then(Value::as_str)
    {
        snapshot.push((
            "rendererContext".to_string(),
            Value::Object(vec![(
                "accessibilityContext".to_string(),
                Value::Object(vec![(
                    "label".to_string(),
                    Value::String(label.to_string()),
                )]),
            )]),
        ));
    }
    Some(Value::Object(snapshot))
}

pub fn sanitize_comment_snapshot(comment: &Value) -> Option<Value> {
    if !comment.is_object() {
        return None;
    }
    let id = comment.get("id").and_then(Value::as_str)?;
    if id.is_empty()
        || comment.get("author").and_then(Value::as_str).is_none()
        || comment.get("text").and_then(Value::as_str).is_none()
    {
        return None;
    }
    let Some(Value::Array(replies)) = comment.get("replies") else {
        return None;
    };

    let mut snapshot: Vec<(String, Value)> = vec![
        ("id".to_string(), Value::String(id.to_string())),
        ("hasReplyToken".to_string(), Value::Bool(false)),
        ("replies".to_string(), Value::Array(Vec::new())),
    ];
    for field in COMMENT_STRING_FIELDS {
        if let Some(value) = comment.get(field).and_then(Value::as_str) {
            snapshot.push((field.to_string(), Value::String(value.to_string())));
        }
    }
    for field in COMMENT_BOOLEAN_FIELDS {
        if let Some(Value::Bool(value)) = comment.get(field) {
            snapshot.push((field.to_string(), Value::Bool(*value)));
        }
    }
    for field in COMMENT_NUMBER_FIELDS {
        if let Some(Value::Number(value)) = comment.get(field) {
            if value.is_finite() {
                snapshot.push((field.to_string(), Value::Number(*value)));
            }
        }
    }
    if let Some(attachment) = comment
        .get("imageAttachment")
        .and_then(sanitize_image_attachment)
    {
        snapshot.push(("imageAttachment".to_string(), attachment));
    }
    let replies: Vec<Value> = replies
        .iter()
        .filter_map(sanitize_comment_snapshot)
        .collect();
    snapshot[2].1 = Value::Array(replies);
    Some(Value::Object(snapshot))
}

pub fn normalize_pin_state(pin_state: &Value) -> CommentPinState {
    if !pin_state.is_object() {
        return CommentPinState::default();
    }
    let comment_ids: Vec<String> = match pin_state.get("commentIds") {
        Some(Value::Array(ids)) => ids
            .iter()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    let comment_snapshots: Vec<Value> = match pin_state.get("commentSnapshots") {
        Some(Value::Array(snapshots)) => snapshots
            .iter()
            .filter_map(sanitize_comment_snapshot)
            .filter(|snapshot| {
                let id = snapshot.get("id").and_then(Value::as_str).unwrap_or("");
                comment_ids.iter().any(|pinned| pinned == id)
                    || has_pinned_comment_reply(&comment_ids, id)
            })
            .collect(),
        _ => Vec::new(),
    };
    // Pins saved before they synced have no time, which every change is newer
    // than. Devices whose clocks are ahead save times in the future, but no
    // corrupt value may outrank every later change.
    let updated_at = match pin_state.get("updatedAt") {
        Some(Value::Number(n))
            if n.fract() == 0.0
                && n.abs() <= 9_007_199_254_740_991.0
                && *n > 0.0
                && *n <= MAX_PIN_UPDATED_AT =>
        {
            *n
        }
        _ => 0.0,
    };
    CommentPinState {
        comment_ids,
        comment_snapshots,
        updated_at,
    }
}

pub fn has_pinned_comment_reply(comment_ids: &[String], root_comment_id: &str) -> bool {
    let marker_prefix = get_reply_pin_marker_prefix(root_comment_id);
    comment_ids
        .iter()
        .any(|comment_id| comment_id.starts_with(&marker_prefix))
}

/// Reads one video's or post's saved pins; `None` for a record that is no pin
/// record.
pub fn normalize_comment_pin_record(record: &Value) -> Option<CommentPinRecord> {
    if !record.is_object() {
        return None;
    }
    let id = record.get("_id").and_then(Value::as_str)?;
    if id.is_empty() {
        return None;
    }
    let state = normalize_pin_state(record);
    // A record without pins and time removes nothing.
    if state.comment_ids.is_empty() && state.updated_at == 0.0 {
        None
    } else {
        Some(CommentPinRecord {
            id: id.to_string(),
            state,
        })
    }
}

fn pin_state_text(state: &CommentPinState) -> String {
    json_stringify(&Value::Array(vec![
        Value::Array(
            state
                .comment_ids
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
        Value::Array(state.comment_snapshots.clone()),
    ]))
}

fn state_value(state: &CommentPinState) -> Value {
    Value::Object(vec![
        (
            "commentIds".to_string(),
            Value::Array(
                state
                    .comment_ids
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        ),
        (
            "commentSnapshots".to_string(),
            Value::Array(state.comment_snapshots.clone()),
        ),
        ("updatedAt".to_string(), Value::Number(state.updated_at)),
    ])
}

fn snapshot_id(snapshot: &Value) -> &str {
    snapshot.get("id").and_then(Value::as_str).unwrap_or("")
}

fn snapshot_replies(snapshot: &Value) -> Vec<Value> {
    match snapshot.get("replies") {
        Some(Value::Array(replies)) => replies.clone(),
        _ => Vec::new(),
    }
}

/// Combines two devices' copies of the same comments, keeping the replies of
/// both, and picks alike on every device whichever copy it has first.
fn combine_snapshots(left: &[Value], right: &[Value]) -> Vec<Value> {
    let mut by_id: Vec<Value> = Vec::new();
    for snapshot in left.iter().chain(right) {
        let Some(position) = by_id
            .iter()
            .position(|s| snapshot_id(s) == snapshot_id(snapshot))
        else {
            by_id.push(snapshot.clone());
            continue;
        };
        let other = by_id[position].clone();
        // Replies combine on their own, so the combined copy keeps winning.
        let without_replies = |value: &Value| match value {
            Value::Object(entries) => json_stringify(&Value::Object(
                entries
                    .iter()
                    .filter(|(k, _)| k != "replies")
                    .cloned()
                    .collect(),
            )),
            _ => json_stringify(value),
        };
        let (first, second) = if without_replies(snapshot) > without_replies(&other) {
            (snapshot.clone(), other)
        } else {
            (other, snapshot.clone())
        };
        let replies = combine_snapshots(&snapshot_replies(&first), &snapshot_replies(&second));
        let mut combined = match first {
            Value::Object(entries) => entries,
            _ => Vec::new(),
        };
        match combined.iter_mut().find(|(k, _)| k == "replies") {
            Some(entry) => entry.1 = Value::Array(replies),
            None => combined.push(("replies".to_string(), Value::Array(replies))),
        }
        by_id[position] = Value::Object(combined);
    }
    by_id.sort_by(|a, b| snapshot_id(a).cmp(snapshot_id(b)));
    by_id
}

/// The pins of every video and post, by storage key, as sync shares them. A
/// video whose last pin was removed keeps an entry without pins that holds
/// the time of the removal, so sync removes the pins elsewhere too. Entries
/// are sorted by key, as in the original.
pub fn normalize_comment_pins(value: &Value) -> Vec<(String, CommentPinState)> {
    let Value::Object(entries) = value else {
        return Vec::new();
    };
    let mut pins: Vec<(String, CommentPinState)> = entries
        .iter()
        .filter_map(|(content_key, pin_state)| {
            let mut record = match pin_state {
                Value::Object(fields) => fields.clone(),
                _ => Vec::new(),
            };
            record.retain(|(k, _)| k != "_id");
            record.push(("_id".to_string(), Value::String(content_key.clone())));
            normalize_comment_pin_record(&Value::Object(record))
                .map(|record| (content_key.clone(), record.state))
        })
        .collect();
    pins.sort_by(|a, b| a.0.cmp(&b.0));
    pins
}

/// Combines the pins of devices: the last change of each video's pins wins.
/// Pins saved before they synced are combined instead.
pub fn merge_comment_pins(values: &[Value]) -> Vec<(String, CommentPinState)> {
    let mut merged: BTreeMap<String, CommentPinState> = BTreeMap::new();
    for value in values {
        for (content_key, pin_state) in normalize_comment_pins(value) {
            match merged.get(&content_key) {
                None => {
                    merged.insert(content_key, pin_state);
                }
                Some(existing) if pin_state.updated_at > existing.updated_at => {
                    merged.insert(content_key, pin_state);
                }
                Some(existing)
                    if pin_state.updated_at == existing.updated_at
                        && pin_state_text(&pin_state) != pin_state_text(existing) =>
                {
                    // Sorted, so every device combines them alike and the
                    // result stays put.
                    let mut comment_ids: Vec<String> = existing
                        .comment_ids
                        .iter()
                        .chain(&pin_state.comment_ids)
                        .cloned()
                        .collect();
                    comment_ids.sort();
                    comment_ids.dedup();
                    let combined = CommentPinState {
                        comment_ids,
                        comment_snapshots: combine_snapshots(
                            &existing.comment_snapshots,
                            &pin_state.comment_snapshots,
                        ),
                        updated_at: existing.updated_at,
                    };
                    // The original re-normalizes, dropping snapshots whose
                    // pins are gone.
                    let normalized = normalize_pin_state(&state_value(&combined));
                    merged.insert(content_key, normalized);
                }
                _ => {}
            }
        }
    }
    let as_value = Value::Object(
        merged
            .into_iter()
            .map(|(key, state)| (key, state_value(&state)))
            .collect(),
    );
    normalize_comment_pins(&as_value)
}

/// Whether a storage key belongs to the profile.
pub fn is_profile_comment_pin_key(key: &str, profile_id: &str) -> bool {
    key.starts_with(&format!("{profile_id}:video:"))
        || key.starts_with(&format!("{profile_id}:post:"))
}

/// The profile a storage key belongs to. Profile IDs can contain colons, so
/// the longest one that fits owns it.
pub fn comment_pin_key_owner<'a>(key: &str, profile_ids: &[&'a str]) -> Option<&'a str> {
    let mut owner: Option<&str> = None;
    for profile_id in profile_ids {
        if is_profile_comment_pin_key(key, profile_id)
            && owner.is_none_or(|current| profile_id.len() > current.len())
        {
            owner = Some(profile_id);
        }
    }
    owner
}

pub fn comment_pins_by_key(records: &[Value]) -> Vec<(String, CommentPinState)> {
    let mut pins: Vec<(String, CommentPinState)> = Vec::new();
    for record in records {
        let Some(normalized) = normalize_comment_pin_record(record) else {
            continue;
        };
        match pins.iter_mut().find(|(key, _)| *key == normalized.id) {
            Some(entry) => entry.1 = normalized.state,
            None => pins.push((normalized.id, normalized.state)),
        }
    }
    pins
}

/// The saved records that merging `incoming` into them changes, see
/// [`merge_comment_pins`].
pub fn changed_comment_pin_records(saved: &[Value], incoming: &[Value]) -> Vec<CommentPinRecord> {
    let current = comment_pins_by_key(saved);
    let to_value = |pins: &[(String, CommentPinState)]| {
        Value::Object(
            pins.iter()
                .map(|(key, state)| (key.clone(), state_value(state)))
                .collect(),
        )
    };
    let merged =
        merge_comment_pins(&[to_value(&current), to_value(&comment_pins_by_key(incoming))]);
    merged
        .into_iter()
        .filter(|(id, state)| {
            let before = current.iter().find(|(key, _)| key == id);
            json_stringify(&state_value(state))
                != before.map_or_else(
                    || "undefined".to_string(),
                    |(_, state)| json_stringify(&state_value(state)),
                )
        })
        .map(|(id, state)| CommentPinRecord { id, state })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(id: &str, text: &str) -> Value {
        Value::Object(vec![
            ("id".into(), Value::String(id.into())),
            ("author".into(), Value::String("A".into())),
            ("text".into(), Value::String(text.into())),
            ("replies".into(), Value::Array(vec![])),
        ])
    }

    fn pins(ids: &[&str], updated_at: f64) -> Value {
        Value::Object(vec![
            (
                "commentIds".into(),
                Value::Array(ids.iter().map(|id| Value::String(id.to_string())).collect()),
            ),
            ("commentSnapshots".into(), Value::Array(vec![])),
            ("updatedAt".into(), Value::Number(updated_at)),
        ])
    }

    #[test]
    fn next_updated_at_outranks_saved_and_caps() {
        assert_eq!(next_pin_updated_at(100.0, 50.0), 100.0);
        assert_eq!(next_pin_updated_at(10.0, 50.0), 51.0);
        assert_eq!(next_pin_updated_at(1e20, 0.0), MAX_PIN_UPDATED_AT);
    }

    #[test]
    fn reply_marker_encodes_root_id() {
        assert_eq!(
            get_reply_pin_marker_prefix("a/b:c"),
            "opentubex-reply-pin:a%2Fb%3Ac:"
        );
        assert!(has_pinned_comment_reply(
            &["opentubex-reply-pin:root:r1".to_string()],
            "root"
        ));
        assert!(!has_pinned_comment_reply(
            &["opentubex-reply-pin:root2:r1".to_string()],
            "root"
        ));
    }

    #[test]
    fn sanitize_keeps_only_known_typed_fields() {
        let mut fields = match comment("c1", "hi") {
            Value::Object(f) => f,
            _ => unreachable!(),
        };
        fields.push(("likes".into(), Value::Number(3.0)));
        fields.push(("isPinned".into(), Value::Bool(true)));
        fields.push(("author".into(), Value::Number(1.0))); // duplicate: first wins in get
        fields.push(("secret".into(), Value::String("x".into())));
        fields.push(("published".into(), Value::Number(f64::NAN)));
        let snapshot = sanitize_comment_snapshot(&Value::Object(fields)).unwrap();
        assert_eq!(snapshot.get("likes"), Some(&Value::Number(3.0)));
        assert_eq!(snapshot.get("isPinned"), Some(&Value::Bool(true)));
        assert!(snapshot.get("secret").is_none());
        assert!(snapshot.get("published").is_none());
        assert_eq!(snapshot.get("hasReplyToken"), Some(&Value::Bool(false)));
    }

    #[test]
    fn sanitize_rejects_malformed_comments() {
        assert!(sanitize_comment_snapshot(&Value::Null).is_none());
        assert!(sanitize_comment_snapshot(&Value::Array(vec![])).is_none());
        let no_replies = Value::Object(vec![
            ("id".into(), Value::String("c".into())),
            ("author".into(), Value::String("A".into())),
            ("text".into(), Value::String("t".into())),
        ]);
        assert!(sanitize_comment_snapshot(&no_replies).is_none());
        assert!(sanitize_comment_snapshot(&comment("", "t")).is_none());
    }

    #[test]
    fn sanitize_image_attachment_requires_https_or_unavailable_text() {
        let mut fields = match comment("c1", "hi") {
            Value::Object(f) => f,
            _ => unreachable!(),
        };
        let source = |url: &str| {
            Value::Object(vec![
                ("url".into(), Value::String(url.into())),
                ("width".into(), Value::Number(10.0)),
                ("height".into(), Value::Number(-1.0)),
            ])
        };
        fields.push((
            "imageAttachment".into(),
            Value::Object(vec![(
                "image".into(),
                Value::Object(vec![(
                    "sources".into(),
                    Value::Array(vec![source("http://x/y.png"), source("https://x/y.png")]),
                )]),
            )]),
        ));
        let snapshot = sanitize_comment_snapshot(&Value::Object(fields)).unwrap();
        let attachment = snapshot.get("imageAttachment").unwrap();
        let sources = match attachment.get("image").unwrap().get("sources") {
            Some(Value::Array(s)) => s.clone(),
            _ => panic!(),
        };
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].get("width"), Some(&Value::Number(10.0)));
        assert!(sources[0].get("height").is_none());
    }

    #[test]
    fn normalize_state_filters_snapshots_and_bad_times() {
        let state = Value::Object(vec![
            (
                "commentIds".into(),
                Value::Array(vec![Value::String("c1".into()), Value::Number(2.0)]),
            ),
            (
                "commentSnapshots".into(),
                Value::Array(vec![comment("c1", "a"), comment("other", "b")]),
            ),
            ("updatedAt".into(), Value::Number(1.5)),
        ]);
        let normalized = normalize_pin_state(&state);
        assert_eq!(normalized.comment_ids, vec!["c1"]);
        assert_eq!(normalized.comment_snapshots.len(), 1);
        assert_eq!(normalized.updated_at, 0.0);
        assert_eq!(
            normalize_pin_state(&Value::Null),
            CommentPinState::default()
        );
    }

    #[test]
    fn record_without_pins_or_time_is_dropped() {
        let record = |state: Value| {
            let mut fields = match state {
                Value::Object(f) => f,
                _ => vec![],
            };
            fields.push(("_id".into(), Value::String("p:video:v".into())));
            Value::Object(fields)
        };
        assert!(normalize_comment_pin_record(&record(pins(&[], 0.0))).is_none());
        // A removal tombstone keeps its time.
        assert!(normalize_comment_pin_record(&record(pins(&[], 5.0))).is_some());
        assert!(normalize_comment_pin_record(&pins(&["c"], 5.0)).is_none());
    }

    #[test]
    fn merge_prefers_newer_and_combines_ties() {
        let older = Value::Object(vec![("k".into(), pins(&["a"], 1.0))]);
        let newer = Value::Object(vec![("k".into(), pins(&["b"], 2.0))]);
        let merged = merge_comment_pins(&[older.clone(), newer]);
        assert_eq!(merged[0].1.comment_ids, vec!["b"]);

        let tie = Value::Object(vec![("k".into(), pins(&["b", "a"], 1.0))]);
        let merged = merge_comment_pins(&[older, tie]);
        assert_eq!(merged[0].1.comment_ids, vec!["a", "b"]);
        assert_eq!(merged[0].1.updated_at, 1.0);
    }

    #[test]
    fn normalize_pins_sorts_keys_and_drops_empty() {
        let value = Value::Object(vec![
            ("z".into(), pins(&["a"], 1.0)),
            ("a".into(), pins(&[], 0.0)),
            ("m".into(), Value::Null),
        ]);
        let normalized = normalize_comment_pins(&value);
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].0, "z");
        assert!(normalize_comment_pins(&Value::Array(vec![])).is_empty());
    }

    #[test]
    fn key_owner_is_longest_matching_profile() {
        let profiles = ["p", "p:video", "other"];
        assert_eq!(
            comment_pin_key_owner("p:video:video:v1", &profiles),
            Some("p:video")
        );
        assert_eq!(comment_pin_key_owner("p:post:x", &profiles), Some("p"));
        assert_eq!(comment_pin_key_owner("nope:video:x", &profiles), None);
        assert!(is_profile_comment_pin_key("p:post:x", "p"));
        assert!(!is_profile_comment_pin_key("p:videox:x", "p"));
    }

    #[test]
    fn changed_records_reports_only_differences() {
        let saved = vec![Value::Object(vec![
            ("_id".into(), Value::String("k".into())),
            (
                "commentIds".into(),
                Value::Array(vec![Value::String("a".into())]),
            ),
            ("commentSnapshots".into(), Value::Array(vec![])),
            ("updatedAt".into(), Value::Number(1.0)),
        ])];
        assert!(changed_comment_pin_records(&saved, &saved).is_empty());
        let incoming = vec![Value::Object(vec![
            ("_id".into(), Value::String("k".into())),
            ("commentIds".into(), Value::Array(vec![])),
            ("commentSnapshots".into(), Value::Array(vec![])),
            ("updatedAt".into(), Value::Number(2.0)),
        ])];
        let changed = changed_comment_pin_records(&saved, &incoming);
        assert_eq!(changed.len(), 1);
        assert!(changed[0].state.comment_ids.is_empty());
    }
}
