//! An artist topic channel's releases, ported from
//! `getLocalArtistTopicChannelReleases` and
//! `getLocalArtistTopicChannelReleasesContinuation` in
//! `src/renderer/helpers/api/local.js`, which no earlier module
//! covered (the playlist parsing itself is `local_feed_parser_helpers`).
//!
//! Caller boundary: the youtubei.js channel, parsing the raw
//! engagement panel, calling the continuation endpoint, and parsing
//! each playlist in the request language stay with the caller, which
//! hands in whether each nested node the source reaches for exists
//! and the memo lists under each node type. `None` is a missing
//! JavaScript value; an empty list is present, as `??` only skips
//! null and undefined.

/// What loading the releases does first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleasesPlan {
    /// No engagement panel, or no continuation item inside it: the
    /// channel's own playlists, with no continuation.
    ChannelPlaylists,
    /// A continuation item was found: load the releases through it.
    Continuation,
}

/// The plan from the two existence checks, in source order: the raw
/// engagement panel on the first shelf's first top-level button, then
/// the continuation item at `content.contents[0].contents[0]` of the
/// parsed panel. Either one missing falls back the same way.
pub fn releases_plan(has_raw_engagement_panel: bool, has_continuation_item: bool) -> ReleasesPlan {
    if has_raw_engagement_panel && has_continuation_item {
        ReleasesPlan::Continuation
    } else {
        ReleasesPlan::ChannelPlaylists
    }
}

/// The playlist node types a continuation response's memo is searched
/// under, in priority order.
pub const MEMO_PLAYLIST_TYPES: [&str; 3] = ["GridPlaylist", "LockupView", "Playlist"];

/// One continuation page of releases: which memo list to parse (empty
/// when the memo holds none of the three types) and whether another
/// continuation follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContinuationPage<'a, T> {
    pub playlists: &'a [T],
    pub has_continuation: bool,
}

/// `memo.get('GridPlaylist') ?? memo.get('LockupView') ??
/// memo.get('Playlist')`, with the first `ContinuationItem` as the
/// next page's data or `null`. A present but empty list wins over
/// the later types, exactly as `??` behaves.
pub fn continuation_page<'a, T>(
    grid_playlists: Option<&'a [T]>,
    lockup_views: Option<&'a [T]>,
    playlists: Option<&'a [T]>,
    continuation_items: Option<&[T]>,
) -> ContinuationPage<'a, T> {
    ContinuationPage {
        playlists: grid_playlists.or(lockup_views).or(playlists).unwrap_or(&[]),
        has_continuation: continuation_items.is_some_and(|items| !items.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_panel_or_item_falls_back_to_the_channel_playlists() {
        assert_eq!(releases_plan(false, false), ReleasesPlan::ChannelPlaylists);
        assert_eq!(releases_plan(false, true), ReleasesPlan::ChannelPlaylists);
        assert_eq!(releases_plan(true, false), ReleasesPlan::ChannelPlaylists);
        assert_eq!(releases_plan(true, true), ReleasesPlan::Continuation);
    }

    #[test]
    fn the_memo_types_win_in_priority_order() {
        let grid = [1];
        let lockup = [2];
        let plain = [3];
        let page = continuation_page(Some(&grid), Some(&lockup), Some(&plain), None::<&[i32]>);
        assert_eq!(page.playlists, &[1]);
        let page = continuation_page(None, Some(&lockup), Some(&plain), None::<&[i32]>);
        assert_eq!(page.playlists, &[2]);
        let page = continuation_page(None, None, Some(&plain), None::<&[i32]>);
        assert_eq!(page.playlists, &[3]);
    }

    #[test]
    fn an_empty_list_is_present_and_still_wins() {
        // `[] ?? x` is `[]` in JavaScript, so no releases parse even
        // though a later memo type holds some.
        let empty: [i32; 0] = [];
        let plain = [3];
        let page = continuation_page(Some(&empty), None, Some(&plain), None::<&[i32]>);
        assert!(page.playlists.is_empty());
    }

    #[test]
    fn no_memo_list_means_no_releases() {
        let page = continuation_page::<i32>(None, None, None, None);
        assert!(page.playlists.is_empty());
        assert!(!page.has_continuation);
    }

    #[test]
    fn only_a_first_continuation_item_means_another_page() {
        let items = [9, 8];
        assert!(continuation_page::<i32>(None, None, None, Some(&items)).has_continuation);
        let none: [i32; 0] = [];
        assert!(!continuation_page::<i32>(None, None, None, Some(&none)).has_continuation);
    }
}
