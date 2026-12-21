//! Profile colors and icons as they cross the sync server, ported from
//! `src/renderer/helpers/profile-sync.js`. The unit tests below mirror
//! `tests/unit/profile-sync.test.mjs`.
//!
//! Channel names, avatars, and profile icons are local metadata. Existing
//! remote subscriptions are merged by membership, not updated by metadata
//! refreshes. Separate profiles sync their colors and icons as they are.

pub const MAIN_PROFILE_ID: &str = "allChannels";
pub const THEME_BG_COLOR: &str = "var(--primary-color)";
pub const THEME_TEXT_COLOR: &str = "var(--text-with-main-color)";

const DEFAULT_PROFILE_BACKGROUND: &str = "#000000";
const DEFAULT_PROFILE_TEXT: &str = "#FFFFFF";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileIcon {
    pub kind: String,
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: Option<String>,
    pub bg_color: Option<String>,
    pub text_color: Option<String>,
    pub icon: Option<ProfileIcon>,
    /// Subscribed channel IDs.
    pub subscriptions: Vec<String>,
    pub separate: bool,
}

/// Backgrounds that only make sense locally, so they can't be sent to the
/// sync server.
fn is_local_only_background(color: Option<&str>) -> bool {
    matches!(color, Some("transparent") | Some(THEME_BG_COLOR))
}

/// `fallback` is the original's optional second argument; omitting it and
/// passing null give the same result, so both are `None` here.
pub fn get_sync_profile_background<'a>(
    color: Option<&'a str>,
    fallback: Option<&'a str>,
) -> &'a str {
    let opaque_fallback = match fallback {
        Some(fallback) if !is_local_only_background(Some(fallback)) => fallback,
        _ => DEFAULT_PROFILE_BACKGROUND,
    };
    match color {
        Some(color) if !is_local_only_background(Some(color)) => color,
        _ => opaque_fallback,
    }
}

pub fn get_sync_profile_text_color<'a>(
    color: Option<&'a str>,
    fallback: Option<&'a str>,
) -> Option<&'a str> {
    if color != Some(THEME_TEXT_COLOR) {
        return color;
    }
    match fallback {
        Some(fallback) if fallback != THEME_TEXT_COLOR => Some(fallback),
        _ => Some(DEFAULT_PROFILE_TEXT),
    }
}

pub fn get_merged_profile_text_color<'a>(
    local_bg_color: Option<&str>,
    synced_text_color: Option<&'a str>,
) -> Option<&'a str> {
    if local_bg_color == Some(THEME_BG_COLOR) {
        Some(THEME_TEXT_COLOR)
    } else {
        synced_text_color
    }
}

pub fn get_merged_profile_background<'a>(
    local: Option<&Profile>,
    synced_background: Option<&'a str>,
) -> Option<&'a str> {
    let preserve_local_transparency = local.is_some_and(|local| {
        local.icon.as_ref().is_some_and(|icon| icon.kind == "image")
            && local.bg_color.as_deref() == Some("transparent")
    });
    if preserve_local_transparency {
        return Some("transparent");
    }
    // The sync server can't represent the theme color, so a synced value
    // must not overwrite it.
    if local.and_then(|local| local.bg_color.as_deref()) == Some(THEME_BG_COLOR) {
        Some(THEME_BG_COLOR)
    } else {
        synced_background
    }
}

fn json_string(value: Option<&str>) -> String {
    match value {
        None => "null".to_string(),
        Some(value) => {
            let mut out = String::with_capacity(value.len() + 2);
            out.push('"');
            for ch in value.chars() {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '\u{08}' => out.push_str("\\b"),
                    '\u{0c}' => out.push_str("\\f"),
                    ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
                    ch => out.push(ch),
                }
            }
            out.push('"');
            out
        }
    }
}

fn json_channels(channels: &[String]) -> String {
    let mut sorted: Vec<&String> = channels.iter().collect();
    sorted.sort();
    let items: Vec<String> = sorted
        .iter()
        .map(|channel| json_string(Some(channel)))
        .collect();
    format!("[{}]", items.join(","))
}

fn json_icon(icon: Option<&ProfileIcon>) -> String {
    match icon {
        None => "null".to_string(),
        Some(icon) => match &icon.value {
            Some(value) => format!(
                "{{\"type\":{},\"value\":{}}}",
                json_string(Some(&icon.kind)),
                json_string(Some(value))
            ),
            None => format!("{{\"type\":{}}}", json_string(Some(&icon.kind))),
        },
    }
}

/// The original's `JSON.stringify` of the per-profile sync tuples, sorted
/// by profile ID.
pub fn get_profile_sync_signature(profiles: &[Profile]) -> String {
    let mut tuples: Vec<(&str, String)> = profiles
        .iter()
        .map(|profile| {
            let channels = json_channels(&profile.subscriptions);
            let tuple = if profile.separate {
                format!(
                    "[{},{},{},{},{},{},true]",
                    json_string(Some(&profile.id)),
                    json_string(profile.name.as_deref()),
                    json_string(profile.bg_color.as_deref()),
                    json_string(profile.text_color.as_deref()),
                    json_icon(profile.icon.as_ref()),
                    channels
                )
            } else if profile.id == MAIN_PROFILE_ID {
                format!("[{},{}]", json_string(Some(&profile.id)), channels)
            } else {
                let background = if is_local_only_background(profile.bg_color.as_deref()) {
                    "null".to_string()
                } else {
                    json_string(Some(get_sync_profile_background(
                        profile.bg_color.as_deref(),
                        None,
                    )))
                };
                let text = if profile.text_color.as_deref() == Some(THEME_TEXT_COLOR) {
                    "null".to_string()
                } else {
                    json_string(profile.text_color.as_deref())
                };
                format!(
                    "[{},{},{},{},{}]",
                    json_string(Some(&profile.id)),
                    json_string(profile.name.as_deref()),
                    background,
                    text,
                    channels
                )
            };
            (profile.id.as_str(), tuple)
        })
        .collect();
    tuples.sort_by(|a, b| a.0.cmp(b.0));
    let items: Vec<String> = tuples.into_iter().map(|(_, tuple)| tuple).collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(bg_color: Option<&str>, icon: Option<ProfileIcon>) -> Profile {
        Profile {
            id: "profile".to_string(),
            name: None,
            bg_color: bg_color.map(str::to_string),
            text_color: None,
            icon,
            subscriptions: Vec::new(),
            separate: false,
        }
    }

    #[test]
    fn syncs_an_opaque_fallback_for_transparent_profile_backgrounds() {
        assert_eq!(
            get_sync_profile_background(Some("transparent"), None),
            "#000000"
        );
        assert_eq!(
            get_sync_profile_background(Some("transparent"), Some("transparent")),
            "#000000"
        );
        assert_eq!(
            get_sync_profile_background(Some("transparent"), Some("#123456")),
            "#123456"
        );
        assert_eq!(get_sync_profile_background(None, None), "#000000");
        assert_eq!(
            get_sync_profile_background(Some("#123456"), None),
            "#123456"
        );
    }

    #[test]
    fn keeps_transparency_whenever_the_local_image_is_retained() {
        let image_profile = profile(
            Some("transparent"),
            Some(ProfileIcon {
                kind: "image".to_string(),
                value: Some("data:image/webp;base64,AA==".to_string()),
            }),
        );
        assert_eq!(
            get_merged_profile_background(Some(&image_profile), Some("#000000")),
            Some("transparent")
        );
        assert_eq!(
            get_merged_profile_background(Some(&image_profile), Some("#123456")),
            Some("transparent")
        );
        assert_eq!(
            get_merged_profile_background(
                Some(&profile(Some("transparent"), None)),
                Some("#000000")
            ),
            Some("#000000")
        );
    }

    #[test]
    fn syncs_a_concrete_color_instead_of_the_theme_color_placeholders() {
        assert_eq!(
            get_sync_profile_background(Some(THEME_BG_COLOR), None),
            "#000000"
        );
        assert_eq!(
            get_sync_profile_background(Some(THEME_BG_COLOR), Some(THEME_BG_COLOR)),
            "#000000"
        );
        assert_eq!(
            get_sync_profile_background(Some(THEME_BG_COLOR), Some("#123456")),
            "#123456"
        );

        assert_eq!(
            get_sync_profile_text_color(Some(THEME_TEXT_COLOR), None),
            Some("#FFFFFF")
        );
        assert_eq!(
            get_sync_profile_text_color(Some(THEME_TEXT_COLOR), Some(THEME_TEXT_COLOR)),
            Some("#FFFFFF")
        );
        assert_eq!(
            get_sync_profile_text_color(Some(THEME_TEXT_COLOR), Some("#123456")),
            Some("#123456")
        );
        assert_eq!(
            get_sync_profile_text_color(Some("#123456"), None),
            Some("#123456")
        );
    }

    #[test]
    fn keeps_following_the_theme_color_when_a_synced_color_comes_back() {
        let theme_profile = profile(Some(THEME_BG_COLOR), None);
        assert_eq!(
            get_merged_profile_background(Some(&theme_profile), Some("#123456")),
            Some(THEME_BG_COLOR)
        );
        assert_eq!(
            get_merged_profile_text_color(theme_profile.bg_color.as_deref(), Some("#123456")),
            Some(THEME_TEXT_COLOR)
        );

        let colored = profile(Some("#abcdef"), None);
        assert_eq!(
            get_merged_profile_background(Some(&colored), Some("#123456")),
            Some("#123456")
        );
        assert_eq!(
            get_merged_profile_text_color(colored.bg_color.as_deref(), Some("#123456")),
            Some("#123456")
        );
    }

    #[test]
    fn signature_sorts_profiles_and_channels_and_hides_local_colors() {
        let mut main = profile(Some(THEME_BG_COLOR), None);
        main.id = MAIN_PROFILE_ID.to_string();
        main.subscriptions = vec!["b".to_string(), "a".to_string()];
        let mut other = profile(Some("transparent"), None);
        other.id = "other".to_string();
        other.name = Some("Other".to_string());
        other.text_color = Some(THEME_TEXT_COLOR.to_string());
        assert_eq!(
            get_profile_sync_signature(&[other, main]),
            "[[\"allChannels\",[\"a\",\"b\"]],[\"other\",\"Other\",null,null,[]]]"
        );
    }
}
