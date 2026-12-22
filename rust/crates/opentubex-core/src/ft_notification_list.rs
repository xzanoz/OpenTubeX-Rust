//! Port of the pure logic in
//! `src/renderer/components/FtNotificationCenter/FtNotificationList.vue`:
//! watched-video ids, history progress display, the swipe-to-dismiss
//! gesture math, and click/auxclick routing.
//!
//! Caller boundary: Vue, pointer capture, transitions, the store, and
//! opening paths stay with the caller. It feeds pointer coordinates,
//! timestamps, and modifier keys in and acts on the decisions returned.
//! The view-notification path list is passed in, as it lives outside this
//! component.

/// Flicks dismiss by the speed over this many milliseconds before release.
pub const FLICK_WINDOW_MS: f64 = 100.0;

/// `entry.path.match(/^\/watch\/([\w-]{11})$/)`: exactly eleven word
/// characters or hyphens after `/watch/`, nothing else.
pub fn watched_video_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix("/watch/")?;
    if id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Some(id)
    } else {
        None
    }
}

/// The kind of a notification entry, for history lookup and hover preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Video,
    Short,
    FeedItem,
    Other,
}

/// Which history id an entry resolves through: feed items through their
/// external-media id, videos and shorts through the watched-video id in
/// their path, everything else none. The caller supplies the external id
/// (from the entry's query URL) and the path.
pub fn history_id<'a>(
    kind: NotificationKind,
    path: &'a str,
    external_media_id: Option<&'a str>,
) -> Option<&'a str> {
    match kind {
        NotificationKind::FeedItem => external_media_id,
        NotificationKind::Video | NotificationKind::Short => watched_video_id(path),
        NotificationKind::Other => None,
    }
}

/// How far the opened video was watched, 0 without a history id or entry;
/// the caller passes the stored progress when both exist.
pub fn entry_progress(has_history_id: bool, stored_progress: Option<f64>) -> f64 {
    if has_history_id {
        stored_progress.unwrap_or(0.0)
    } else {
        0.0
    }
}

/// The embedded progress ring shows only past the start, at percent scale.
pub fn progress_percent(progress: f64) -> Option<f64> {
    if progress > 0.0 {
        Some(progress * 100.0)
    } else {
        None
    }
}

/// `8 * uiRoundness / 100`.
pub fn progress_corner_radius(ui_roundness: f64) -> f64 {
    8.0 * ui_roundness / 100.0
}

/// Thumbnails show when the entry has one and the preference is not
/// `hidden`.
pub fn show_thumbnail(has_thumbnail: bool, thumbnail_preference: &str) -> bool {
    has_thumbnail && thumbnail_preference != "hidden"
}

/// Hover preview only starts for videos and shorts with a watched id.
pub fn preview_video_id(kind: NotificationKind, path: &str) -> Option<&str> {
    match kind {
        NotificationKind::Video | NotificationKind::Short => watched_video_id(path),
        NotificationKind::FeedItem | NotificationKind::Other => None,
    }
}

/// The desktop app opens middle clicks on internal links in background
/// tabs. Entries that lead to a view of the app have no page to open.
pub fn opens_tab(is_electron: bool, path: &str, view_paths: &[&str]) -> bool {
    is_electron && !view_paths.contains(&path)
}

/// The row action button: mark-read while unread, clear once read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryAction {
    MarkRead,
    Clear,
}

pub fn entry_action(read: bool) -> EntryAction {
    if read {
        EntryAction::Clear
    } else {
        EntryAction::MarkRead
    }
}

impl EntryAction {
    pub fn label_key(self) -> &'static str {
        match self {
            EntryAction::MarkRead => "Notification Center.Mark as Read",
            EntryAction::Clear => "Notification Center.Clear",
        }
    }

    pub fn icon(self) -> [&'static str; 2] {
        match self {
            EntryAction::MarkRead => ["fas", "check"],
            EntryAction::Clear => ["fas", "xmark"],
        }
    }
}

/// `placeSwipedRow` opacity: fades with distance, never below 0.2. A zero
/// width follows the original's division (`Infinity`/`NaN` through
/// `Math.max`, which propagates `NaN`).
pub fn swipe_opacity(offset: f64, width: f64) -> f64 {
    let opacity = 1.0 - offset.abs() / width;
    if opacity.is_nan() {
        f64::NAN
    } else {
        opacity.max(0.2)
    }
}

/// A swipe starts only for the primary pointer, and never for the mouse.
/// Some Android input reports no pointer type, so only the mouse is left
/// out; `None` mirrors that missing type.
pub fn swipe_can_start(pointer_type: Option<&str>, is_primary: bool) -> bool {
    pointer_type != Some("mouse") && is_primary
}

/// What a pointer move does to an unlocked swipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeMove {
    /// Vertical movement keeps scrolling the list; the swipe is dropped.
    Cancelled,
    /// Below the lock threshold; nothing moves yet.
    Waiting,
    /// The swipe locks horizontally and the row follows.
    Locked,
}

pub fn swipe_move(locked: bool, offset_x: f64, offset_y: f64) -> SwipeMove {
    if locked {
        return SwipeMove::Locked;
    }
    let vertical = offset_y.abs();
    if vertical > 10.0 && vertical >= offset_x.abs() {
        SwipeMove::Cancelled
    } else if offset_x.abs() < 10.0 {
        SwipeMove::Waiting
    } else {
        SwipeMove::Locked
    }
}

/// One timestamped swipe offset sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwipeSample {
    pub time: f64,
    pub offset: f64,
}

/// Samples older than the flick window are dropped before the new one is
/// pushed; a sample exactly one window old is kept.
pub fn prune_samples(samples: &[SwipeSample], now: f64) -> Vec<SwipeSample> {
    samples
        .iter()
        .copied()
        .filter(|sample| now - sample.time <= FLICK_WINDOW_MS)
        .collect()
}

/// Release velocity from the oldest sample still inside the flick window.
/// A finger held still before release is no longer flicking: with no such
/// sample the velocity is 0, and the divisor never drops below 1ms.
pub fn swipe_velocity(samples: &[SwipeSample], now: f64, offset: f64) -> f64 {
    match samples
        .iter()
        .find(|sample| now - sample.time <= FLICK_WINDOW_MS)
    {
        Some(start) => (offset - start.offset) / (now - start.time).max(1.0),
        None => 0.0,
    }
}

/// Whether releasing dismisses the row: past 35% of its width, or a flick
/// (over 24px, faster than 0.3px/ms, in the offset's direction).
pub fn swipe_dismisses(offset: f64, width: f64, velocity: f64) -> bool {
    let flicked =
        offset.abs() > 24.0 && velocity.abs() > 0.3 && velocity.signum() == offset.signum();
    offset.abs() > width * 0.35 || flicked
}

/// `--dismiss-direction`: `Math.sign(offset)`, so 0 stays 0.
pub fn dismiss_direction(offset: f64) -> f64 {
    if offset == 0.0 || offset.is_nan() {
        offset
    } else {
        offset.signum()
    }
}

/// The released finger can still click the entry under it, so the row
/// drops its next click. Keyboard and assistive activations have no click
/// count (`detail === 0`) and pass through.
pub fn suppress_swipe_click(click_detail: i64) -> bool {
    click_detail != 0
}

/// What a click on an entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryClick {
    /// Plain open in place.
    Open,
    /// Ctrl/Cmd click opens a new tab or window.
    OpenInTab {
        background: bool,
        new_window: bool,
        hide_settings_window: bool,
    },
}

/// Ctrl or Cmd clicks open in a new tab, like the app's link shortcuts:
/// Cmd on macOS, Ctrl elsewhere, never with Alt. Shift makes a new window
/// in the foreground; otherwise the background setting decides, and a
/// foreground tab hides the settings window like a plain click.
pub fn entry_click(
    opens_tab: bool,
    is_macos: bool,
    ctrl_key: bool,
    meta_key: bool,
    alt_key: bool,
    shift_key: bool,
    open_new_tabs_in_background: bool,
) -> EntryClick {
    let ctrl_or_cmd = if is_macos { meta_key } else { ctrl_key };
    if opens_tab && ctrl_or_cmd && !alt_key {
        let background = !shift_key && open_new_tabs_in_background;
        EntryClick::OpenInTab {
            background,
            new_window: shift_key,
            hide_settings_window: !shift_key && !background,
        }
    } else {
        EntryClick::Open
    }
}

/// Middle clicks (`button === 1`) on tab-opening entries open in a
/// background tab.
pub fn aux_click_opens_background_tab(opens_tab: bool, button: i64) -> bool {
    opens_tab && button == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_ids_are_exact() {
        assert_eq!(watched_video_id("/watch/dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
        assert_eq!(watched_video_id("/watch/a_b-c123456"), Some("a_b-c123456"));
        assert_eq!(watched_video_id("/watch/short"), None);
        assert_eq!(watched_video_id("/watch/dQw4w9WgXcQQ"), None);
        assert_eq!(watched_video_id("/watch/dQw4w9WgXc!"), None);
        assert_eq!(watched_video_id("/channel/dQw4w9WgXcQ"), None);
        assert_eq!(watched_video_id(""), None);
    }

    #[test]
    fn history_ids_by_kind() {
        let path = "/watch/dQw4w9WgXcQ";
        assert_eq!(
            history_id(NotificationKind::Video, path, None),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            history_id(NotificationKind::Short, path, None),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            history_id(NotificationKind::FeedItem, path, Some("ext-1")),
            Some("ext-1")
        );
        assert_eq!(history_id(NotificationKind::FeedItem, path, None), None);
        assert_eq!(
            history_id(NotificationKind::Other, path, Some("ext-1")),
            None
        );
        assert_eq!(preview_video_id(NotificationKind::FeedItem, path), None);
        assert_eq!(
            preview_video_id(NotificationKind::Short, path),
            Some("dQw4w9WgXcQ")
        );
    }

    #[test]
    fn progress_display() {
        assert_eq!(entry_progress(true, Some(0.5)), 0.5);
        assert_eq!(entry_progress(true, None), 0.0);
        assert_eq!(entry_progress(false, Some(0.5)), 0.0);
        assert_eq!(progress_percent(0.5), Some(50.0));
        assert_eq!(progress_percent(0.0), None);
        assert_eq!(progress_percent(-0.1), None);
        assert_eq!(progress_corner_radius(100.0), 8.0);
        assert_eq!(progress_corner_radius(50.0), 4.0);
        assert!(show_thumbnail(true, "default"));
        assert!(!show_thumbnail(true, "hidden"));
        assert!(!show_thumbnail(false, "default"));
    }

    #[test]
    fn tab_opening_and_actions() {
        let views = ["/downloads", "/settings"];
        assert!(opens_tab(true, "/watch/dQw4w9WgXcQ", &views));
        assert!(!opens_tab(true, "/downloads", &views));
        assert!(!opens_tab(false, "/watch/dQw4w9WgXcQ", &views));
        assert_eq!(entry_action(false), EntryAction::MarkRead);
        assert_eq!(entry_action(true), EntryAction::Clear);
        assert_eq!(EntryAction::MarkRead.icon(), ["fas", "check"]);
        assert_eq!(EntryAction::Clear.label_key(), "Notification Center.Clear");
    }

    #[test]
    fn swipe_start_and_lock() {
        assert!(swipe_can_start(Some("touch"), true));
        assert!(swipe_can_start(Some("pen"), true));
        assert!(swipe_can_start(None, true));
        assert!(!swipe_can_start(Some("mouse"), true));
        assert!(!swipe_can_start(Some("touch"), false));
        assert_eq!(swipe_move(false, 5.0, 20.0), SwipeMove::Cancelled);
        assert_eq!(swipe_move(false, 20.0, 20.0), SwipeMove::Cancelled);
        assert_eq!(swipe_move(false, 5.0, 5.0), SwipeMove::Waiting);
        assert_eq!(swipe_move(false, 10.0, 5.0), SwipeMove::Locked);
        assert_eq!(swipe_move(true, 0.0, 50.0), SwipeMove::Locked);
        assert_eq!(swipe_opacity(0.0, 200.0), 1.0);
        assert_eq!(swipe_opacity(100.0, 200.0), 0.5);
        assert_eq!(swipe_opacity(400.0, 200.0), 0.2);
        assert!(swipe_opacity(0.0, 0.0).is_nan());
    }

    #[test]
    fn flick_velocity_and_dismissal() {
        let samples = [
            SwipeSample {
                time: 0.0,
                offset: 0.0,
            },
            SwipeSample {
                time: 50.0,
                offset: 10.0,
            },
            SwipeSample {
                time: 90.0,
                offset: 30.0,
            },
        ];
        assert_eq!(prune_samples(&samples, 100.0).len(), 3);
        assert_eq!(prune_samples(&samples, 101.0).len(), 2);
        // Oldest in-window sample drives the velocity.
        assert_eq!(swipe_velocity(&samples, 100.0, 40.0), 0.4);
        // Held still past the window: no flick.
        assert_eq!(swipe_velocity(&samples, 500.0, 40.0), 0.0);
        assert!(swipe_dismisses(80.0, 200.0, 0.0));
        assert!(!swipe_dismisses(70.0, 200.0, 0.0));
        assert!(swipe_dismisses(30.0, 200.0, 0.31));
        assert!(!swipe_dismisses(24.0, 200.0, 1.0));
        assert!(!swipe_dismisses(30.0, 200.0, -0.31));
        assert_eq!(dismiss_direction(-5.0), -1.0);
        assert_eq!(dismiss_direction(0.0), 0.0);
        assert!(suppress_swipe_click(1));
        assert!(!suppress_swipe_click(0));
    }

    #[test]
    fn click_routing() {
        // Plain click.
        assert_eq!(
            entry_click(true, false, false, false, false, false, true),
            EntryClick::Open
        );
        // Ctrl click, background setting on.
        assert_eq!(
            entry_click(true, false, true, false, false, false, true),
            EntryClick::OpenInTab {
                background: true,
                new_window: false,
                hide_settings_window: false
            }
        );
        // Ctrl click, foreground: settings window hides.
        assert_eq!(
            entry_click(true, false, true, false, false, false, false),
            EntryClick::OpenInTab {
                background: false,
                new_window: false,
                hide_settings_window: true
            }
        );
        // Shift makes a foreground window and leaves settings open.
        assert_eq!(
            entry_click(true, false, true, false, false, true, true),
            EntryClick::OpenInTab {
                background: false,
                new_window: true,
                hide_settings_window: false
            }
        );
        // macOS uses Cmd, not Ctrl; Alt cancels the shortcut.
        assert_eq!(
            entry_click(true, true, true, false, false, false, true),
            EntryClick::Open
        );
        assert_eq!(
            entry_click(true, false, true, false, true, false, true),
            EntryClick::Open
        );
        // View entries never open tabs.
        assert_eq!(
            entry_click(false, false, true, false, false, false, true),
            EntryClick::Open
        );
        assert!(aux_click_opens_background_tab(true, 1));
        assert!(!aux_click_opens_background_tab(true, 0));
        assert!(!aux_click_opens_background_tab(false, 1));
    }
}
