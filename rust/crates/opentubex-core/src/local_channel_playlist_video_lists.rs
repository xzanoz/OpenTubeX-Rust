//! Assembling channel and playlist video lists, ported from
//! `parseLocalChannelVideos` and `parseLocalPlaylistVideos` in
//! `src/renderer/helpers/api/local-feed-parsers.js`.
//!
//! Caller boundary: the youtubei.js nodes and the per-video parsers
//! (`parseLocalListVideo`, `parseLocalPlaylistVideo`, already ported
//! in reduced form) stay with the caller, as does the
//! `shouldHideMembersOnly` setting check. This module owns the list
//! rules around them: which videos count as members-only, that hidden
//! videos are never parsed, that unparseable videos drop out, and how
//! a playlist's channel fills in a missing author.

/// The badge style YouTube uses for both members-only and
/// members-first videos.
pub const MEMBERS_ONLY_BADGE_STYLE: &str = "BADGE_STYLE_TYPE_MEMBERS_ONLY";

/// Whether a channel video is members-only: only a `Video` node can
/// be, and only when one of its badges carries the members-only
/// style. A lockup with the same badge does not count.
pub fn is_members_only_video(is_video_node: bool, badge_styles: &[Option<&str>]) -> bool {
    is_video_node
        && badge_styles
            .iter()
            .any(|style| *style == Some(MEMBERS_ONLY_BADGE_STYLE))
}

/// `parseLocalChannelVideos`: drops the videos the members-only
/// setting hides (without parsing them) and the ones the parser
/// cannot read, keeping the rest in order. `should_hide` is consulted
/// for every video, members-only or not, as in the source.
pub fn collect_channel_videos<T, U>(
    videos: impl IntoIterator<Item = T>,
    is_members_only: impl Fn(&T) -> bool,
    should_hide: impl Fn(bool) -> bool,
    parse: impl Fn(T) -> Option<U>,
) -> Vec<U> {
    videos
        .into_iter()
        .filter(|video| !should_hide(is_members_only(video)))
        .filter_map(parse)
        .collect()
}

/// `parseLocalPlaylistVideos`: drops the entries the parser cannot
/// read, then, when the playlist's channel is known, fills in the
/// author of entries that name none. A missing or empty channel ID
/// fills nothing, and an empty-string author is kept, as `??=` only
/// replaces `null` and `undefined`.
pub fn collect_playlist_videos<T, U>(
    videos: impl IntoIterator<Item = T>,
    parse: impl Fn(T) -> Option<U>,
    author_id: impl Fn(&mut U) -> &mut Option<String>,
    channel_id: Option<&str>,
) -> Vec<U> {
    let mut parsed: Vec<U> = videos.into_iter().filter_map(parse).collect();
    if let Some(channel_id) = channel_id.filter(|id| !id.is_empty()) {
        for video in &mut parsed {
            let slot = author_id(video);
            if slot.is_none() {
                *slot = Some(channel_id.to_string());
            }
        }
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_video_nodes_with_the_badge_are_members_only() {
        let badges = [
            Some("BADGE_STYLE_TYPE_SIMPLE"),
            Some(MEMBERS_ONLY_BADGE_STYLE),
        ];
        assert!(is_members_only_video(true, &badges));
        assert!(!is_members_only_video(false, &badges));
        assert!(!is_members_only_video(true, &[None, Some("other")]));
        assert!(!is_members_only_video(true, &[]));
    }

    #[test]
    fn hidden_channel_videos_are_never_parsed() {
        // (name, members-only, parseable)
        let videos = [
            ("open", false, true),
            ("members", true, true),
            ("broken", false, false),
            ("last", false, true),
        ];
        let parsed = collect_channel_videos(
            videos,
            |video| video.1,
            |members_only| members_only,
            |video| video.2.then_some(video.0),
        );
        assert_eq!(parsed, ["open", "last"]);
    }

    #[test]
    fn the_hide_check_sees_every_video() {
        let seen = std::cell::RefCell::new(Vec::new());
        let parsed = collect_channel_videos(
            [true, false],
            |members_only| *members_only,
            |members_only| {
                seen.borrow_mut().push(members_only);
                false
            },
            Some,
        );
        assert_eq!(parsed, [true, false]);
        assert_eq!(*seen.borrow(), [true, false]);
    }

    #[test]
    fn playlist_channel_fills_only_missing_authors() {
        let entries = [
            Some(Some("UCauthor".to_string())),
            Some(None),
            None,
            Some(Some(String::new())),
        ];
        let parsed =
            collect_playlist_videos(entries, |entry| entry, |author| author, Some("UCchannel"));
        assert_eq!(
            parsed,
            [
                Some("UCauthor".to_string()),
                Some("UCchannel".to_string()),
                Some(String::new()),
            ]
        );
    }

    #[test]
    fn a_missing_or_empty_channel_fills_nothing() {
        for channel_id in [None, Some("")] {
            let parsed = collect_playlist_videos(
                [Some(None::<String>)],
                |entry| entry,
                |author| author,
                channel_id,
            );
            assert_eq!(parsed, [None]);
        }
    }
}
