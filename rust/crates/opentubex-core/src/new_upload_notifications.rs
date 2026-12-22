//! Port of `src/newUploadNotifications.js`, with the pieces it imports
//! inlined: `normalizeSubscriptionChannelSettings` (feed types only)
//! from `src/renderer/helpers/subscription-channels.js` and
//! `isWithinDailyWindow`/`minuteOfDay` from
//! `src/renderer/helpers/digitalWellbeing.js`.
//! The unit tests below mirror the pure cases of
//! `tests/unit/upload-notifications.test.mjs`; the desktop notifier
//! cases in that file drive `src/main/uploadNotifications.js` and are
//! not covered here.
//!
//! Caller boundary: persistence, timers, the clock, and showing the
//! notifications stay with the caller, which passes `now` and the local
//! minute of day in. Loosely typed feed data is the small [`JsValue`]
//! below; a lone-surrogate HTML entity, which JavaScript keeps as an
//! unpaired surrogate, becomes U+FFFD here.

/// The feed types subscription refreshes fetch, in canonical order.
pub const SUBSCRIPTION_FEED_TYPES: [&str; 4] = ["videos", "shorts", "live", "posts"];

const KNOWN_ID_LIMIT: usize = 200;
const NOTIFIED_ID_LIMIT: usize = 1000;
// Feeds can surface older entries, for example when a video becomes public.
const MAXIMUM_AGE_MS: f64 = 7.0 * 86_400_000.0;

/// A loosely typed JavaScript value from a feed entry or a subscription.
#[derive(Clone, Debug, PartialEq)]
pub enum JsValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

impl JsValue {
    fn as_str(&self) -> Option<&str> {
        match self {
            JsValue::String(text) => Some(text),
            _ => None,
        }
    }

    /// JavaScript's `Number(value) || 0`.
    fn as_number_or_zero(&self) -> f64 {
        let number = match self {
            JsValue::Null => 0.0,
            JsValue::Bool(true) => 1.0,
            JsValue::Bool(false) => 0.0,
            JsValue::Number(number) => *number,
            JsValue::String(text) => text.trim().parse::<f64>().unwrap_or(f64::NAN),
        };
        if number == 0.0 || number.is_nan() {
            0.0
        } else {
            number
        }
    }
}

/// One subscription as the configuration reads it. `None` feed types
/// stand for a stored value that is not an array.
#[derive(Clone, Debug, PartialEq)]
pub struct SubscriptionChannel {
    pub id: Option<JsValue>,
    pub name: Option<JsValue>,
    pub feed_types: Option<Vec<String>>,
    pub notification_feed_types: Option<Vec<String>>,
    pub show_members_only: bool,
}

/// Quiet hours as minutes since midnight during which notifications are
/// silent; a bound is `None` when it did not parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietHours {
    pub start: Option<i64>,
    pub end: Option<i64>,
}

/// The input of [`create_upload_notification_configuration`]: `titles`
/// holds the notification title for each feed type, with a `{channel}`
/// placeholder, and types without one use the channel name;
/// `thumbnail_url` has an `{id}` placeholder for the video ID.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigurationInput {
    pub enabled: bool,
    pub mode: String,
    pub thumbnail_url: Option<String>,
    pub subscriptions: Vec<SubscriptionChannel>,
    pub hidden_feed_types: Vec<String>,
    pub show_members_only: bool,
    pub titles: Vec<(String, String)>,
    pub quiet_hours: Option<QuietHours>,
    pub original_titles: bool,
}

impl Default for ConfigurationInput {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "both".to_string(),
            thumbnail_url: None,
            subscriptions: Vec::new(),
            hidden_feed_types: Vec::new(),
            show_members_only: false,
            titles: Vec::new(),
            quiet_hours: None,
            original_titles: false,
        }
    }
}

/// One configured channel: only channels with notifications turned on
/// are included, limited to the feed types that subscription refreshes
/// fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelConfiguration {
    pub name: String,
    pub feed_types: Vec<String>,
    pub members_only: bool,
}

/// The upload notification configuration. When disabled, only
/// `enabled: false` is set, as in the original.
#[derive(Clone, Debug, PartialEq)]
pub struct UploadNotificationConfiguration {
    pub enabled: bool,
    pub mode: Option<String>,
    pub titles: Vec<(String, String)>,
    /// Channel id to configuration, in first-seen order; a repeated id
    /// keeps its position and takes the later value, as
    /// `Object.fromEntries` leaves it.
    pub channels: Vec<(String, ChannelConfiguration)>,
    pub thumbnail_url: Option<String>,
    pub quiet_hours: Option<QuietHours>,
    pub original_titles: bool,
}

impl UploadNotificationConfiguration {
    fn channel(&self, id: &str) -> Option<&ChannelConfiguration> {
        self.channels
            .iter()
            .find(|(channel_id, _)| channel_id == id)
            .map(|(_, channel)| channel)
    }
}

fn normalize_feed_types(stored: &Option<Vec<String>>, default_all: bool) -> Vec<String> {
    match stored {
        Some(types) => SUBSCRIPTION_FEED_TYPES
            .iter()
            .filter(|feed_type| types.iter().any(|stored| stored == *feed_type))
            .map(|feed_type| feed_type.to_string())
            .collect(),
        None if default_all => SUBSCRIPTION_FEED_TYPES
            .iter()
            .map(|feed_type| feed_type.to_string())
            .collect(),
        // Like a bell, notifications stay off until enabled for the channel.
        None => Vec::new(),
    }
}

/// Builds the configuration the notifiers consume. Android keeps a
/// history and defers to the visible app with both and in-app only, and
/// shows no system notifications with in-app only.
pub fn create_upload_notification_configuration(
    input: &ConfigurationInput,
) -> UploadNotificationConfiguration {
    let mut channels: Vec<(String, ChannelConfiguration)> = Vec::new();
    if input.enabled {
        for channel in &input.subscriptions {
            let Some(id) = channel.id.as_ref().and_then(JsValue::as_str) else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            let fetched = normalize_feed_types(&channel.feed_types, true);
            let feed_types: Vec<String> =
                normalize_feed_types(&channel.notification_feed_types, false)
                    .into_iter()
                    .filter(|feed_type| {
                        fetched.contains(feed_type) && !input.hidden_feed_types.contains(feed_type)
                    })
                    .collect();
            if feed_types.is_empty() {
                continue;
            }
            let configured = ChannelConfiguration {
                name: match &channel.name {
                    Some(JsValue::Null) | None => String::new(),
                    Some(JsValue::String(name)) => name.clone(),
                    // A non-string name is kept by the original as-is;
                    // here it takes its JavaScript string form.
                    Some(JsValue::Bool(value)) => value.to_string(),
                    Some(JsValue::Number(value)) => format!("{value}"),
                },
                feed_types,
                members_only: input.show_members_only && channel.show_members_only,
            };
            match channels.iter_mut().find(|(channel_id, _)| channel_id == id) {
                Some((_, existing)) => *existing = configured,
                None => channels.push((id.to_string(), configured)),
            }
        }
    }
    if channels.is_empty() {
        return UploadNotificationConfiguration {
            enabled: false,
            mode: None,
            titles: Vec::new(),
            channels,
            thumbnail_url: None,
            quiet_hours: None,
            original_titles: false,
        };
    }
    UploadNotificationConfiguration {
        enabled: true,
        mode: Some(input.mode.clone()),
        titles: input.titles.clone(),
        channels,
        thumbnail_url: input.thumbnail_url.clone().filter(|url| !url.is_empty()),
        quiet_hours: input.quiet_hours,
        original_titles: input.original_titles,
    }
}

/// Whether notifications should be silent at `minute_of_day` (the
/// caller's local hours * 60 + minutes). Mirrored by
/// UploadNotifications.java.
pub fn is_within_quiet_hours(quiet_hours: Option<QuietHours>, minute_of_day: i64) -> bool {
    let Some(quiet_hours) = quiet_hours else {
        return false;
    };
    let (Some(start), Some(end)) = (quiet_hours.start, quiet_hours.end) else {
        return false;
    };
    if start == end {
        return false;
    }
    if start < end {
        minute_of_day >= start && minute_of_day < end
    } else {
        minute_of_day >= start || minute_of_day < end
    }
}

/// One raw feed entry; `None` is a missing/`undefined` field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawUploadEntry {
    pub video_id: Option<JsValue>,
    pub post_id: Option<JsValue>,
    pub title: Option<JsValue>,
    pub post_text: Option<JsValue>,
    pub published: Option<JsValue>,
    pub published_time: Option<JsValue>,
    pub live_now: Option<JsValue>,
    pub is_upcoming: Option<JsValue>,
    pub is_members_only: Option<JsValue>,
}

/// A feed entry reduced to the fields notifications need.
#[derive(Clone, Debug, PartialEq)]
pub struct UploadEntry {
    pub id: String,
    pub title: String,
    pub published: f64,
    pub live: bool,
    pub upcoming: bool,
    pub members_only: bool,
}

/// Reduces parsed feed entries to the fields notifications need, newest
/// first. A non-array response arrives as `None` and yields no entries.
pub fn normalize_upload_entries(entries: Option<&[RawUploadEntry]>) -> Vec<UploadEntry> {
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            // `entry?.videoId ?? entry?.postId`: only null/undefined fall through.
            let id = match (&entry.video_id, &entry.post_id) {
                (Some(JsValue::Null) | None, post_id) => post_id.as_ref(),
                (video_id, _) => video_id.as_ref(),
            }?;
            let id = id.as_str()?;
            if id.is_empty() {
                return None;
            }
            let title = match entry.title.as_ref().and_then(JsValue::as_str) {
                Some(title) => title.to_string(),
                None => match entry.post_text.as_ref().and_then(JsValue::as_str) {
                    Some(post_text) => html_to_text(post_text),
                    None => String::new(),
                },
            };
            let published = match (&entry.published, &entry.published_time) {
                (Some(JsValue::Null) | None, published_time) => published_time.as_ref(),
                (published, _) => published.as_ref(),
            };
            Some(UploadEntry {
                id: id.to_string(),
                title,
                published: published.map_or(0.0, JsValue::as_number_or_zero),
                live: entry.live_now == Some(JsValue::Bool(true)),
                upcoming: entry.is_upcoming == Some(JsValue::Bool(true)),
                members_only: entry.is_members_only == Some(JsValue::Bool(true)),
            })
        })
        .collect()
}

fn html_to_text(html: &str) -> String {
    // `<br\s*/?>` case-insensitively becomes a newline first.
    let mut breaks = String::new();
    let chars: Vec<char> = html.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '<'
            && index + 2 < chars.len()
            && chars[index + 1].eq_ignore_ascii_case(&'b')
            && chars[index + 2].eq_ignore_ascii_case(&'r')
        {
            let mut end = index + 3;
            while end < chars.len() && chars[end].is_whitespace() {
                end += 1;
            }
            if end < chars.len() && chars[end] == '/' {
                end += 1;
            }
            if end < chars.len() && chars[end] == '>' {
                breaks.push('\n');
                index = end + 1;
                continue;
            }
        }
        breaks.push(chars[index]);
        index += 1;
    }
    // Scan instead of matching /<[^>]*>/, which retries every unclosed
    // '<' to the end. One pass removes each '<' through the next '>';
    // any '<' left has no '>' after it.
    let mut text = String::new();
    let mut rest = breaks.as_str();
    loop {
        let Some(open) = rest.find('<') else {
            text.push_str(rest);
            break;
        };
        let Some(close) = rest[open..].find('>') else {
            text.push_str(rest);
            break;
        };
        text.push_str(&rest[..open]);
        rest = &rest[open + close + 1..];
    }
    decode_entities(&text)
}

fn decode_entities(text: &str) -> String {
    let mut decoded = String::new();
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        decoded.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            decoded.push_str(&rest[amp..]);
            return decoded;
        };
        let body = &after[..semi];
        let replacement = entity_replacement(body);
        match replacement {
            Some(replacement) => decoded.push_str(&replacement),
            // Not an entity the original matches: it stays literal, and
            // scanning resumes right after the '&'.
            None => {
                decoded.push('&');
                rest = after;
                continue;
            }
        }
        rest = &after[semi + 1..];
    }
    decoded.push_str(rest);
    decoded
}

/// `&(?:#(\d+)|#x([\da-f]+)|(amp|lt|gt|quot|apos|nbsp));` case-insensitively.
fn entity_replacement(body: &str) -> Option<String> {
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let code_point = u32::from_str_radix(hex, 16).unwrap_or(u32::MAX);
        return Some(code_point_text(code_point, body));
    }
    if let Some(decimal) = body.strip_prefix('#') {
        if decimal.is_empty() || !decimal.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let code_point = decimal.parse::<u32>().unwrap_or(u32::MAX);
        return Some(code_point_text(code_point, body));
    }
    let named = match body.to_ascii_lowercase().as_str() {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{00A0}",
        _ => return None,
    };
    Some(named.to_string())
}

fn code_point_text(code_point: u32, body: &str) -> String {
    if code_point > 0x10_FFFF {
        // The original leaves the whole match in place.
        format!("&{body};")
    } else {
        char::from_u32(code_point).unwrap_or('\u{FFFD}').to_string()
    }
}

/// The notification state: known entry ids per `channel:feedType`,
/// already-notified ids, and withheld members-only ids per channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UploadNotificationState {
    pub known: Vec<(String, Vec<String>)>,
    pub notified: Vec<String>,
    pub withheld: Vec<(String, Vec<String>)>,
}

pub fn create_upload_notification_state() -> UploadNotificationState {
    UploadNotificationState::default()
}

fn get_mut<'a>(map: &'a mut [(String, Vec<String>)], key: &str) -> Option<&'a mut Vec<String>> {
    map.iter_mut()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value)
}

fn set(map: &mut Vec<(String, Vec<String>)>, key: &str, value: Vec<String>) {
    match get_mut(map, key) {
        Some(existing) => *existing = value,
        None => map.push((key.to_string(), value)),
    }
}

/// Drops the baselines of feeds whose notifications are off, so turning
/// them on again does not report what was uploaded in the meantime.
/// Returns whether any baseline was dropped.
pub fn forget_unconfigured_feeds(
    state: &mut UploadNotificationState,
    configuration: &UploadNotificationConfiguration,
) -> bool {
    let mut changed = false;
    state.known.retain(|(key, _)| {
        // `key.lastIndexOf(':')` and the slices around it, including the
        // no-colon case where the separator is -1.
        let chars: Vec<char> = key.chars().collect();
        let separator = key.rfind(':').map(|at| key[..at].chars().count());
        let (channel_id, feed_type) = match separator {
            Some(at) => (
                chars[..at].iter().collect::<String>(),
                chars[at + 1..].iter().collect::<String>(),
            ),
            None => (
                chars[..chars.len().saturating_sub(1)]
                    .iter()
                    .collect::<String>(),
                key.to_string(),
            ),
        };
        let keep = configuration
            .channel(&channel_id)
            .is_some_and(|channel| channel.feed_types.contains(&feed_type));
        if !keep {
            changed = true;
        }
        keep
    });
    state.withheld.retain(|(channel_id, _)| {
        let keep = configuration
            .channel(channel_id)
            .is_some_and(|channel| !channel.feed_types.is_empty());
        if !keep {
            changed = true;
        }
        keep
    });
    changed
}

/// Records a channel feed and returns its entries that appeared since
/// the last observation. The first observation of a feed only
/// establishes a baseline, and a response without overlap is treated as
/// a replaced list, not as uploads. Upcoming entries are skipped until
/// they go live or are published.
pub fn take_new_uploads(
    state: &mut UploadNotificationState,
    channel_id: &str,
    feed_type: &str,
    entries: &[UploadEntry],
    now: f64,
) -> Vec<UploadEntry> {
    let key = format!("{channel_id}:{feed_type}");
    let available: Vec<&UploadEntry> = entries.iter().filter(|entry| !entry.upcoming).collect();
    let known = state
        .known
        .iter()
        .find(|(existing, _)| existing == &key)
        .map(|(_, ids)| ids.clone());
    // Shorts and streams can move between feeds, so IDs another feed of
    // the channel already recorded are not new, even when this feed's
    // baseline is younger.
    let channel_prefix = format!("{channel_id}:");
    let mut known_elsewhere: Vec<String> = Vec::new();
    for (other_key, ids) in &state.known {
        if other_key == &key || !other_key.starts_with(&channel_prefix) {
            continue;
        }
        known_elsewhere.extend(ids.iter().cloned());
    }
    let mut next_known: Vec<String> = Vec::new();
    for id in available
        .iter()
        .map(|entry| entry.id.as_str())
        .chain(known.iter().flatten().map(String::as_str))
    {
        if !next_known.iter().any(|existing| existing == id) {
            next_known.push(id.to_string());
        }
    }
    next_known.truncate(KNOWN_ID_LIMIT);
    set(&mut state.known, &key, next_known);
    let Some(known) = known else {
        return Vec::new();
    };

    let first_known_index = if known.is_empty() {
        available.len()
    } else {
        match available.iter().position(|entry| known.contains(&entry.id)) {
            Some(index) => index,
            None => return Vec::new(),
        }
    };

    // Shorts and streams can also appear in another feed of the same channel.
    let uploads: Vec<UploadEntry> = available[..first_known_index]
        .iter()
        .filter(|entry| {
            !state.notified.contains(&entry.id)
                && !known_elsewhere.contains(&entry.id)
                && (entry.live || entry.published == 0.0 || now - entry.published <= MAXIMUM_AGE_MS)
        })
        .map(|entry| (*entry).clone())
        .collect();
    let mut notified: Vec<String> = uploads.iter().map(|entry| entry.id.clone()).collect();
    notified.extend(state.notified.iter().cloned());
    notified.truncate(NOTIFIED_ID_LIMIT);
    state.notified = notified;
    uploads
}

/// Like [`take_new_uploads`], but withholds members-only uploads unless
/// they are shown. The baseline still records them, so turning
/// members-only content on does not report old ones. A withheld upload
/// notifies once it is no longer members-only, as members-first videos
/// do when they become public. Withheld IDs are kept per channel
/// because shorts and streams can move between a channel's feeds.
pub fn take_visible_uploads(
    state: &mut UploadNotificationState,
    channel_id: &str,
    feed_type: &str,
    entries: &[UploadEntry],
    show_members_only: bool,
    now: f64,
) -> Vec<UploadEntry> {
    // Once members-only content is shown, withheld uploads are already accessible.
    let withheld: Vec<String> = if show_members_only {
        Vec::new()
    } else {
        state
            .withheld
            .iter()
            .find(|(existing, _)| existing == channel_id)
            .map(|(_, ids)| ids.clone())
            .unwrap_or_default()
    };
    let released: Vec<UploadEntry> = entries
        .iter()
        .filter(|entry| !entry.members_only && !entry.upcoming && withheld.contains(&entry.id))
        .cloned()
        .collect();
    let uploads = take_new_uploads(state, channel_id, feed_type, entries, now);
    let visible: Vec<bool> = uploads
        .iter()
        .map(|entry| show_members_only || !entry.members_only)
        .collect();
    let released_ids: Vec<String> = released.iter().map(|entry| entry.id.clone()).collect();
    let mut next_withheld: Vec<String> = uploads
        .iter()
        .zip(&visible)
        .filter(|(_, is_visible)| !**is_visible)
        .map(|(entry, _)| entry.id.clone())
        .collect();
    next_withheld.extend(
        withheld
            .iter()
            .filter(|id| !released_ids.contains(id))
            .cloned(),
    );
    next_withheld.truncate(KNOWN_ID_LIMIT);
    if next_withheld.is_empty() {
        state
            .withheld
            .retain(|(existing, _)| existing != channel_id);
    } else {
        set(&mut state.withheld, channel_id, next_withheld);
    }
    let mut result = released;
    result.extend(
        uploads
            .into_iter()
            .zip(&visible)
            .filter(|(entry, is_visible)| **is_visible && !released_ids.contains(&entry.id))
            .map(|(entry, _)| entry),
    );
    result
}

fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::new();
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
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The thumbnail of an uploaded video, if the configuration has one.
/// Posts have none.
pub fn get_upload_thumbnail_url(
    configuration: Option<&UploadNotificationConfiguration>,
    feed_type: &str,
    id: &str,
) -> Option<String> {
    let thumbnail_url = configuration?.thumbnail_url.as_ref()?;
    if feed_type == "posts" {
        return None;
    }
    // `replace('{id}', ...)` replaces the first occurrence only.
    Some(thumbnail_url.replacen("{id}", &encode_uri_component(id), 1))
}

pub fn get_upload_url(feed_type: &str, id: &str) -> String {
    match feed_type {
        "posts" => format!("https://www.youtube.com/post/{}", encode_uri_component(id)),
        "shorts" => format!(
            "https://www.youtube.com/shorts/{}",
            encode_uri_component(id)
        ),
        _ => format!(
            "https://www.youtube.com/watch?v={}",
            encode_uri_component(id)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `Date.UTC(2026, 9, 19)` and one hour, as in the JavaScript test.
    const NOW: f64 = 1_792_368_000_000.0;
    const HOUR: f64 = 3_600_000.0;

    fn entry(id: &str, published: f64) -> UploadEntry {
        UploadEntry {
            id: id.to_string(),
            title: format!("Title {id}"),
            published,
            live: false,
            upcoming: false,
            members_only: false,
        }
    }

    fn ids(uploads: &[UploadEntry]) -> Vec<&str> {
        uploads.iter().map(|upload| upload.id.as_str()).collect()
    }

    #[test]
    fn the_first_observation_of_a_feed_only_records_a_baseline() {
        let mut state = create_upload_notification_state();
        let uploads = take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[entry("b", NOW - HOUR), entry("a", NOW - HOUR)],
            NOW,
        );
        assert!(uploads.is_empty());
        assert_eq!(
            state.known,
            [("UC1:videos".to_string(), vec!["b".into(), "a".into()])]
        );
    }

    #[test]
    fn entries_ahead_of_the_newest_known_entry_are_new_uploads_once() {
        let mut state = create_upload_notification_state();
        take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[entry("b", NOW - HOUR), entry("a", NOW - HOUR)],
            NOW,
        );
        let uploads = take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[
                entry("d", NOW - HOUR),
                entry("c", NOW - HOUR),
                entry("b", NOW - HOUR),
                entry("a", NOW - HOUR),
            ],
            NOW,
        );
        assert_eq!(ids(&uploads), ["d", "c"]);
        assert!(take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[
                entry("d", NOW - HOUR),
                entry("c", NOW - HOUR),
                entry("b", NOW - HOUR)
            ],
            NOW,
        )
        .is_empty());
    }

    #[test]
    fn responses_without_overlap_old_entries_and_upcoming_entries_do_not_notify() {
        let mut state = create_upload_notification_state();
        take_new_uploads(&mut state, "UC1", "live", &[entry("a", NOW - HOUR)], NOW);
        assert!(take_new_uploads(
            &mut state,
            "UC1",
            "live",
            &[entry("x", NOW - HOUR), entry("y", NOW - HOUR)],
            NOW,
        )
        .is_empty());
        assert!(take_new_uploads(
            &mut state,
            "UC1",
            "live",
            &[
                entry("old", NOW - 8.0 * 24.0 * HOUR),
                entry("a", NOW - HOUR)
            ],
            NOW,
        )
        .is_empty());
        let mut scheduled = entry("stream", NOW + HOUR);
        scheduled.upcoming = true;
        assert!(take_new_uploads(
            &mut state,
            "UC1",
            "live",
            &[scheduled, entry("a", NOW - HOUR)],
            NOW,
        )
        .is_empty());
        let mut live = entry("stream", NOW + HOUR);
        live.live = true;
        assert_eq!(
            ids(&take_new_uploads(
                &mut state,
                "UC1",
                "live",
                &[live, entry("a", NOW - HOUR)],
                NOW,
            )),
            ["stream"]
        );
    }

    #[test]
    fn a_feed_that_was_empty_notifies_its_first_entries_and_other_feeds_do_not_repeat_them() {
        let mut state = create_upload_notification_state();
        take_new_uploads(&mut state, "UC1", "shorts", &[], NOW);
        take_new_uploads(&mut state, "UC1", "videos", &[entry("a", NOW - HOUR)], NOW);
        assert_eq!(
            ids(&take_new_uploads(
                &mut state,
                "UC1",
                "shorts",
                &[entry("s", 0.0)],
                NOW
            )),
            ["s"]
        );
        assert!(take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[entry("s", 0.0), entry("a", NOW - HOUR)],
            NOW,
        )
        .is_empty());
    }

    #[test]
    fn feed_entries_are_normalized_for_videos_and_posts() {
        let normalized = normalize_upload_entries(Some(&[
            RawUploadEntry {
                video_id: Some(JsValue::String("v".into())),
                title: Some(JsValue::String("Video".into())),
                published: Some(JsValue::Number(5.0)),
                live_now: Some(JsValue::Bool(true)),
                is_members_only: Some(JsValue::Bool(true)),
                ..Default::default()
            },
            RawUploadEntry {
                post_id: Some(JsValue::String("p".into())),
                post_text: Some(JsValue::String(
                    "Hello <a href=\"x\">world</a> &amp; more".into(),
                )),
                published_time: Some(JsValue::Number(6.0)),
                ..Default::default()
            },
            RawUploadEntry {
                title: Some(JsValue::String("missing id".into())),
                ..Default::default()
            },
        ]));
        assert_eq!(
            normalized,
            [
                UploadEntry {
                    id: "v".into(),
                    title: "Video".into(),
                    published: 5.0,
                    live: true,
                    upcoming: false,
                    members_only: true,
                },
                UploadEntry {
                    id: "p".into(),
                    title: "Hello world & more".into(),
                    published: 6.0,
                    live: false,
                    upcoming: false,
                    members_only: false,
                },
            ]
        );
        assert_eq!(
            get_upload_url("posts", "p1"),
            "https://www.youtube.com/post/p1"
        );
        assert_eq!(
            get_upload_url("shorts", "s1"),
            "https://www.youtube.com/shorts/s1"
        );
        assert_eq!(
            get_upload_url("live", "v1"),
            "https://www.youtube.com/watch?v=v1"
        );
        assert!(normalize_upload_entries(None).is_empty());
    }

    #[test]
    fn only_channels_with_notifications_turned_on_are_configured() {
        let channel = |id: &str,
                       name: &str,
                       notification_feed_types: Option<Vec<String>>,
                       show_members_only: bool| {
            SubscriptionChannel {
                id: Some(JsValue::String(id.into())),
                name: Some(JsValue::String(name.into())),
                feed_types: None,
                notification_feed_types,
                show_members_only,
            }
        };
        let input = ConfigurationInput {
            enabled: true,
            subscriptions: vec![
                channel("UC1", "One", None, false),
                channel(
                    "UC2",
                    "Two",
                    Some(vec!["posts".into(), "invalid".into(), "videos".into()]),
                    true,
                ),
                channel("UC3", "Three", Some(Vec::new()), false),
            ],
            show_members_only: true,
            ..Default::default()
        };
        let configuration = create_upload_notification_configuration(&input);
        assert_eq!(
            configuration.channels,
            [(
                "UC2".to_string(),
                ChannelConfiguration {
                    name: "Two".into(),
                    feed_types: vec!["videos".into(), "posts".into()],
                    members_only: true,
                },
            )]
        );
        let disabled = create_upload_notification_configuration(&ConfigurationInput {
            enabled: false,
            ..input.clone()
        });
        assert!(!disabled.enabled);
        assert!(disabled.channels.is_empty());
        let unconfigured = create_upload_notification_configuration(&ConfigurationInput {
            subscriptions: vec![channel("UC1", "", None, false)],
            ..input
        });
        assert!(!unconfigured.enabled);
    }

    #[test]
    fn withheld_members_first_uploads_notify_once_they_become_public() {
        let mut state = create_upload_notification_state();
        take_visible_uploads(&mut state, "UC1", "videos", &[entry("a", NOW)], false, NOW);
        let mut members = entry("m", NOW);
        members.members_only = true;
        assert!(take_visible_uploads(
            &mut state,
            "UC1",
            "videos",
            &[members, entry("a", NOW)],
            false,
            NOW,
        )
        .is_empty());
        assert_eq!(
            ids(&take_visible_uploads(
                &mut state,
                "UC1",
                "videos",
                &[entry("m", NOW), entry("a", NOW)],
                false,
                NOW + 8.0 * 24.0 * HOUR,
            )),
            ["m"]
        );
        assert!(take_visible_uploads(
            &mut state,
            "UC1",
            "videos",
            &[entry("m", NOW), entry("a", NOW)],
            false,
            NOW,
        )
        .is_empty());
    }

    #[test]
    fn entries_another_feed_of_the_channel_already_recorded_are_not_new() {
        let mut state = create_upload_notification_state();
        take_new_uploads(
            &mut state,
            "UC1",
            "videos",
            &[entry("s", NOW), entry("a", NOW)],
            NOW,
        );
        take_new_uploads(&mut state, "UC1", "shorts", &[], NOW);
        take_new_uploads(&mut state, "UC2", "shorts", &[], NOW);
        assert!(take_new_uploads(&mut state, "UC1", "shorts", &[entry("s", NOW)], NOW).is_empty());
        assert_eq!(
            ids(&take_new_uploads(
                &mut state,
                "UC2",
                "shorts",
                &[entry("s", NOW)],
                NOW
            )),
            ["s"]
        );
    }

    #[test]
    fn quiet_hours_wrap_midnight_and_need_both_bounds() {
        let night = Some(QuietHours {
            start: Some(22 * 60),
            end: Some(7 * 60),
        });
        assert!(is_within_quiet_hours(night, 23 * 60));
        assert!(is_within_quiet_hours(night, 6 * 60));
        assert!(!is_within_quiet_hours(night, 12 * 60));
        assert!(!is_within_quiet_hours(night, 7 * 60));
        let day = Some(QuietHours {
            start: Some(9 * 60),
            end: Some(17 * 60),
        });
        assert!(is_within_quiet_hours(day, 9 * 60));
        assert!(!is_within_quiet_hours(day, 17 * 60));
        assert!(!is_within_quiet_hours(None, 0));
        assert!(!is_within_quiet_hours(
            Some(QuietHours {
                start: Some(60),
                end: Some(60),
            }),
            60
        ));
        assert!(!is_within_quiet_hours(
            Some(QuietHours {
                start: None,
                end: Some(60),
            }),
            30
        ));
    }

    #[test]
    fn unconfigured_feed_baselines_are_forgotten() {
        let mut state = create_upload_notification_state();
        state.known = vec![
            ("UC1:videos".into(), vec!["a".into()]),
            ("UC1:posts".into(), vec!["b".into()]),
            ("UC2:videos".into(), vec!["c".into()]),
        ];
        state.withheld = vec![
            ("UC1".into(), vec!["m".into()]),
            ("UC2".into(), vec!["n".into()]),
        ];
        let configuration = UploadNotificationConfiguration {
            enabled: true,
            mode: Some("both".into()),
            titles: Vec::new(),
            channels: vec![(
                "UC1".into(),
                ChannelConfiguration {
                    name: "One".into(),
                    feed_types: vec!["videos".into()],
                    members_only: false,
                },
            )],
            thumbnail_url: None,
            quiet_hours: None,
            original_titles: false,
        };
        assert!(forget_unconfigured_feeds(&mut state, &configuration));
        assert_eq!(state.known, [("UC1:videos".to_string(), vec!["a".into()])]);
        assert_eq!(state.withheld, [("UC1".to_string(), vec!["m".into()])]);
        assert!(!forget_unconfigured_feeds(&mut state, &configuration));
    }

    #[test]
    fn post_text_breaks_and_entities_become_plain_text() {
        let normalized = normalize_upload_entries(Some(&[RawUploadEntry {
            post_id: Some(JsValue::String("p".into())),
            post_text: Some(JsValue::String(
                "a<br/>b<BR>c &lt;x&gt; &#65; &#x42; &nbsp;end &unknown; &#x110000; tail <unclosed"
                    .into(),
            )),
            ..Default::default()
        }]));
        assert_eq!(
            normalized[0].title,
            "a\nb\nc <x> A B \u{00A0}end &unknown; &#x110000; tail <unclosed"
        );
    }

    #[test]
    fn thumbnail_url_needs_a_configuration_and_skips_posts() {
        let configuration = UploadNotificationConfiguration {
            enabled: true,
            mode: Some("both".into()),
            titles: Vec::new(),
            channels: Vec::new(),
            thumbnail_url: Some("https://img.example/{id}/hq.jpg".into()),
            quiet_hours: None,
            original_titles: false,
        };
        assert_eq!(
            get_upload_thumbnail_url(Some(&configuration), "videos", "a b"),
            Some("https://img.example/a%20b/hq.jpg".to_string())
        );
        assert_eq!(
            get_upload_thumbnail_url(Some(&configuration), "posts", "p"),
            None
        );
        assert_eq!(get_upload_thumbnail_url(None, "videos", "v"), None);
    }
}
