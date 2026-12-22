//! Port of the pure decisions in
//! `src/renderer/components/ChannelHome/ChannelHome.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, the store getters
//! (`getUseCustomShortsPlayer`, `getHideFeaturedChannels`,
//! `getMembersOnlyChannelIdSet`), and `isVideoHiddenByPreferences`
//! stay with the caller, which passes each item's hidden verdict in.
//! One adaptation: with featured channels hidden, the source reads
//! `shelf.content[0].type` and would throw on an empty shelf; here an
//! empty shelf is simply dropped by the second filter, as it is when
//! featured channels are shown.

/// Class on each shelf's container.
pub const SHELF_CONTAINER_CLASS: &str = "shelfContainer";
/// Class on each shelf's title.
pub const SHELF_TITLE_CLASS: &str = "shelfTitle";
/// Class on the play-all span.
pub const PLAY_ALL_SPAN_CLASS: &str = "playAllSpan";
/// Class on the play-all link.
pub const PLAY_ALL_LINK_CLASS: &str = "playAllLink";
/// Class on the play-all icon.
pub const PLAY_ALL_ICON_CLASS: &str = "thumbnail";
/// Icon shown in the play-all link.
pub const PLAY_ALL_ICON: (&str, &str) = ("fas", "list");
/// Translation key of the play-all link.
pub const VIEW_PLAYLIST_KEY: &str = "Channel.Home.View Playlist";
/// Class on the rule under a shelf title.
pub const SHELF_UNDERLINE_CLASS: &str = "shelfUnderline";
/// Class on a shelf's subtitle.
pub const SHELF_SUBTITLE_CLASS: &str = "shelfSubtitle";

/// One item of a shelf's content. `hidden_by_preferences` is the
/// caller's `isVideoHiddenByPreferences` verdict for the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShelfItem<'a> {
    pub item_type: &'a str,
    pub hidden_by_preferences: bool,
}

/// One shelf of the channel home tab. `None` or an empty string
/// mirrors a missing or empty `playlistId`/`subtitle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shelf<'a> {
    pub title: &'a str,
    pub playlist_id: Option<&'a str>,
    pub subtitle: Option<&'a str>,
    pub is_community: bool,
    pub is_shorts: bool,
    pub content: &'a [ShelfItem<'a>],
}

/// The shelves actually shown: featured-channel shelves go when
/// `hide_featured_channels`, and a shelf disappears when none of its
/// items are shown (members-only shelves whose videos are all hidden).
pub fn filtered_shelves<'a>(
    shelves: &'a [Shelf<'a>],
    hide_featured_channels: bool,
) -> Vec<&'a Shelf<'a>> {
    shelves
        .iter()
        .filter(|shelf| {
            !hide_featured_channels
                || shelf.content.first().map(|item| item.item_type) != Some("channel")
        })
        .filter(|shelf| shelf.content.iter().any(|item| !item.hidden_by_preferences))
        .collect()
}

/// How one filtered shelf renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfView {
    /// Play-all link target, when the shelf has a playlist.
    pub playlist_path: Option<String>,
    /// The subtitle to show, when the shelf has one.
    pub subtitle: Option<String>,
    /// `FtElementList` display: `"list"` for community shelves.
    pub display: &'static str,
    /// Whether shorts use the custom shorts player.
    pub youtube_style_shorts: bool,
    /// Whether all items render lazily (shelves past the third).
    pub render_all_items_lazily: bool,
}

/// The view of the shelf at `index` in the filtered list.
pub fn shelf_view(shelf: &Shelf, index: usize, use_custom_shorts_player: bool) -> ShelfView {
    ShelfView {
        playlist_path: shelf
            .playlist_id
            .filter(|id| !id.is_empty())
            .map(|id| format!("/playlist/{id}")),
        subtitle: shelf
            .subtitle
            .filter(|subtitle| !subtitle.is_empty())
            .map(str::to_string),
        display: if shelf.is_community { "list" } else { "" },
        youtube_style_shorts: shelf.is_shorts && use_custom_shorts_player,
        render_all_items_lazily: index > 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(item_type: &str, hidden: bool) -> ShelfItem<'_> {
        ShelfItem {
            item_type,
            hidden_by_preferences: hidden,
        }
    }

    fn shelf<'a>(content: &'a [ShelfItem<'a>]) -> Shelf<'a> {
        Shelf {
            title: "Shelf",
            playlist_id: None,
            subtitle: None,
            is_community: false,
            is_shorts: false,
            content,
        }
    }

    #[test]
    fn featured_channel_shelves_hide_only_when_asked() {
        static CHANNELS: &[ShelfItem] = &[ShelfItem {
            item_type: "channel",
            hidden_by_preferences: false,
        }];
        static VIDEOS: &[ShelfItem] = &[ShelfItem {
            item_type: "video",
            hidden_by_preferences: false,
        }];
        let shelves = [shelf(CHANNELS), shelf(VIDEOS)];
        assert_eq!(filtered_shelves(&shelves, false).len(), 2);
        let shown = filtered_shelves(&shelves, true);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].content[0].item_type, "video");
    }

    #[test]
    fn shelf_with_every_item_hidden_disappears() {
        let hidden = [item("video", true), item("video", true)];
        let mixed = [item("video", true), item("video", false)];
        let shelves = [shelf(&hidden), shelf(&mixed)];
        let shown = filtered_shelves(&shelves, false);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].content.len(), 2);
    }

    #[test]
    fn empty_shelf_is_dropped_either_way() {
        let shelves = [shelf(&[])];
        assert!(filtered_shelves(&shelves, false).is_empty());
        assert!(filtered_shelves(&shelves, true).is_empty());
    }

    #[test]
    fn view_links_playlist_and_shows_subtitle() {
        let mut shelf = shelf(&[]);
        shelf.playlist_id = Some("PL123");
        shelf.subtitle = Some("Latest");
        let view = shelf_view(&shelf, 0, false);
        assert_eq!(view.playlist_path.as_deref(), Some("/playlist/PL123"));
        assert_eq!(view.subtitle.as_deref(), Some("Latest"));
    }

    #[test]
    fn empty_playlist_id_and_subtitle_are_absent() {
        let mut shelf = shelf(&[]);
        shelf.playlist_id = Some("");
        shelf.subtitle = Some("");
        let view = shelf_view(&shelf, 0, false);
        assert_eq!(view.playlist_path, None);
        assert_eq!(view.subtitle, None);
    }

    #[test]
    fn community_shelves_list_and_shorts_follow_the_setting() {
        let mut shelf = shelf(&[]);
        shelf.is_community = true;
        shelf.is_shorts = true;
        let view = shelf_view(&shelf, 0, true);
        assert_eq!(view.display, "list");
        assert!(view.youtube_style_shorts);
        assert!(!shelf_view(&shelf, 0, false).youtube_style_shorts);
        shelf.is_community = false;
        shelf.is_shorts = false;
        let view = shelf_view(&shelf, 0, true);
        assert_eq!(view.display, "");
        assert!(!view.youtube_style_shorts);
    }

    #[test]
    fn shelves_past_the_third_render_lazily() {
        let shelf = shelf(&[]);
        assert!(!shelf_view(&shelf, 2, false).render_all_items_lazily);
        assert!(shelf_view(&shelf, 3, false).render_all_items_lazily);
    }
}
