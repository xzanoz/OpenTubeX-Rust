//! Importing the "Youtube Speed By Channel" userscript's stored
//! speeds, ported from `src/renderer/helpers/speed-by-channel-import.js`.
//!
//! Caller boundary: resolving handles over the network, reporting
//! progress, and saving the result stay with the caller. The caller
//! resolves each `@handle` entry (in entry order, at most
//! [`HANDLE_RESOLUTION_CONCURRENCY`] at a time) and passes the
//! channel IDs, or `None` for a handle that did not resolve or whose
//! lookup failed, to [`resolve_speed_by_channel_values`]. The unit
//! tests below mirror the parsing and resolving cases of
//! `tests/unit/speed-by-channel-import.test.mjs`; its file-picker and
//! settings-saving cases live in the Vue component, not here.

/// How many handles the caller resolves at once.
pub const HANDLE_RESOLUTION_CONCURRENCY: usize = 4;

/// A parsed JSON value, as much of one as the import reads. Anything
/// that is not a record or a number is `Other`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JsonValue<'a> {
    Record(&'a [(String, JsonValue<'a>)]),
    Number(f64),
    Other,
}

/// One stored speed: a handle, a channel name, or a channel ID, and
/// its playback speed.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeedByChannelEntry {
    pub key: String,
    pub speed: f64,
}

/// A subscription a stored channel name can match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subscription<'a> {
    pub id: &'a str,
    pub name: Option<&'a str>,
}

/// The resolved import: speeds by channel ID in first-set order, and
/// the keys that matched no channel.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSpeeds {
    pub speeds: Vec<(String, f64)>,
    pub not_found: Vec<String>,
}

/// Whether a key is a channel ID: `UC` and 22 word or hyphen
/// characters.
fn is_channel_id(key: &str) -> bool {
    key.len() == 24
        && key.starts_with("UC")
        && key[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Reads the values stored by the userscript. It saves each
/// channel's speed under both the channel's handle and its name,
/// next to its own settings, which are prefixed with `_YSC-`.
/// Tampermonkey nests the values in `data` when exporting a
/// script's storage.
pub fn parse_speed_by_channel_values(json: JsonValue) -> Vec<SpeedByChannelEntry> {
    let values = match json {
        JsonValue::Record(entries) => match entries
            .iter()
            .find(|(key, _)| key == "data")
            .map(|(_, value)| *value)
        {
            Some(data @ JsonValue::Record(_)) => data,
            _ => json,
        },
        _ => json,
    };
    let JsonValue::Record(entries) = values else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|(key, speed)| match speed {
            JsonValue::Number(speed)
                if !key.starts_with("_YSC-")
                    && !key.trim().is_empty()
                    && speed.is_finite()
                    && *speed > 0.0 =>
            {
                Some(SpeedByChannelEntry {
                    key: key.trim().to_string(),
                    speed: *speed,
                })
            }
            _ => None,
        })
        .collect()
}

/// Maps the userscript's keys to channel IDs. Handles, resolved by
/// the caller into `handle_ids` in the order the `@handle` entries
/// appear, win over names, which can only be matched against the
/// subscriptions. Unmatched names are only reported when there are
/// no handles, as newer versions of the userscript save every
/// channel under both.
pub fn resolve_speed_by_channel_values(
    entries: &[SpeedByChannelEntry],
    subscriptions: &[Subscription],
    handle_ids: &[Option<String>],
) -> ResolvedSpeeds {
    let mut speeds: Vec<(String, f64)> = Vec::new();
    let handles: Vec<&SpeedByChannelEntry> = entries
        .iter()
        .filter(|entry| entry.key.starts_with('@'))
        .collect();
    let names: Vec<&SpeedByChannelEntry> = entries
        .iter()
        .filter(|entry| !entry.key.starts_with('@') && !is_channel_id(&entry.key))
        .collect();

    for entry in entries {
        if is_channel_id(&entry.key) {
            match speeds.iter_mut().find(|(id, _)| *id == entry.key) {
                Some((_, speed)) => *speed = entry.speed,
                None => speeds.push((entry.key.clone(), entry.speed)),
            }
        }
    }

    let mut not_found = Vec::new();
    for (entry, id) in handles.iter().zip(handle_ids) {
        match id {
            None => not_found.push(entry.key.clone()),
            Some(id) => {
                if !speeds.iter().any(|(existing, _)| existing == id) {
                    speeds.push((id.clone(), entry.speed));
                }
            }
        }
    }

    // `None` for names shared by several subscriptions.
    let mut ids_by_name: Vec<(String, Option<String>)> = Vec::new();
    for subscription in subscriptions {
        let Some(name) = subscription.name else {
            continue;
        };
        let normalized_name = name.trim().to_lowercase();
        if normalized_name.is_empty() {
            continue;
        }
        match ids_by_name
            .iter_mut()
            .find(|(existing, _)| *existing == normalized_name)
        {
            Some((_, id)) => {
                if id.as_deref() != Some(subscription.id) {
                    *id = None;
                }
            }
            None => ids_by_name.push((normalized_name, Some(subscription.id.to_string()))),
        }
    }

    for entry in names {
        let id = ids_by_name
            .iter()
            .find(|(name, _)| *name == entry.key.to_lowercase())
            .and_then(|(_, id)| id.as_ref());
        match id {
            Some(id) => {
                if !speeds.iter().any(|(existing, _)| existing == id) {
                    speeds.push((id.clone(), entry.speed));
                }
            }
            None => {
                if handles.is_empty() {
                    not_found.push(entry.key.clone());
                }
            }
        }
    }

    ResolvedSpeeds { speeds, not_found }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL_ID: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const OTHER_CHANNEL_ID: &str = "UCbbbbbbbbbbbbbbbbbbbbbb";

    fn record<'a>(entries: Vec<(&str, JsonValue<'a>)>) -> Vec<(String, JsonValue<'a>)> {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    fn entry(key: &str, speed: f64) -> SpeedByChannelEntry {
        SpeedByChannelEntry {
            key: key.to_string(),
            speed,
        }
    }

    // Mirrors "reads channel speeds and skips the userscript
    // settings and invalid values".
    #[test]
    fn reads_channel_speeds_and_skips_settings_and_invalid_values() {
        let values = record(vec![
            ("_YSC-DEFAULT_SPEED", JsonValue::Number(1.5)),
            ("_YSC-BUTTON_TEMPLATES", JsonValue::Other),
            ("@handle", JsonValue::Number(1.75)),
            ("Channel Name ", JsonValue::Number(2.0)),
            (CHANNEL_ID, JsonValue::Number(1.25)),
            ("zero", JsonValue::Number(0.0)),
            ("text", JsonValue::Other),
            ("infinite", JsonValue::Number(f64::INFINITY)),
        ]);
        let expected = vec![
            entry("@handle", 1.75),
            entry("Channel Name", 2.0),
            entry(CHANNEL_ID, 1.25),
        ];
        assert_eq!(
            parse_speed_by_channel_values(JsonValue::Record(&values)),
            expected
        );
        // Tampermonkey's storage export
        let export = record(vec![
            ("ts", JsonValue::Number(1.0)),
            ("data", JsonValue::Record(&values)),
        ]);
        assert_eq!(
            parse_speed_by_channel_values(JsonValue::Record(&export)),
            expected
        );
        assert_eq!(parse_speed_by_channel_values(JsonValue::Other), vec![]);
        let data_number = record(vec![("data", JsonValue::Number(1.5))]);
        assert_eq!(
            parse_speed_by_channel_values(JsonValue::Record(&data_number)),
            vec![entry("data", 1.5)]
        );
    }

    // Mirrors "resolves handles over the network and lets them win
    // over names"; the caller-resolved IDs stand in for the network,
    // with `None` for the deleted handle and the failed lookup.
    #[test]
    fn resolved_handles_win_over_names() {
        let entries = vec![
            entry("Subscribed", 1.25),
            entry("@subscribed", 2.0),
            entry("@unsubscribed", 1.5),
            entry("Unsubscribed", 1.5),
            entry("@deleted", 3.0),
            entry("@offline", 3.0),
        ];
        let resolved = resolve_speed_by_channel_values(
            &entries,
            &[Subscription {
                id: CHANNEL_ID,
                name: Some("Subscribed"),
            }],
            &[
                Some(CHANNEL_ID.to_string()),
                Some(OTHER_CHANNEL_ID.to_string()),
                None,
                None,
            ],
        );
        assert_eq!(
            resolved.speeds,
            vec![
                (CHANNEL_ID.to_string(), 2.0),
                (OTHER_CHANNEL_ID.to_string(), 1.5),
            ]
        );
        // Names duplicate the handles of newer versions, so only
        // handles are reported.
        assert_eq!(resolved.not_found, vec!["@deleted", "@offline"]);
    }

    // Mirrors "matches names from older versions against the
    // subscriptions".
    #[test]
    fn matches_names_against_the_subscriptions() {
        let entries = vec![
            entry("subscribed channel", 1.5),
            entry("Shared", 2.0),
            entry("Unknown", 2.0),
            entry(OTHER_CHANNEL_ID, 1.25),
        ];
        let resolved = resolve_speed_by_channel_values(
            &entries,
            &[
                Subscription {
                    id: CHANNEL_ID,
                    name: Some("Subscribed Channel "),
                },
                Subscription {
                    id: "UCcccccccccccccccccccccc",
                    name: Some("Shared"),
                },
                Subscription {
                    id: "UCdddddddddddddddddddddd",
                    name: Some("shared"),
                },
            ],
            &[],
        );
        assert_eq!(
            resolved.speeds,
            vec![
                (OTHER_CHANNEL_ID.to_string(), 1.25),
                (CHANNEL_ID.to_string(), 1.5),
            ]
        );
        assert_eq!(resolved.not_found, vec!["Shared", "Unknown"]);
    }
}
