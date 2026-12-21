//! Port of `src/renderer/helpers/channelThumbnailStorage.js`.
//!
//! `localStorage` is the caller's map. Cache values are thumbnail URLs, so
//! entries whose value is not a string are dropped where the original kept
//! them as parsed JSON.

use std::collections::{BTreeMap, HashMap};

const CHANNEL_THUMBNAIL_CACHE_KEY: &str = "channelThumbnailCache";
const VIDEO_AVATAR_CACHE_KEY: &str = "videoAvatarCache";

pub type ThumbnailCache = BTreeMap<String, String>;

fn load_legacy_thumbnail_cache(storage: &HashMap<String, String>, key: &str) -> ThumbnailCache {
    storage
        .get(key)
        .and_then(|value| parse_string_object(value))
        .unwrap_or_default()
}

pub fn load_legacy_channel_thumbnail_cache(storage: &HashMap<String, String>) -> ThumbnailCache {
    load_legacy_thumbnail_cache(storage, CHANNEL_THUMBNAIL_CACHE_KEY)
}

pub fn load_legacy_video_avatar_cache(storage: &HashMap<String, String>) -> ThumbnailCache {
    load_legacy_thumbnail_cache(storage, VIDEO_AVATAR_CACHE_KEY)
}

/// `route_path` is the tab route's `path`, when it has one.
pub fn remove_legacy_tab_avatar(storage: &mut HashMap<String, String>, route_path: Option<&str>) {
    let path = route_path.unwrap_or("");
    if let Some(channel_id) = path
        .strip_prefix("/channel/")
        .and_then(|rest| rest.split('/').next())
        .filter(|id| !id.is_empty())
    {
        remove_legacy_thumbnail(storage, CHANNEL_THUMBNAIL_CACHE_KEY, channel_id);
    }
    if let Some(video_id) = path
        .strip_prefix("/watch/")
        .and_then(|rest| rest.split('/').next())
        .filter(|id| !id.is_empty())
    {
        remove_legacy_thumbnail(storage, VIDEO_AVATAR_CACHE_KEY, video_id);
    }
}

fn remove_legacy_thumbnail(storage: &mut HashMap<String, String>, key: &str, id: &str) {
    // Migration is best-effort; a later page load can populate the file cache.
    let mut cache = load_legacy_thumbnail_cache(storage, key);
    if cache.remove(id).is_none() {
        return;
    }
    if cache.is_empty() {
        storage.remove(key);
    } else {
        storage.insert(key.to_string(), serialize_string_object(&cache));
    }
}

/// A JSON object with string values; `None` for malformed JSON and for
/// values that are not objects (the original returns `{}` for both, and
/// also for arrays, which hold no thumbnail URLs).
fn parse_string_object(value: &str) -> Option<ThumbnailCache> {
    let mut rest = value.trim().strip_prefix('{')?.trim_start();
    let mut cache = ThumbnailCache::new();
    if let Some(after) = rest.strip_prefix('}') {
        return after.trim().is_empty().then_some(cache);
    }
    loop {
        let (key, after) = json_string(rest)?;
        let after = after.trim_start().strip_prefix(':')?.trim_start();
        // Non-string values are skipped, not fatal.
        let after = match json_string(after) {
            Some((entry, after)) => {
                cache.insert(key, entry);
                after
            }
            None => skip_json_value(after)?,
        };
        rest = after.trim_start();
        if let Some(after) = rest.strip_prefix('}') {
            return after.trim().is_empty().then_some(cache);
        }
        rest = rest.strip_prefix(',')?.trim_start();
    }
}

fn skip_json_value(value: &str) -> Option<&str> {
    let end = value.find([',', '}'])?;
    let literal = value[..end].trim();
    (literal == "true" || literal == "false" || literal == "null" || literal.parse::<f64>().is_ok())
        .then_some(&value[end..])
}

fn serialize_string_object(cache: &ThumbnailCache) -> String {
    let entries: Vec<String> = cache
        .iter()
        .map(|(key, value)| format!("{}:{}", json_escape(key), json_escape(value)))
        .collect();
    format!("{{{}}}", entries.join(","))
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for char in value.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            char if (char as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", char as u32)),
            char => out.push(char),
        }
    }
    out.push('"');
    out
}

fn json_string(value: &str) -> Option<(String, &str)> {
    let mut chars = value.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((index, char)) = chars.next() {
        match char {
            '"' => return Some((out, &value[index + 2..])),
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            char if (char as u32) < 0x20 => return None,
            char => out.push(char),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity with tests/unit/channel-thumbnail-storage.test.mjs.
    #[test]
    fn loads_valid_legacy_avatar_caches_and_ignores_malformed_data() {
        let storage = HashMap::from([
            (
                "channelThumbnailCache".to_string(),
                r#"{"UC123":"https://example.com/channel.jpg"}"#.to_string(),
            ),
            ("videoAvatarCache".to_string(), "{broken".to_string()),
        ]);
        assert_eq!(
            load_legacy_channel_thumbnail_cache(&storage),
            ThumbnailCache::from([(
                "UC123".to_string(),
                "https://example.com/channel.jpg".to_string()
            )])
        );
        assert_eq!(
            load_legacy_video_avatar_cache(&storage),
            ThumbnailCache::new()
        );
    }

    #[test]
    fn removing_a_tab_avatar_drops_the_key_when_the_cache_empties() {
        let mut storage = HashMap::from([
            (
                "channelThumbnailCache".to_string(),
                r#"{"UC123":"a.jpg","UC456":"b.jpg"}"#.to_string(),
            ),
            (
                "videoAvatarCache".to_string(),
                r#"{"video1":"a.jpg"}"#.to_string(),
            ),
        ]);
        remove_legacy_tab_avatar(&mut storage, Some("/channel/UC123/videos"));
        assert_eq!(
            load_legacy_channel_thumbnail_cache(&storage),
            ThumbnailCache::from([("UC456".to_string(), "b.jpg".to_string())])
        );
        remove_legacy_tab_avatar(&mut storage, Some("/watch/video1"));
        assert!(!storage.contains_key("videoAvatarCache"));
        remove_legacy_tab_avatar(&mut storage, None);
    }
}
