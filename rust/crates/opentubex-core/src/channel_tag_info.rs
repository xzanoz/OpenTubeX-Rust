//! Channel tag info, ported from `findChannelTagInfo` in
//! `src/renderer/helpers/channels.js` (with the backend order from
//! `requestWithFallback`/`getApiOrder`). The unit tests below mirror
//! `tests/unit/channel-tag-info.test.mjs`.
//!
//! The caller performs the two backend requests; this module decides
//! which runs first, whether a failure falls back to the other, and how
//! the answering backend's channel is shaped. The local channel arrives
//! with its header already parsed, as `parseLocalChannelHeader` does.

/// A channel as the local API reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalChannel {
    pub name: String,
    pub thumbnail_url: String,
    /// The local API answered with an alert instead of a channel.
    pub alert: bool,
}

/// A channel as the Invidious-compatible API (Invidious or Yattee)
/// reports it. Yattee servers can return channels without avatars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousChannel {
    pub author: String,
    pub author_thumbnails: Vec<String>,
}

/// What a channel tag shows, or why it shows nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelTagInfo {
    InvalidId,
    Info {
        preferred_name: String,
        icon: String,
        /// Only local answers link the icon to the channel page.
        icon_href: Option<String>,
    },
    /// Both backends failed (or fallback was off); the original returns
    /// empty fields alongside the error.
    Error(String),
}

/// Whether an id might be a YouTube channel id: `UC` plus 22 word or
/// hyphen characters.
pub fn check_youtube_channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_missing_channel_error(message: &str) -> bool {
    message == "This channel does not exist."
}

/// Reads the channel from the preferred backend, falling back to the
/// other one when allowed. The response is parsed as the backend that
/// answered, which differs from the preferred one after a fallback.
/// Only the preferred backend decides a channel does not exist; a
/// fallback's missing-channel answer is reported as an error.
pub fn find_channel_tag_info(
    id: &str,
    preference: &str,
    fallback: bool,
    supports_local_api: bool,
    mut local: impl FnMut() -> Result<LocalChannel, String>,
    mut invidious: impl FnMut() -> Result<InvidiousChannel, String>,
) -> ChannelTagInfo {
    if !check_youtube_channel_id(id) {
        return ChannelTagInfo::InvalidId;
    }
    // Without local API support only the Invidious-compatible API runs.
    let prefer_invidious = !supports_local_api || matches!(preference, "invidious" | "yattee");
    let can_fall_back = fallback && supports_local_api;

    let mut requests = 0;
    let mut attempt = |from_invidious: bool,
                       local: &mut dyn FnMut() -> Result<LocalChannel, String>,
                       invidious: &mut dyn FnMut() -> Result<InvidiousChannel, String>|
     -> Result<ChannelTagInfo, String> {
        requests += 1;
        if from_invidious {
            let channel = invidious()?;
            Ok(ChannelTagInfo::Info {
                preferred_name: channel.author,
                icon: channel
                    .author_thumbnails
                    .into_iter()
                    .next()
                    .unwrap_or_default(),
                icon_href: None,
            })
        } else {
            let channel = local()?;
            if channel.alert {
                return Ok(ChannelTagInfo::InvalidId);
            }
            Ok(ChannelTagInfo::Info {
                preferred_name: channel.name,
                icon: channel.thumbnail_url,
                icon_href: Some(format!("/channel/{id}")),
            })
        }
    };

    match attempt(prefer_invidious, &mut local, &mut invidious) {
        Ok(info) => info,
        Err(error) => {
            if is_missing_channel_error(&error) {
                // Don't bother with fallback if the channel doesn't exist.
                if requests == 1 {
                    return ChannelTagInfo::InvalidId;
                }
                return ChannelTagInfo::Error(error);
            }
            if !can_fall_back {
                return ChannelTagInfo::Error(error);
            }
            match attempt(!prefer_invidious, &mut local, &mut invidious) {
                Ok(info) => info,
                Err(error) => ChannelTagInfo::Error(error),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL_ID: &str = "UCXuqSBlHAE6Xw-yeJA0Tunw";

    fn local_channel() -> LocalChannel {
        LocalChannel {
            name: "Local name".to_string(),
            thumbnail_url: "https://yt3.ggpht.com/local".to_string(),
            alert: false,
        }
    }

    #[test]
    fn reads_the_local_channel_when_the_invidious_lookup_falls_back() {
        for preference in ["invidious", "yattee"] {
            let info = find_channel_tag_info(
                CHANNEL_ID,
                preference,
                true,
                true,
                || Ok(local_channel()),
                || Err("Server error".to_string()),
            );
            assert_eq!(
                info,
                ChannelTagInfo::Info {
                    preferred_name: "Local name".to_string(),
                    icon: "https://yt3.ggpht.com/local".to_string(),
                    icon_href: Some(format!("/channel/{CHANNEL_ID}")),
                },
                "{preference}"
            );
        }
    }

    #[test]
    fn reads_the_invidious_channel_when_the_local_lookup_falls_back() {
        let info = find_channel_tag_info(
            CHANNEL_ID,
            "local",
            true,
            true,
            || Err("Local error".to_string()),
            || {
                Ok(InvidiousChannel {
                    author: "Invidious name".to_string(),
                    author_thumbnails: vec!["https://invidious.example/avatar".to_string()],
                })
            },
        );
        assert_eq!(
            info,
            ChannelTagInfo::Info {
                preferred_name: "Invidious name".to_string(),
                icon: "https://invidious.example/avatar".to_string(),
                icon_href: None,
            }
        );
    }

    #[test]
    fn keeps_the_channel_name_when_the_channel_has_no_avatar() {
        let info = find_channel_tag_info(
            CHANNEL_ID,
            "yattee",
            false,
            true,
            || Err("unexpected".to_string()),
            || {
                Ok(InvidiousChannel {
                    author: "Yattee name".to_string(),
                    author_thumbnails: Vec::new(),
                })
            },
        );
        assert_eq!(
            info,
            ChannelTagInfo::Info {
                preferred_name: "Yattee name".to_string(),
                icon: String::new(),
                icon_href: None,
            }
        );
    }
}
