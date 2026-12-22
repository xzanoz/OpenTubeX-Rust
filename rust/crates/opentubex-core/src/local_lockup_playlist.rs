//! The playlist branch of `parseLockupView` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: the
//! `ALBUM`, `COURSE`, `PLAYLIST`, `PODCAST`, and `SHOW`
//! lockups. `local_playlist_types` ported this branch's
//! type flags; its identity, channel choice, mix filter,
//! and show count text were left with the caller.
//!
//! Caller boundary: the youtubei.js lockup stays with the
//! caller, which hands in the fields the branch reads and
//! resolves `getTextVerification` (ported in
//! `verified_badges`) for the channel part. The thumbnail
//! and the first badge's text are read directly in the
//! source, which throws without them; here they arrive as
//! `Option`s. No JavaScript unit test covers this branch
//! directly, so the tests follow the source.

/// The first metadata part of a playlist lockup, reduced
/// to what the branch reads: its text, whether its
/// endpoint is a channel page, and that endpoint's browse
/// id. The verification is `getTextVerification`'s answer
/// for the part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockupChannelPart {
    pub text: Option<String>,
    pub is_channel_endpoint: bool,
    pub browse_id: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
}

/// A playlist lockup, reduced to the fields its branch
/// reads. `badge_text` is the thumbnail overlay badge
/// view's first badge text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockupPlaylist {
    pub content_type: String,
    pub content_id: Option<String>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub badge_text: Option<String>,
    pub channel_part: Option<LockupChannelPart>,
}

/// The playlist object the branch returns, without the
/// type flags `local_playlist_types` owns. A show's
/// `video_count` is the source's `undefined` and its count
/// arrives as `item_count_text` instead; a non-show's
/// `video_count` is `None` for `NaN`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedLockupPlaylist {
    pub playlist_id: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub channel_name: Option<String>,
    pub channel_id: Option<String>,
    pub author_verified: bool,
    pub author_verified_artist: bool,
    pub video_count: Option<i64>,
    pub item_count_text: Option<String>,
    pub is_show: bool,
}

/// `extractNumberFromString`: the digits only, `None` for
/// JavaScript's `NaN`. Localized digits are normalized by
/// the caller, as in `local_playlist_types`.
fn extract_number(text: Option<&str>) -> Option<i64> {
    let digits: String = text?.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The playlist branch of `parseLockupView`. `None` is
/// the source's `null`: a lockup of another content type
/// (the other branches' business), one without an id, or
/// a mix without a playlist page, which the app does not
/// support. The caller's channel is the fallback the
/// lockup's own channel part may replace.
pub fn parse_lockup_playlist(
    lockup: &LockupPlaylist,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> Option<ParsedLockupPlaylist> {
    if !matches!(
        lockup.content_type.as_str(),
        "ALBUM" | "COURSE" | "PLAYLIST" | "PODCAST" | "SHOW"
    ) {
        return None;
    }
    let playlist_id = lockup.content_id.as_deref().filter(|id| !id.is_empty())?;
    // Filter out mixes without playlist pages (we don't
    // support watch page-only mixes).
    if playlist_id.starts_with("RD") && !playlist_id.starts_with("RDCL") {
        return None;
    }

    let mut channel_name = channel_name.map(str::to_string);
    let mut channel_id = channel_id.map(str::to_string);
    let mut author_verified = false;
    let mut author_verified_artist = false;
    if let Some(part) = lockup
        .channel_part
        .as_ref()
        .filter(|part| part.is_channel_endpoint)
    {
        // Albums can name the channel "Playlist", in the
        // app's language. The caller's name of that channel
        // is already the right one.
        if (part.text.as_deref() != Some("Playlist")
            && part.browse_id.as_deref() != channel_id.as_deref())
            || channel_name.as_deref().unwrap_or_default().is_empty()
        {
            channel_name = part.text.clone();
        }
        channel_id = part.browse_id.clone();
        author_verified = part.author_verified;
        author_verified_artist = part.author_verified_artist;
    }

    let is_show = lockup.content_type == "SHOW";
    Some(ParsedLockupPlaylist {
        playlist_id: playlist_id.to_string(),
        title: lockup.title.clone().unwrap_or_default(),
        thumbnail: lockup.thumbnail.clone(),
        channel_name,
        channel_id,
        author_verified,
        author_verified_artist,
        video_count: if is_show {
            None
        } else {
            extract_number(lockup.badge_text.as_deref())
        },
        item_count_text: if is_show {
            lockup.badge_text.clone()
        } else {
            None
        },
        is_show,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lockup(content_type: &str) -> LockupPlaylist {
        LockupPlaylist {
            content_type: content_type.to_string(),
            content_id: Some("PL123".to_string()),
            title: Some("A Playlist".to_string()),
            thumbnail: Some("https://example.com/thumb.jpg".to_string()),
            badge_text: Some("12 videos".to_string()),
            channel_part: None,
        }
    }

    fn channel_part(text: &str, browse_id: &str) -> LockupChannelPart {
        LockupChannelPart {
            text: Some(text.to_string()),
            is_channel_endpoint: true,
            browse_id: Some(browse_id.to_string()),
            author_verified: true,
            author_verified_artist: false,
        }
    }

    #[test]
    fn a_playlist_lockup_parses_with_the_caller_channel() {
        let parsed = parse_lockup_playlist(&lockup("PLAYLIST"), Some("UCcaller"), Some("Caller"))
            .expect("a playlist");
        assert_eq!(parsed.playlist_id, "PL123");
        assert_eq!(parsed.title, "A Playlist");
        assert_eq!(parsed.channel_id.as_deref(), Some("UCcaller"));
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        assert_eq!(parsed.video_count, Some(12));
        assert_eq!(parsed.item_count_text, None);
        assert!(!parsed.is_show);
        assert!(!parsed.author_verified);
    }

    #[test]
    fn every_playlist_content_type_parses_and_others_do_not() {
        for content_type in ["ALBUM", "COURSE", "PLAYLIST", "PODCAST", "SHOW"] {
            assert!(
                parse_lockup_playlist(&lockup(content_type), None, None).is_some(),
                "{content_type}"
            );
        }
        for content_type in ["VIDEO", "CHANNEL", "MOVIE", "playlist", ""] {
            assert_eq!(
                parse_lockup_playlist(&lockup(content_type), None, None),
                None,
                "{content_type}"
            );
        }
    }

    #[test]
    fn mixes_without_a_playlist_page_are_dropped() {
        let mut input = lockup("PLAYLIST");
        input.content_id = Some("RDmix123".to_string());
        assert_eq!(parse_lockup_playlist(&input, None, None), None);
        input.content_id = Some("RD".to_string());
        assert_eq!(parse_lockup_playlist(&input, None, None), None);
        // Auto-generated album playlists keep their page.
        input.content_id = Some("RDCLAK5uy_123".to_string());
        assert!(parse_lockup_playlist(&input, None, None).is_some());
        // The prefix check is case-sensitive.
        input.content_id = Some("rdmix123".to_string());
        assert!(parse_lockup_playlist(&input, None, None).is_some());
        input.content_id = Some(String::new());
        assert_eq!(parse_lockup_playlist(&input, None, None), None);
        input.content_id = None;
        assert_eq!(parse_lockup_playlist(&input, None, None), None);
    }

    #[test]
    fn a_show_counts_its_items_as_text() {
        let mut input = lockup("SHOW");
        input.badge_text = Some("3 seasons".to_string());
        let parsed = parse_lockup_playlist(&input, None, None).expect("a show");
        assert!(parsed.is_show);
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.item_count_text.as_deref(), Some("3 seasons"));
    }

    #[test]
    fn the_channel_part_replaces_the_caller_channel() {
        let mut input = lockup("ALBUM");
        input.channel_part = Some(channel_part("Artist", "UCartist"));
        let parsed =
            parse_lockup_playlist(&input, Some("UCcaller"), Some("Caller")).expect("an album");
        assert_eq!(parsed.channel_name.as_deref(), Some("Artist"));
        assert_eq!(parsed.channel_id.as_deref(), Some("UCartist"));
        assert!(parsed.author_verified);
    }

    #[test]
    fn a_playlist_named_channel_keeps_the_caller_name() {
        let mut input = lockup("ALBUM");
        input.channel_part = Some(channel_part("Playlist", "UCartist"));
        let parsed =
            parse_lockup_playlist(&input, Some("UCcaller"), Some("Caller")).expect("an album");
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        // The id still comes from the part.
        assert_eq!(parsed.channel_id.as_deref(), Some("UCartist"));
        // Without a caller name, the part's name is used.
        let parsed = parse_lockup_playlist(&input, Some("UCcaller"), None).expect("an album");
        assert_eq!(parsed.channel_name.as_deref(), Some("Playlist"));
        // The same channel named properly also keeps the
        // caller's name for it.
        input.channel_part = Some(channel_part("Artist", "UCcaller"));
        let parsed =
            parse_lockup_playlist(&input, Some("UCcaller"), Some("Caller")).expect("an album");
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
    }

    #[test]
    fn a_non_channel_part_is_ignored() {
        let mut input = lockup("PLAYLIST");
        let mut part = channel_part("12 videos", "UCartist");
        part.is_channel_endpoint = false;
        input.channel_part = Some(part);
        let parsed =
            parse_lockup_playlist(&input, Some("UCcaller"), Some("Caller")).expect("a playlist");
        assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
        assert_eq!(parsed.channel_id.as_deref(), Some("UCcaller"));
        assert!(!parsed.author_verified);
    }

    #[test]
    fn a_missing_title_and_badge_count_stay_empty() {
        let mut input = lockup("PODCAST");
        input.title = None;
        input.badge_text = Some("episodes".to_string());
        let parsed = parse_lockup_playlist(&input, None, None).expect("a podcast");
        assert_eq!(parsed.title, "");
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.channel_name, None);
        assert_eq!(parsed.channel_id, None);
    }
}
