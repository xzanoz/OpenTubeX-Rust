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
        // First present alias wins; numbers/booleans rendered as text
        // and numeric/boolean strings read back, as JS would coerce.
        let text = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| match doc.get(key) {
                    Some(Value::String(value)) if !value.is_empty() => Some(value.clone()),
                    Some(Value::Number(value)) => Some(value.to_string()),
                    _ => None,
                })
                .unwrap_or_default()
        };
        let number = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                doc.get(key).and_then(|value| match value {
                    Value::Number(_) => value
                        .as_i64()
                        .or_else(|| value.as_f64().filter(|n| n.is_finite()).map(|n| n as i64)),
                    Value::String(raw) => {
                        let cleaned: String = raw
                            .trim()
                            .chars()
                            .filter(|c| !matches!(c, ',' | '_' | ' '))
                            .collect();
                        cleaned.parse::<i64>().ok().or_else(|| {
                            cleaned
                                .parse::<f64>()
                                .ok()
                                .filter(|n| n.is_finite())
                                .map(|n| n as i64)
                        })
                    }
                    _ => None,
                })
            })
        };
        let flag = |keys: &[&str]| {
            keys.iter().any(|key| match doc.get(key) {
                Some(Value::Bool(value)) => *value,
                Some(Value::String(value)) => value.eq_ignore_ascii_case("true"),
                Some(Value::Number(value)) => value.as_i64() == Some(1),
                _ => false,
            })
        };
        Self {
            video_id: text(&["videoId", "id"]),
            title: text(&["title"]),
            author: text(&["author", "authorName", "channelName"]),
            author_id: text(&["authorId", "channelId"]),
            length_seconds: number(&["lengthSeconds", "duration"]).unwrap_or(0).max(0),
            view_count: number(&["viewCount", "views"]).filter(|n| *n >= 0),
            published_ms: number(&["published", "publishedMs"]).filter(|n| *n > 0),
            is_live: flag(&["liveNow", "isLive"]),
            is_upcoming: flag(&["isUpcoming", "premiere"]),
            is_short: flag(&["isShort"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tolerates_js_type_mixes_and_aliases() {
        let item = VideoItem::from_value(&json!({
            "id": "v1", "title": 42, "channelName": "Chan", "channelId": "UC1",
            "lengthSeconds": "600.0", "viewCount": "1,234", "published": "1700000000000",
            "liveNow": "true", "isUpcoming": 1, "isShort": false
        }));
        assert_eq!(item.video_id, "v1");
        assert_eq!(item.title, "42");
        assert_eq!(item.author, "Chan");
        assert_eq!(item.author_id, "UC1");
        assert_eq!(item.length_seconds, 600);
        assert_eq!(item.view_count, Some(1234));
        assert_eq!(item.published_ms, Some(1_700_000_000_000));
        assert!(item.is_live && item.is_upcoming && !item.is_short);
    }

    #[test]
    fn nonsense_values_become_absent_not_negative() {
        let item = VideoItem::from_value(&json!({
            "videoId": "v2", "lengthSeconds": -5, "viewCount": -1,
            "published": 0, "liveNow": "yes"
        }));
        assert_eq!(item.length_seconds, 0);
        assert_eq!(item.view_count, None);
        assert_eq!(item.published_ms, None);
        assert!(!item.is_live);
        assert_eq!(VideoItem::from_value(&Value::Null), VideoItem::default());
    }
}
