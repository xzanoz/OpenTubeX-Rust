//! Plain view models shared by screens, shaped like the renderer
//! objects the Vue components consume.

use serde_json::Value;

/// One video as list screens show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoItem {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: i64,
    pub view_count: Option<i64>,
    pub published_ms: Option<i64>,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub is_short: bool,
}

impl VideoItem {
    /// Reads the fields list screens use from an API/storage document,
    /// tolerating the string/number mixes the JavaScript produces.
    pub fn from_value(doc: &Value) -> Self {
        let text = |key: &str| {
            doc.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let number = |key: &str| {
            doc.get(key).and_then(|value| {
                value
                    .as_i64()
                    .or_else(|| value.as_f64().map(|n| n as i64))
                    .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
            })
        };
        Self {
            video_id: text("videoId"),
            title: text("title"),
            author: text("author"),
            author_id: text("authorId"),
            length_seconds: number("lengthSeconds").unwrap_or(0),
            view_count: number("viewCount"),
            published_ms: number("published"),
            is_live: doc.get("liveNow").and_then(Value::as_bool).unwrap_or(false),
            is_upcoming: doc
                .get("isUpcoming")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            is_short: doc.get("isShort").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}
