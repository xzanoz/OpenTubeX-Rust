//! Port of `src/renderer/components/FtListVideoNumbered/FtListVideoNumbered.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the row and its child list item, the
//! store, the windowed-list observers, drag handling, the button
//! menu, and scroll restoration stay with the caller, which passes
//! their verdicts in. `isExternalMediaHistoryId` and
//! `externalMediaHistoryItem` also stay with the caller; this module
//! only decides which child renders. JS falsiness is kept where the
//! source tests it: an empty `downloadId`, a `null` sort-order flag,
//! and a `0` or `NaN` shell height all behave as absent. There is no
//! JavaScript unit test for this component; the tests below follow
//! the source branches.

/// Events the component emits, in declaration order.
pub const EMITS: [&str; 6] = [
    "move-video-down",
    "move-video-up",
    "move-video-to-the-top",
    "move-video-to-the-bottom",
    "pause-player",
    "remove-from-playlist",
];

/// Default `playlistSortOrder`.
pub const DEFAULT_PLAYLIST_SORT_ORDER: &str = "";
/// Default `downloadId`.
pub const DEFAULT_DOWNLOAD_ID: &str = "";
/// Default `initialVisibleState`: rows start as placeholders.
pub const DEFAULT_INITIAL_VISIBLE_STATE: bool = false;
/// Default `alwaysShowAddToPlaylistButton`.
pub const DEFAULT_ALWAYS_SHOW_ADD_TO_PLAYLIST_BUTTON: bool = false;
/// Default `quickBookmarkButtonEnabled`.
pub const DEFAULT_QUICK_BOOKMARK_BUTTON_ENABLED: bool = true;
/// Default `isVideoDragging`.
pub const DEFAULT_IS_VIDEO_DRAGGING: bool = false;
/// Default `isCurrentVideo`.
pub const DEFAULT_IS_CURRENT_VIDEO: bool = false;
/// Default `nestedScroller`.
pub const DEFAULT_NESTED_SCROLLER: bool = false;
/// Playlist rows show this fraction of the list thumbnail width.
pub const THUMBNAIL_WIDTH_FRACTION: f64 = 0.6;
/// Media query that decides the touch layout for the row menu button.
pub const TOUCH_LAYOUT_QUERY: &str = "(width <= 600px), (pointer: coarse)";
/// Translation key for the reorder hint on the index area.
pub const REORDER_HINT_KEY: &str = "User Playlists.Reorder Hint";
/// `aria-keyshortcuts` on a draggable row's index area.
pub const REORDER_KEYSHORTCUTS: &str = "ArrowUp ArrowDown Home End";
/// Translation key for the downloaded marker's title.
pub const DOWNLOAD_AVAILABLE_KEY: &str = "Downloads.Available Offline";
/// Translation key for the row menu button's title.
pub const MORE_OPTIONS_KEY: &str = "Video.More Options";
/// Size of the row menu button.
pub const MENU_BUTTON_SIZE: u32 = 18;
/// Row menu button padding on a touch layout.
pub const MENU_BUTTON_PADDING_TOUCH: u32 = 15;
/// Row menu button padding otherwise.
pub const MENU_BUTTON_PADDING: u32 = 6;

/// One downloaded file of a download, as far as the row reads it.
/// `available` is `None` for an absent, `null`, or `undefined` flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadFile<'a> {
    pub video_id: &'a str,
    pub available: Option<bool>,
}

/// Whether the download marker shows: the row needs a `downloadId`,
/// and that download must hold a file for this video whose
/// `available` is not explicitly `false`. `files` is `None` when the
/// download or its file list is absent.
pub fn download_available(
    download_id: &str,
    files: Option<&[DownloadFile<'_>]>,
    video_id: &str,
) -> bool {
    if download_id.is_empty() {
        return false;
    }
    files.is_some_and(|files| {
        files
            .iter()
            .any(|file| file.video_id == video_id && file.available != Some(false))
    })
}

/// Whether the row sits in a user playlist (`playlistType === 'user'`).
/// `None` is the prop's `null` default.
pub fn in_user_playlist(playlist_type: Option<&str>) -> bool {
    playlist_type == Some("user")
}

/// Watch page rows of a user playlist keep their row actions in the
/// video's menu instead of more thumbnail shortcuts.
pub fn playlist_row_menu(playlist_type: Option<&str>, appearance: &str) -> bool {
    in_user_playlist(playlist_type) && appearance == "watchPlaylistItem"
}

/// The one menu button decision for a playlist row (upstream
/// 252c67eadd). The edge button is the only menu button on a watch
/// playlist row, for YouTube playlists as well as user playlists,
/// and it opens the video's own menu (`openOptionsMenu` on the card)
/// with the row actions first. The card's own menu button never
/// shows on such a row, so the two buttons cannot sit side by side.
/// Row actions belong to the video menu whether or not the edge
/// button shows, so right-click and long-press keep the full menu
/// when the button setting is off. The mobile bottom sheet already
/// leads with thumbnail actions that include the available user
/// playlist row actions, so it leaves the row actions out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaylistMenuDecision {
    /// Show the single edge menu button.
    pub show_edge_menu_button: bool,
    /// Show the card's own menu button.
    pub show_card_menu_button: bool,
    /// Lead the video menu with the row actions, then a separator.
    pub row_actions_first: bool,
    /// Leave the row actions out of the mobile bottom sheet.
    pub exclude_row_actions_from_mobile_sheet: bool,
}

/// Decide the menu buttons and row actions for a playlist row.
/// `show_watch_playlist_menu_buttons` and `show_video_menu_button`
/// are the store's `getShowWatchPlaylistMenuButtons` and
/// `getShowVideoMenuButton` verdicts.
pub fn playlist_menu_decision(
    playlist_type: Option<&str>,
    appearance: &str,
    show_watch_playlist_menu_buttons: bool,
    show_video_menu_button: bool,
) -> PlaylistMenuDecision {
    let watch_row = appearance == "watchPlaylistItem";
    let row_menu = playlist_row_menu(playlist_type, appearance);
    PlaylistMenuDecision {
        show_edge_menu_button: watch_row && show_watch_playlist_menu_buttons,
        show_card_menu_button: !watch_row && show_video_menu_button,
        row_actions_first: row_menu,
        exclude_row_actions_from_mobile_sheet: row_menu,
    }
}

/// Whether the row can become draggable: a user playlist in custom
/// sort order where the video can move at least one way.
/// `is_sort_order_custom` is `None` for the prop's `null` default,
/// which is falsy in the source.
pub fn can_become_draggable(
    playlist_type: Option<&str>,
    is_sort_order_custom: Option<bool>,
    can_move_video_up: bool,
    can_move_video_down: bool,
) -> bool {
    in_user_playlist(playlist_type)
        && is_sort_order_custom == Some(true)
        && (can_move_video_up || can_move_video_down)
}

/// Which child renders the row's video: media from other sites plays
/// on its media page, like in the history.
pub fn child_component(external_media_item: bool) -> &'static str {
    if external_media_item {
        "FtListFeedItem"
    } else {
        "FtListVideo"
    }
}

/// The icon in the index area: a play marker for the current video,
/// else a grab bar on a draggable row, else nothing. The download
/// marker is separate and can show beside either.
pub fn index_icon(is_current_video: bool, can_become_draggable: bool) -> Option<[&'static str; 2]> {
    if is_current_video {
        Some(["fas", "play"])
    } else if can_become_draggable {
        Some(["fas", "bars"])
    } else {
        None
    }
}

/// The index area's interactive attributes, present only while the
/// row can become draggable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexAreaAttrs {
    pub role: Option<&'static str>,
    pub tabindex: Option<i32>,
    pub aria_label_key: Option<&'static str>,
    pub aria_keyshortcuts: Option<&'static str>,
}

/// The index area attributes for a row.
pub fn index_area_attrs(can_become_draggable: bool) -> IndexAreaAttrs {
    if can_become_draggable {
        IndexAreaAttrs {
            role: Some("button"),
            tabindex: Some(0),
            aria_label_key: Some(REORDER_HINT_KEY),
            aria_keyshortcuts: Some(REORDER_KEYSHORTCUTS),
        }
    } else {
        IndexAreaAttrs {
            role: None,
            tabindex: None,
            aria_label_key: None,
            aria_keyshortcuts: None,
        }
    }
}

/// Whether the `placeholder` class applies.
pub fn placeholder_class(visible: bool) -> bool {
    !visible
}

/// The `data-playlist-drag-item` attribute: present (empty) only on a
/// row that can become draggable.
pub fn drag_item_attr(can_become_draggable: bool) -> Option<&'static str> {
    can_become_draggable.then_some("")
}

/// The placeholder shell's `blockSize` style. A hidden row with a
/// measured height keeps that height; `0`, `-0`, and `NaN` are falsy
/// in the source and leave the style unset.
pub fn shell_block_size(visible: bool, shell_height: f64) -> Option<String> {
    if visible || shell_height == 0.0 || shell_height.is_nan() {
        return None;
    }
    // JS stringifies Infinity in full; Rust's Display does not.
    if shell_height == f64::INFINITY {
        return Some("Infinitypx".to_string());
    }
    if shell_height == f64::NEG_INFINITY {
        return Some("-Infinitypx".to_string());
    }
    Some(format!("{shell_height}px"))
}

/// Whether the first-visible directive gets the mount handler. A
/// windowed row is mounted by the windowed-list observer instead, and
/// a visible row needs no handler.
pub fn first_visible_handler_active(windowed: bool, visible: bool) -> bool {
    !windowed && !visible
}

/// The row menu button's padding for the layout.
pub fn menu_button_padding(touch_layout: bool) -> u32 {
    if touch_layout {
        MENU_BUTTON_PADDING_TOUCH
    } else {
        MENU_BUTTON_PADDING
    }
}

/// What a row menu item runs. The caller owns the actual calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    AddToPlaylist,
    MoveVideoUp,
    MoveVideoDown,
    RemoveFromPlaylist,
}

/// One row menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub enabled: bool,
    pub action: MenuAction,
}

/// The playlist row menu items. Add to Playlist drops out entirely
/// while playlists are hidden; the move and remove items stay,
/// disabled when the video cannot move that way.
pub fn playlist_item_menu_items(
    hide_playlists: bool,
    can_move_video_up: bool,
    can_move_video_down: bool,
    can_remove_from_playlist: bool,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if !hide_playlists {
        items.push(MenuItem {
            label_key: "User Playlists.Add to Playlist",
            icon: ["fac", "playlist-add"],
            enabled: true,
            action: MenuAction::AddToPlaylist,
        });
    }
    items.push(MenuItem {
        label_key: "User Playlists.Move Video Up",
        icon: ["fas", "arrow-up"],
        enabled: can_move_video_up,
        action: MenuAction::MoveVideoUp,
    });
    items.push(MenuItem {
        label_key: "User Playlists.Move Video Down",
        icon: ["fas", "arrow-down"],
        enabled: can_move_video_down,
        action: MenuAction::MoveVideoDown,
    });
    items.push(MenuItem {
        label_key: "User Playlists.Remove from Playlist",
        icon: ["fas", "trash"],
        enabled: can_remove_from_playlist,
        action: MenuAction::RemoveFromPlaylist,
    });
    items
}

/// The row actions handed to the video's own menu, which leads with
/// them. They are handed over whether or not the edge menu button
/// shows, so the button, right-click, and long-press all open the
/// same full menu; off a user playlist's watch rows there are none,
/// and the menu is the video's alone.
pub fn row_menu_items(row_menu: bool, items: &[MenuItem]) -> Vec<MenuItem> {
    if row_menu {
        items.to_vec()
    } else {
        Vec::new()
    }
}

/// The drag payload identity the row builds once from its props.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoData<'a> {
    pub video_id: &'a str,
    pub playlist_item_id: Option<&'a str>,
}

/// Row visibility plus the one-shot watcher on `initialVisibleState`.
/// A row that starts visible never watches; a hidden row follows the
/// first change of the prop, then stops watching. Mounting through
/// first-visible also stops the watcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibilityState {
    pub visible: bool,
    pub watching_initial_state: bool,
}

impl VisibilityState {
    /// The state a row mounts with.
    pub fn new(initial_visible_state: bool) -> Self {
        VisibilityState {
            visible: initial_visible_state,
            watching_initial_state: !initial_visible_state,
        }
    }

    /// The `initialVisibleState` watcher firing. Without a watcher
    /// (the row started visible, or already followed one change, or
    /// mounted on its own) the change is ignored.
    pub fn on_initial_visible_state_change(&mut self, new_value: bool) {
        if self.watching_initial_state {
            self.visible = new_value;
            self.watching_initial_state = false;
        }
    }

    /// Mounting through first-visible. Already-visible rows return
    /// early in the source, reported here as `false`.
    pub fn on_first_visible(&mut self) -> bool {
        if self.visible {
            return false;
        }
        self.visible = true;
        self.watching_initial_state = false;
        true
    }

    /// A windowed row released back to its shell. The watcher is not
    /// rearmed.
    pub fn on_windowed_unmount(&mut self) {
        self.visible = false;
    }
}

/// Whether a mounting row sits above the viewport, so growing it
/// would push the visible rows down. The source only measures when
/// the scroller has no native scroll anchoring; `bounds` is `None`
/// then, and a row whose bottom edge touches the scroller's top
/// counts as above.
pub fn above_viewport(bounds: Option<(f64, f64)>) -> bool {
    bounds.is_some_and(|(bottom, scroller_top)| bottom <= scroller_top)
}

/// The scroll offset a mount batch starts from. The browser rounds
/// the offset to whole device pixels, so a previous adjustment's
/// exact offset wins while it is within a pixel of the current one.
pub fn batch_scroll_top(previous_adjusted: Option<f64>, current: f64) -> f64 {
    match previous_adjusted {
        Some(previous) if (previous - current).abs() < 1.0 => previous,
        _ => current,
    }
}

/// Rows that mount together share one scroll adjustment from the
/// offset before any of them grew or shrank.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountBatch {
    pub scroll_top: f64,
    pub growth: f64,
    pub pending: usize,
}

/// What finishing one row of a mount batch decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BatchOutcome {
    /// Other rows of the batch have not measured yet.
    Pending,
    /// The batch is done; restore this scroll offset, if the rows
    /// grew or shrank at all.
    Finished { restore_scroll_top: Option<f64> },
}

impl MountBatch {
    /// A batch starting at `scroll_top` with no rows yet.
    pub fn new(scroll_top: f64) -> Self {
        MountBatch {
            scroll_top,
            growth: 0.0,
            pending: 0,
        }
    }

    /// One more row joins the batch before it mounts.
    pub fn join(&mut self) {
        self.pending += 1;
    }

    /// One row measured its height change after mounting. The last
    /// row finishes the batch: a nonzero total growth (a `NaN`
    /// growth counts, as `NaN !== 0` in the source) restores the
    /// starting offset plus the growth.
    pub fn finish_row(&mut self, height_change: f64) -> BatchOutcome {
        self.growth += height_change;
        self.pending = self.pending.saturating_sub(1);
        if self.pending > 0 {
            return BatchOutcome::Pending;
        }
        let restore_scroll_top = if self.growth != 0.0 {
            Some(self.scroll_top + self.growth)
        } else {
            None
        };
        BatchOutcome::Finished { restore_scroll_top }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_and_defaults() {
        assert_eq!(EMITS.len(), 6);
        assert_eq!(EMITS[0], "move-video-down");
        assert_eq!(EMITS[5], "remove-from-playlist");
        assert_eq!(DEFAULT_PLAYLIST_SORT_ORDER, "");
        assert_eq!(DEFAULT_DOWNLOAD_ID, "");
        assert_eq!(
            [
                DEFAULT_INITIAL_VISIBLE_STATE,
                DEFAULT_ALWAYS_SHOW_ADD_TO_PLAYLIST_BUTTON,
                DEFAULT_IS_VIDEO_DRAGGING,
                DEFAULT_IS_CURRENT_VIDEO,
                DEFAULT_NESTED_SCROLLER
            ],
            [false; 5]
        );
        assert_eq!([DEFAULT_QUICK_BOOKMARK_BUTTON_ENABLED], [true]);
        assert_eq!(THUMBNAIL_WIDTH_FRACTION, 0.6);
    }

    #[test]
    fn download_marker_needs_an_id_and_a_matching_available_file() {
        let files = [
            DownloadFile {
                video_id: "other",
                available: Some(true),
            },
            DownloadFile {
                video_id: "video",
                available: None,
            },
        ];
        assert!(download_available("dl", Some(&files), "video"));
        assert!(!download_available("", Some(&files), "video"));
        assert!(!download_available("dl", None, "video"));
        assert!(!download_available("dl", Some(&[]), "video"));
        assert!(!download_available("dl", Some(&files), "missing"));
    }

    #[test]
    fn only_an_explicit_false_hides_the_download_marker() {
        let unavailable = [DownloadFile {
            video_id: "video",
            available: Some(false),
        }];
        assert!(!download_available("dl", Some(&unavailable), "video"));
        let mixed = [
            DownloadFile {
                video_id: "video",
                available: Some(false),
            },
            DownloadFile {
                video_id: "video",
                available: Some(true),
            },
        ];
        assert!(download_available("dl", Some(&mixed), "video"));
    }

    #[test]
    fn row_menu_only_on_watch_playlist_rows_of_user_playlists() {
        assert!(in_user_playlist(Some("user")));
        assert!(!in_user_playlist(Some("channel")));
        assert!(!in_user_playlist(None));
        assert!(playlist_row_menu(Some("user"), "watchPlaylistItem"));
        assert!(!playlist_row_menu(Some("user"), "playlist"));
        assert!(!playlist_row_menu(None, "watchPlaylistItem"));
    }

    #[test]
    fn one_edge_button_on_user_and_youtube_watch_playlist_rows() {
        // User playlist: edge button only, row actions lead the menu.
        let user = playlist_menu_decision(Some("user"), "watchPlaylistItem", true, true);
        assert!(user.show_edge_menu_button);
        assert!(!user.show_card_menu_button);
        assert!(user.row_actions_first);
        assert!(user.exclude_row_actions_from_mobile_sheet);

        // YouTube playlist (empty type): the edge button shows too,
        // opening the video menu alone, with no row actions.
        let youtube = playlist_menu_decision(Some(""), "watchPlaylistItem", true, true);
        assert!(youtube.show_edge_menu_button);
        assert!(!youtube.show_card_menu_button);
        assert!(!youtube.row_actions_first);
        assert!(!youtube.exclude_row_actions_from_mobile_sheet);
        assert_eq!(
            playlist_menu_decision(None, "watchPlaylistItem", true, true),
            youtube
        );
    }

    #[test]
    fn button_setting_off_keeps_the_full_context_menu() {
        // No edge button, and the card button stays suppressed on the
        // watch row, but the row actions still lead the video menu
        // that right-click and long-press open.
        let off = playlist_menu_decision(Some("user"), "watchPlaylistItem", false, true);
        assert!(!off.show_edge_menu_button);
        assert!(!off.show_card_menu_button);
        assert!(off.row_actions_first);

        // Off the watch playlist there is no edge button and the
        // card's own button follows its setting.
        let elsewhere = playlist_menu_decision(Some("user"), "playlist", true, true);
        assert!(!elsewhere.show_edge_menu_button);
        assert!(elsewhere.show_card_menu_button);
        assert!(!elsewhere.row_actions_first);
        assert!(
            !playlist_menu_decision(Some("user"), "playlist", true, false).show_card_menu_button
        );
    }

    #[test]
    fn draggable_needs_custom_sort_and_a_way_to_move() {
        assert!(can_become_draggable(Some("user"), Some(true), true, false));
        assert!(can_become_draggable(Some("user"), Some(true), false, true));
        assert!(!can_become_draggable(
            Some("user"),
            Some(true),
            false,
            false
        ));
        assert!(!can_become_draggable(Some("user"), Some(false), true, true));
        // The `null` default is falsy, like an explicit false.
        assert!(!can_become_draggable(Some("user"), None, true, true));
        assert!(!can_become_draggable(None, Some(true), true, true));
    }

    #[test]
    fn child_and_index_icon_choice() {
        assert_eq!(child_component(true), "FtListFeedItem");
        assert_eq!(child_component(false), "FtListVideo");
        assert_eq!(index_icon(true, true), Some(["fas", "play"]));
        assert_eq!(index_icon(true, false), Some(["fas", "play"]));
        assert_eq!(index_icon(false, true), Some(["fas", "bars"]));
        assert_eq!(index_icon(false, false), None);
    }

    #[test]
    fn index_area_attrs_only_while_draggable() {
        let draggable = index_area_attrs(true);
        assert_eq!(draggable.role, Some("button"));
        assert_eq!(draggable.tabindex, Some(0));
        assert_eq!(draggable.aria_label_key, Some(REORDER_HINT_KEY));
        assert_eq!(draggable.aria_keyshortcuts, Some(REORDER_KEYSHORTCUTS));
        assert_eq!(
            index_area_attrs(false),
            IndexAreaAttrs {
                role: None,
                tabindex: None,
                aria_label_key: None,
                aria_keyshortcuts: None,
            }
        );
    }

    #[test]
    fn shell_style_keeps_js_falsiness() {
        assert_eq!(shell_block_size(false, 120.0).as_deref(), Some("120px"));
        assert_eq!(shell_block_size(false, 120.5).as_deref(), Some("120.5px"));
        assert_eq!(shell_block_size(true, 120.0), None);
        assert_eq!(shell_block_size(false, 0.0), None);
        assert_eq!(shell_block_size(false, -0.0), None);
        assert_eq!(shell_block_size(false, f64::NAN), None);
        assert_eq!(
            shell_block_size(false, f64::INFINITY).as_deref(),
            Some("Infinitypx")
        );
        assert!(placeholder_class(false));
        assert!(!placeholder_class(true));
        assert_eq!(drag_item_attr(true), Some(""));
        assert_eq!(drag_item_attr(false), None);
    }

    #[test]
    fn first_visible_handler_and_menu_padding() {
        assert!(first_visible_handler_active(false, false));
        assert!(!first_visible_handler_active(true, false));
        assert!(!first_visible_handler_active(false, true));
        assert!(!first_visible_handler_active(true, true));
        assert_eq!(menu_button_padding(true), 15);
        assert_eq!(menu_button_padding(false), 6);
    }

    #[test]
    fn menu_items_drop_add_to_playlist_while_playlists_are_hidden() {
        let items = playlist_item_menu_items(false, true, false, true);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].action, MenuAction::AddToPlaylist);
        assert_eq!(items[0].icon, ["fac", "playlist-add"]);
        assert!(items[0].enabled);
        assert!(items[1].enabled);
        assert!(!items[2].enabled);
        assert!(items[3].enabled);

        let hidden = playlist_item_menu_items(true, false, false, false);
        assert_eq!(hidden.len(), 3);
        assert_eq!(hidden[0].action, MenuAction::MoveVideoUp);
        assert!(hidden.iter().all(|item| !item.enabled));
    }

    #[test]
    fn row_actions_lead_the_video_menu_with_or_without_the_button() {
        let items = playlist_item_menu_items(false, true, true, true);
        // Handed over unconditionally on a user playlist watch row:
        // the edge button and the context menu open the same menu.
        assert_eq!(row_menu_items(true, &items), items);
        assert_eq!(items[0].action, MenuAction::AddToPlaylist);
        // YouTube playlist rows and other appearances have none.
        assert!(row_menu_items(false, &items).is_empty());
    }

    #[test]
    fn visibility_watcher_fires_once() {
        let mut row = VisibilityState::new(false);
        assert!(!row.visible);
        row.on_initial_visible_state_change(true);
        assert!(row.visible);
        // The watcher stopped itself; later changes are ignored.
        row.on_initial_visible_state_change(false);
        assert!(row.visible);

        let mut started_visible = VisibilityState::new(true);
        started_visible.on_initial_visible_state_change(false);
        assert!(started_visible.visible);
    }

    #[test]
    fn first_visible_mounts_once_and_stops_the_watcher() {
        let mut row = VisibilityState::new(false);
        assert!(row.on_first_visible());
        assert!(row.visible);
        assert!(!row.watching_initial_state);
        assert!(!row.on_first_visible());
        row.on_windowed_unmount();
        assert!(!row.visible);
        // Unmounting does not rearm the watcher.
        row.on_initial_visible_state_change(true);
        assert!(!row.visible);
    }

    #[test]
    fn above_viewport_needs_measured_bounds() {
        assert!(above_viewport(Some((100.0, 100.0))));
        assert!(above_viewport(Some((99.5, 100.0))));
        assert!(!above_viewport(Some((100.5, 100.0))));
        assert!(!above_viewport(None));
        assert!(!above_viewport(Some((f64::NAN, 100.0))));
    }

    #[test]
    fn batch_starts_from_the_exact_previous_offset_within_a_pixel() {
        assert_eq!(batch_scroll_top(Some(500.4), 500.0), 500.4);
        assert_eq!(batch_scroll_top(Some(499.6), 500.0), 499.6);
        // Exactly a pixel away is not `< 1`, so the rounded offset wins.
        assert_eq!(batch_scroll_top(Some(501.0), 500.0), 500.0);
        assert_eq!(batch_scroll_top(Some(600.0), 500.0), 500.0);
        assert_eq!(batch_scroll_top(None, 500.0), 500.0);
        assert_eq!(batch_scroll_top(Some(f64::NAN), 500.0), 500.0);
    }

    #[test]
    fn mount_batch_adjusts_once_for_all_rows() {
        let mut batch = MountBatch::new(500.0);
        batch.join();
        batch.join();
        assert_eq!(batch.finish_row(30.0), BatchOutcome::Pending);
        assert_eq!(
            batch.finish_row(-10.0),
            BatchOutcome::Finished {
                restore_scroll_top: Some(520.0)
            }
        );
    }

    #[test]
    fn mount_batch_without_growth_restores_nothing() {
        let mut batch = MountBatch::new(500.0);
        batch.join();
        batch.join();
        assert_eq!(batch.finish_row(25.0), BatchOutcome::Pending);
        assert_eq!(
            batch.finish_row(-25.0),
            BatchOutcome::Finished {
                restore_scroll_top: None
            }
        );
    }

    #[test]
    fn mount_batch_nan_growth_still_restores() {
        // `NaN !== 0` in the source, so the restore still runs.
        let mut batch = MountBatch::new(500.0);
        batch.join();
        match batch.finish_row(f64::NAN) {
            BatchOutcome::Finished {
                restore_scroll_top: Some(offset),
            } => assert!(offset.is_nan()),
            other => panic!("expected a restore, got {other:?}"),
        }
    }
}
