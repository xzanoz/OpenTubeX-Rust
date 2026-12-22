//! The list and open logic of `WatchedCommentsPrompt.vue`
//! (`src/renderer/components/Settings/General/WatchedCommentsPrompt.vue`),
//! the settings prompt listing comment threads the user watches
//! for replies, with its scoped stylesheet geometry.
//!
//! Caller boundary: Vue rendering, loading and unwatching the
//! threads, the store, routing and opening paths, relative-time
//! and date formatting, thumbnails, and i18n labels stay with
//! the caller. Preserved quirks: threads list by when they were
//! posted, newest first, not by activity; the empty message
//! shows only once loading finished; a post thread shows an icon
//! where a video thread shows its thumbnail; Ctrl or Cmd clicks
//! open in a new tab or window here rather than through the
//! app's link shortcuts, so they close the settings window like
//! plain clicks, while middle clicks go through those shortcuts
//! and leave the list open; and a new window or a background tab
//! leaves this window's settings open.

/// Gap between rows in the list.
pub const LIST_GAP_PX: f64 = 4.0;
/// Row entry padding and the gap between thumbnail and text.
pub const ENTRY_PADDING_PX: f64 = 10.0;
pub const ENTRY_GAP_PX: f64 = 12.0;
/// Entry line height.
pub const ENTRY_LINE_HEIGHT: f64 = 1.4;
/// Focus outline width, drawn inside the entry.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
/// Thumbnail inline size; its block size follows the 16/9 ratio.
pub const THUMBNAIL_INLINE_PX: f64 = 112.0;
/// Post icon font size, in em, and its opacity.
pub const POST_ICON_FONT_EM: f64 = 1.5;
pub const POST_ICON_OPACITY: f64 = 0.7;
/// Blur radius on blurred thumbnails.
pub const THUMBNAIL_BLUR_PX: f64 = 20.0;
/// Gap between the text lines.
pub const TEXT_GAP_PX: f64 = 2.0;
/// Comment body lines shown before clamping.
pub const BODY_LINE_CLAMP: u32 = 2;
/// Video title font size and posted-time font size.
pub const VIDEO_TITLE_FONT_PX: f64 = 14.0;
pub const TIME_FONT_PX: f64 = 12.0;
/// Stop-watching button size, its offsets, and font size.
pub const STOP_BUTTON_PX: f64 = 36.0;
pub const STOP_BUTTON_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const STOP_BUTTON_MARGIN_INLINE_END_PX: f64 = 4.0;
pub const STOP_BUTTON_FONT_PX: f64 = 16.0;
/// Share of the current color mixed into the stop button's
/// hover and focus background.
pub const STOP_BUTTON_HOVER_MIX: f64 = 0.12;

/// What the prompt body shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    List,
    Empty,
    Loading,
}

/// The body for a thread count and load state: the list when
/// threads exist, the empty message only once loaded.
pub fn body(thread_count: usize, loaded: bool) -> Body {
    if thread_count > 0 {
        Body::List
    } else if loaded {
        Body::Empty
    } else {
        Body::Loading
    }
}

/// Thread order: by posted time, newest first, stable for ties.
/// Returns indices into the caller's list.
pub fn sorted_thread_indices(posted_at: &[i64]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..posted_at.len()).collect();
    indices.sort_by_key(|&index| std::cmp::Reverse(posted_at[index]));
    indices
}

/// A row's list key: video, thread, and channel ids joined.
pub fn row_key(video_id: &str, thread_id: &str, channel_id: &str) -> String {
    format!("{video_id}/{thread_id}/{channel_id}")
}

/// Whether thumbnails show: any preference but hidden.
pub fn show_thumbnails(thumbnail_preference: &str) -> bool {
    thumbnail_preference != "hidden"
}

/// What a row's thumbnail slot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thumbnail {
    Hidden,
    PostIcon,
    Image,
}

/// The thumbnail slot: nothing when thumbnails are hidden, the
/// post icon for a post thread, the video thumbnail otherwise.
pub fn thumbnail(show: bool, is_post: bool) -> Thumbnail {
    if !show {
        Thumbnail::Hidden
    } else if is_post {
        Thumbnail::PostIcon
    } else {
        Thumbnail::Image
    }
}

/// The thumbnail's block size from its 16/9 ratio.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * 9.0 / 16.0
}

/// Whether the author's handle shows: another author's, when the
/// thread names one.
pub fn show_handle(is_own: bool, handle: Option<&str>) -> bool {
    !is_own && handle.is_some_and(|handle| !handle.is_empty())
}

/// The comment body shown: its text, or the caller's label for
/// the user's own comment when it has none.
pub fn body_text<'a>(text: &'a str, own_comment_label: &'a str) -> &'a str {
    if text.is_empty() {
        own_comment_label
    } else {
        text
    }
}

/// Whether rows render as router links: the desktop app, which
/// opens middle clicks in background tabs. Elsewhere they are
/// plain buttons.
pub fn opens_tabs(is_electron: bool) -> bool {
    is_electron
}

/// How a row click opens its thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenDecision {
    pub do_create_new_window: bool,
    pub do_create_new_tab: bool,
    pub make_active: bool,
    /// Close this prompt and hide the settings window.
    pub close_settings: bool,
}

/// The open decision for a click. Ctrl, or Cmd on macOS, without
/// Alt opens elsewhere in the desktop app: Shift makes it a new
/// window, otherwise a new tab, in the background when the
/// caller prefers. A new window or a background tab leaves the
/// settings open.
pub fn open_decision(
    opens_tabs: bool,
    is_macos: bool,
    meta_key: bool,
    ctrl_key: bool,
    alt_key: bool,
    shift_key: bool,
    open_new_tabs_in_background: bool,
) -> OpenDecision {
    let ctrl_or_cmd = if is_macos { meta_key } else { ctrl_key };
    let opens_elsewhere = opens_tabs && ctrl_or_cmd && !alt_key;
    let do_create_new_window = opens_elsewhere && shift_key;
    let do_create_new_tab = opens_elsewhere && !shift_key;
    let make_active = !do_create_new_tab || !open_new_tabs_in_background;
    OpenDecision {
        do_create_new_window,
        do_create_new_tab,
        make_active,
        close_settings: !do_create_new_window && make_active,
    }
}

/// The tab title a row carries: its video title when it has one.
pub fn tab_title(opens_tabs: bool, video_title: Option<&str>) -> Option<&str> {
    if opens_tabs {
        video_title.filter(|title| !title.is_empty())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_waits_for_loading_before_empty() {
        assert_eq!(body(2, false), Body::List);
        assert_eq!(body(0, true), Body::Empty);
        assert_eq!(body(0, false), Body::Loading);
    }

    #[test]
    fn threads_sort_newest_first_stably() {
        assert_eq!(sorted_thread_indices(&[10, 30, 30, 20]), vec![1, 2, 3, 0]);
        assert_eq!(row_key("v", "t", "c"), "v/t/c");
    }

    #[test]
    fn thumbnail_slot_and_geometry() {
        assert!(show_thumbnails("medium"));
        assert!(!show_thumbnails("hidden"));
        assert_eq!(thumbnail(false, true), Thumbnail::Hidden);
        assert_eq!(thumbnail(true, true), Thumbnail::PostIcon);
        assert_eq!(thumbnail(true, false), Thumbnail::Image);
        assert_eq!(thumbnail_block_px(THUMBNAIL_INLINE_PX), 63.0);
    }

    #[test]
    fn handle_and_body_fallbacks() {
        assert!(show_handle(false, Some("@a")));
        assert!(!show_handle(true, Some("@a")));
        assert!(!show_handle(false, Some("")));
        assert!(!show_handle(false, None));
        assert_eq!(body_text("", "Your Comment"), "Your Comment");
        assert_eq!(body_text("hi", "Your Comment"), "hi");
        assert!(opens_tabs(true));
        assert!(!opens_tabs(false));
        assert_eq!(tab_title(true, Some("Title")), Some("Title"));
        assert_eq!(tab_title(true, Some("")), None);
        assert_eq!(tab_title(false, Some("Title")), None);
    }

    #[test]
    fn plain_and_alt_clicks_close_settings() {
        let plain = open_decision(true, false, false, false, false, false, false);
        assert_eq!(
            plain,
            OpenDecision {
                do_create_new_window: false,
                do_create_new_tab: false,
                make_active: true,
                close_settings: true,
            }
        );
        let alt = open_decision(true, false, false, true, true, false, false);
        assert_eq!(alt, plain);
        let web = open_decision(false, false, false, true, false, false, false);
        assert_eq!(web, plain);
    }

    #[test]
    fn ctrl_click_opens_tab_or_window() {
        let tab = open_decision(true, false, false, true, false, false, false);
        assert!(tab.do_create_new_tab && tab.make_active && tab.close_settings);
        let background = open_decision(true, false, false, true, false, false, true);
        assert!(background.do_create_new_tab && !background.make_active);
        assert!(!background.close_settings);
        let window = open_decision(true, false, false, true, false, true, false);
        assert!(window.do_create_new_window && !window.do_create_new_tab);
        assert!(window.make_active && !window.close_settings);
    }

    #[test]
    fn macos_uses_cmd_not_ctrl() {
        let cmd = open_decision(true, true, true, false, false, false, false);
        assert!(cmd.do_create_new_tab);
        let ctrl = open_decision(true, true, false, true, false, false, false);
        assert!(!ctrl.do_create_new_tab && ctrl.close_settings);
    }
}
