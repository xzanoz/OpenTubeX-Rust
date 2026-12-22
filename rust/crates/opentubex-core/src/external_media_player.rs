//! External-media external-player decisions, ported from
//! `src/renderer/helpers/externalMediaPlayer.js`.
//!
//! Caller boundary: the store, `openInExternalPlayer`, `Date.now()`,
//! `canMarkHistoryEntryAsWatched` (history.js) and
//! `isExternalMediaHistoryId` (externalMediaHistory.js) stay with the
//! caller, which passes their results in and performs the dispatch. This
//! module only decides the player arguments, whether a queued item may
//! open, and the history update's field precedence. No JS unit test
//! covers this module; the tests below come from the source branches.

/// The click fields `isPlainLeftClick` reads.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ClickEvent {
    pub button: i32,
    pub meta_key: bool,
    pub ctrl_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
}

/// A plain left click: button 0 with no modifier keys.
pub fn is_plain_left_click(event: &ClickEvent) -> bool {
    event.button == 0 && !event.meta_key && !event.ctrl_key && !event.shift_key && !event.alt_key
}

/// The settings and item fields the queued-media checks read.
/// `is_external_media_history_id` is the caller's result for the item.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct QueuedMediaContext<'a> {
    pub is_electron: bool,
    pub external_player: &'a str,
    pub default_viewing_mode: &'a str,
    pub route_path: Option<&'a str>,
    pub is_external_media_history_id: bool,
}

/// Whether a watch queue item is media from another site that the
/// external player can open. A missing item is `None` route and a false
/// history-id check, which fails here as it does in the original.
pub fn can_open_queued_media_in_external_player(context: &QueuedMediaContext) -> bool {
    context.is_electron
        && !context.external_player.is_empty()
        && context.route_path == Some("/external-media")
        && context.is_external_media_history_id
}

/// Queued external media opens in the external player when that is the
/// default viewing mode.
pub fn queued_media_opens_in_external_player(context: &QueuedMediaContext) -> bool {
    context.default_viewing_mode == "external_player"
        && can_open_queued_media_in_external_player(context)
}

/// The arguments for `openInExternalPlayer`. `playback_rate` is `None`
/// for live media, mirroring the original's `null`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExternalPlayerPlan<'a> {
    pub url: &'a str,
    pub start_time: f64,
    pub playback_rate: Option<f64>,
}

/// Where playback resumes: saved progress only in the `auto` and
/// `semi-auto` watched-progress modes and never for live media.
pub fn external_player_plan<'a>(
    video_id: &'a str,
    is_live: bool,
    watched_progress_saving_mode: &str,
    history_watch_progress: Option<f64>,
    default_playback_rate: f64,
) -> ExternalPlayerPlan<'a> {
    let save_progress = matches!(watched_progress_saving_mode, "auto" | "semi-auto");
    ExternalPlayerPlan {
        url: video_id,
        start_time: if save_progress && !is_live {
            history_watch_progress.unwrap_or(0.0)
        } else {
            0.0
        },
        playback_rate: if is_live {
            None
        } else {
            Some(default_playback_rate)
        },
    }
}

/// Whether starting the player also marks the entry watched: only when
/// it opened, history is remembered, the tab is not incognito, and the
/// entry can be marked watched.
pub fn should_mark_watched(
    opened: bool,
    remember_history: bool,
    incognito: bool,
    can_mark_watched: bool,
) -> bool {
    opened && remember_history && !incognito && can_mark_watched
}

/// The fixed fields of the `updateHistory` dispatch, after the original's
/// spread order: defaults, then the video record, then the saved history
/// record, then these. The caller merges its own record fields in that
/// order and applies these last; `now` is the caller's `Date.now()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WatchedHistoryFields {
    pub watch_progress: f64,
    pub is_watched: bool,
    pub time_watched: f64,
    pub type_: &'static str,
}

pub fn watched_history_fields(
    history_watch_progress: Option<f64>,
    history_time_watched: Option<f64>,
    now: f64,
) -> WatchedHistoryFields {
    WatchedHistoryFields {
        watch_progress: history_watch_progress.unwrap_or(0.0),
        is_watched: true,
        time_watched: history_time_watched.unwrap_or(now),
        type_: "video",
    }
}

/// The defaults the history update starts from, before the video and
/// history records spread over them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryDefaults {
    pub published: i64,
    pub description: &'static str,
    pub length_seconds: i64,
    pub is_live: bool,
    pub is_upcoming: bool,
}

pub const HISTORY_DEFAULTS: HistoryDefaults = HistoryDefaults {
    published: 0,
    description: "",
    length_seconds: 0,
    is_live: false,
    is_upcoming: false,
};

/// The fields `openQueuedItemInExternalPlayer` picks from a queue item;
/// everything else on the item is dropped.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct QueuedItemFields<'a> {
    pub video_id: &'a str,
    pub title: Option<&'a str>,
    pub author: Option<&'a str>,
    pub author_id: Option<&'a str>,
    pub thumbnail: Option<&'a str>,
    pub length_seconds: Option<f64>,
    pub is_live: Option<bool>,
}

/// Whether opening queued media from its link leaves the queue: the
/// player started and the click was a plain left click. The caller
/// calls `preventDefault` first, as the original does.
pub fn queued_open_leaves_queue(opened: bool, event: &ClickEvent) -> bool {
    opened && is_plain_left_click(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_left_click_rejects_buttons_and_modifiers() {
        assert!(is_plain_left_click(&ClickEvent::default()));
        for event in [
            ClickEvent {
                button: 1,
                ..Default::default()
            },
            ClickEvent {
                meta_key: true,
                ..Default::default()
            },
            ClickEvent {
                ctrl_key: true,
                ..Default::default()
            },
            ClickEvent {
                shift_key: true,
                ..Default::default()
            },
            ClickEvent {
                alt_key: true,
                ..Default::default()
            },
        ] {
            assert!(!is_plain_left_click(&event));
        }
    }

    fn queued() -> QueuedMediaContext<'static> {
        QueuedMediaContext {
            is_electron: true,
            external_player: "mpv",
            default_viewing_mode: "external_player",
            route_path: Some("/external-media"),
            is_external_media_history_id: true,
        }
    }

    #[test]
    fn queued_media_needs_electron_player_route_and_external_id() {
        assert!(can_open_queued_media_in_external_player(&queued()));
        assert!(queued_media_opens_in_external_player(&queued()));
        for context in [
            QueuedMediaContext {
                is_electron: false,
                ..queued()
            },
            QueuedMediaContext {
                external_player: "",
                ..queued()
            },
            QueuedMediaContext {
                route_path: Some("/watch"),
                ..queued()
            },
            QueuedMediaContext {
                route_path: None,
                ..queued()
            },
            QueuedMediaContext {
                is_external_media_history_id: false,
                ..queued()
            },
        ] {
            assert!(!can_open_queued_media_in_external_player(&context));
        }
        let not_default = QueuedMediaContext {
            default_viewing_mode: "default",
            ..queued()
        };
        assert!(can_open_queued_media_in_external_player(&not_default));
        assert!(!queued_media_opens_in_external_player(&not_default));
    }

    #[test]
    fn plan_resumes_only_when_saving_progress_and_not_live() {
        let plan = external_player_plan("https://example.com/v", false, "auto", Some(42.0), 1.5);
        assert_eq!(plan.start_time, 42.0);
        assert_eq!(plan.playback_rate, Some(1.5));
        assert_eq!(
            external_player_plan("u", false, "semi-auto", None, 1.0).start_time,
            0.0
        );
        assert_eq!(
            external_player_plan("u", false, "manual", Some(42.0), 1.0).start_time,
            0.0
        );
        let live = external_player_plan("u", true, "auto", Some(42.0), 1.5);
        assert_eq!(live.start_time, 0.0);
        assert_eq!(live.playback_rate, None);
    }

    #[test]
    fn marking_watched_needs_every_condition() {
        assert!(should_mark_watched(true, true, false, true));
        assert!(!should_mark_watched(false, true, false, true));
        assert!(!should_mark_watched(true, false, false, true));
        assert!(!should_mark_watched(true, true, true, true));
        assert!(!should_mark_watched(true, true, false, false));
    }

    #[test]
    fn watched_fields_keep_saved_progress_and_time() {
        let kept = watched_history_fields(Some(7.0), Some(100.0), 999.0);
        assert_eq!(kept.watch_progress, 7.0);
        assert_eq!(kept.time_watched, 100.0);
        assert_eq!(kept.type_, "video");
        let fresh = watched_history_fields(None, None, 999.0);
        assert_eq!(fresh.watch_progress, 0.0);
        assert_eq!(fresh.time_watched, 999.0);
        assert_eq!(HISTORY_DEFAULTS.published, 0);
    }

    #[test]
    fn queued_open_leaves_queue_only_on_plain_left_click() {
        assert!(queued_open_leaves_queue(true, &ClickEvent::default()));
        assert!(!queued_open_leaves_queue(false, &ClickEvent::default()));
        assert!(!queued_open_leaves_queue(
            true,
            &ClickEvent {
                button: 1,
                ..Default::default()
            }
        ));
    }
}
