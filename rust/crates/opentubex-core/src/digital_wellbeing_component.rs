//! Pure decision parts of
//! `src/renderer/components/DigitalWellbeing/DigitalWellbeing.vue`.
//!
//! Caller boundary: Vue reactivity, the store, timers, toasts, i18n text,
//! and the daily-limit/bedtime helpers from `helpers/digitalWellbeing.js`
//! stay with the caller. It passes their results (statuses, window checks,
//! snooze/extension lengths) in; `None` mirrors a JS `null`.

pub const CLOCK_INTERVAL_MS: i64 = 15_000;
/// Without a limit or bedtime, the clock only starts the next day.
pub const IDLE_CLOCK_INTERVAL_MS: i64 = 15 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind {
    Watch,
    Shorts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitStatus {
    Off,
    Ok,
    Warning,
    Reached,
}

/// Whether the fast clock runs: any limit, bedtime reminder, bedtime
/// grayscale, or the autoplay stop needs it.
pub fn clock_needed(
    daily_watch_limit_minutes: i64,
    daily_shorts_limit_minutes: i64,
    bedtime_reminder: bool,
    grayscale_mode: &str,
    stop_autoplay_at_bedtime_and_limit: bool,
) -> bool {
    daily_watch_limit_minutes > 0
        || daily_shorts_limit_minutes > 0
        || bedtime_reminder
        || grayscale_mode == "bedtime"
        || stop_autoplay_at_bedtime_and_limit
}

/// Delay until the next tick. Idle, it wakes at midnight (plus a second)
/// or after the idle interval, whichever comes first.
pub fn next_clock_delay_ms(needed: bool, ms_until_midnight: i64) -> i64 {
    if needed {
        CLOCK_INTERVAL_MS
    } else {
        IDLE_CLOCK_INTERVAL_MS.min(ms_until_midnight + 1000)
    }
}

/// Playback counts as active while the last playback or play event is
/// younger than the caller's `PLAYBACK_ACTIVE_MS`.
pub fn is_playing(now_ms: i64, last_playback_at: i64, last_play_at: i64, active_ms: i64) -> bool {
    now_ms - last_playback_at.max(last_play_at) < active_ms
}

pub fn limit_seconds(limit_minutes: i64) -> i64 {
    limit_minutes * 60
}

/// Remaining seconds, or `None` when the limit is off. Can go negative
/// once the limit is passed.
pub fn remaining_seconds(
    status: LimitStatus,
    limit_minutes: i64,
    extra_seconds: i64,
    used_seconds: i64,
) -> Option<i64> {
    if status == LimitStatus::Off {
        None
    } else {
        Some(limit_seconds(limit_minutes) + extra_seconds - used_seconds)
    }
}

/// Dismissing silences the reminder until the next bedtime; skipping the
/// night also lifts the autoplay stop.
pub fn bedtime_skipped(bedtime_night: Option<&str>, skipped_night: Option<&str>) -> bool {
    bedtime_night.is_some() && bedtime_night == skipped_night
}

pub fn bedtime_due(
    reminder_enabled: bool,
    in_bedtime_window: bool,
    bedtime_night: Option<&str>,
    dismissed_night: Option<&str>,
    now_ms: i64,
    snoozed_until_ms: i64,
) -> bool {
    reminder_enabled
        && in_bedtime_window
        && bedtime_night != dismissed_night
        && now_ms >= snoozed_until_ms
}

/// With "wait for video end", the prompt holds while playback is active.
pub fn bedtime_waiting(due: bool, wait_for_video_end: bool, playing: bool) -> bool {
    due && wait_for_video_end && playing
}

pub fn bedtime_status_active(in_bedtime_window: bool, skipped: bool) -> bool {
    in_bedtime_window && !skipped
}

pub fn grayscale_active(mode: &str, bedtime: bool, watch_status: LimitStatus) -> bool {
    match mode {
        "always" => true,
        "bedtime" => bedtime,
        "limit" => watch_status == LimitStatus::Reached,
        _ => false,
    }
}

/// Root classes and tab-preview filter for a grayscale scope. Content
/// scopes keep the app chrome in color; `notDownloaded` also exempts
/// downloaded videos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrayscaleClasses {
    pub grayscale: bool,
    pub grayscale_content: bool,
    pub grayscale_except_downloads: bool,
}

pub fn grayscale_classes(active: bool, scope: &str) -> GrayscaleClasses {
    let content_only = scope != "app";
    GrayscaleClasses {
        grayscale: active && !content_only,
        grayscale_content: active && content_only,
        grayscale_except_downloads: active && scope == "notDownloaded",
    }
}

pub fn tab_preview_filter(active: bool, scope: &str) -> &str {
    if active {
        scope
    } else {
        ""
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitTransition {
    None,
    WarnToast,
    ReachedToast,
    /// The playing video finishes first (`fit`); playback without an end
    /// pauses now. `shorts_only` follows the limit kind.
    PauseUntilEnd {
        shorts_only: bool,
    },
    PauseAndPrompt {
        shorts_only: bool,
    },
}

/// Reaction to a limit status change. Starting the app already over a
/// limit (`previous` is `None`) only blocks the next playback, so the
/// reached reaction needs a previous status; the warning toast does not.
pub fn limit_transition(
    kind: LimitKind,
    status: LimitStatus,
    previous: Option<LimitStatus>,
    daily_limit_action: &str,
    playing: bool,
) -> LimitTransition {
    if Some(status) == previous {
        return LimitTransition::None;
    }
    match status {
        LimitStatus::Warning => LimitTransition::WarnToast,
        LimitStatus::Reached if previous.is_some() => match daily_limit_action {
            "remind" => LimitTransition::ReachedToast,
            "fit" if playing => LimitTransition::PauseUntilEnd {
                shorts_only: kind == LimitKind::Shorts,
            },
            "fit" => LimitTransition::None,
            _ if playing => LimitTransition::PauseAndPrompt {
                shorts_only: kind == LimitKind::Shorts,
            },
            _ => LimitTransition::None,
        },
        _ => LimitTransition::None,
    }
}

pub fn break_due(interval_minutes: i64, session_seconds: i64) -> bool {
    interval_minutes > 0 && session_seconds >= interval_minutes * 60
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakAction {
    None,
    RemindToast,
    PauseAndPrompt,
}

pub fn break_action(due: bool, prompt_open: bool, break_reminder_action: &str) -> BreakAction {
    if !due || prompt_open {
        BreakAction::None
    } else if break_reminder_action == "remind" {
        BreakAction::RemindToast
    } else {
        BreakAction::PauseAndPrompt
    }
}

/// The bedtime prompt shows as soon as it is due and not waiting, unless
/// another prompt is already open.
pub fn show_bedtime_prompt(due: bool, waiting: bool, prompt_open: bool) -> bool {
    due && !waiting && !prompt_open
}

/// Prompt option values in order. With a settings password, only the
/// password-protected settings can raise a limit, so limit prompts offer
/// just OK; a video that would run past the limit offers allowing it
/// instead of extending.
pub fn prompt_option_values(
    prompt: Option<&str>,
    needed_seconds_present: bool,
    has_settings_password: bool,
) -> Vec<&'static str> {
    match prompt {
        Some("watch") | Some("shorts") => {
            if has_settings_password {
                vec!["ok"]
            } else if needed_seconds_present {
                vec!["ok", "allow", "ignore"]
            } else {
                vec!["ok", "extend", "ignore"]
            }
        }
        Some("break") => vec!["ok"],
        Some("bedtime") => vec!["ok", "snooze", "skip"],
        _ => Vec::new(),
    }
}

/// Extra seconds for "15 more minutes": cover the overage plus the
/// caller's `LIMIT_EXTENSION_SECONDS`.
pub fn extend_extra_seconds(used_seconds: i64, limit_minutes: i64, extension_seconds: i64) -> i64 {
    (used_seconds - limit_seconds(limit_minutes)).max(0) + extension_seconds
}

/// Extra seconds for allowing one video: exactly the time it needs, never
/// less than the extra already granted today.
pub fn allow_video_extra_seconds(
    used_seconds: i64,
    needed_seconds: f64,
    limit_minutes: i64,
    current_extra_seconds: i64,
) -> i64 {
    let needed =
        (used_seconds as f64 + needed_seconds - limit_seconds(limit_minutes) as f64).ceil() as i64;
    current_extra_seconds.max(needed)
}

/// Durations in the "not enough time" message: needed rounds up, left
/// never shows below zero.
pub fn needed_duration_seconds(needed_seconds: f64) -> i64 {
    needed_seconds.ceil() as i64
}

pub fn left_duration_seconds(remaining_seconds: i64) -> i64 {
    remaining_seconds.max(0)
}

/// Whole minutes for a duration label, at least one.
pub fn format_seconds_minutes(seconds: f64) -> i64 {
    ((seconds / 60.0).round() as i64).max(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedtimeAnswer {
    Snooze,
    SkipTonight,
    Dismiss,
    None,
}

pub fn bedtime_answer(value: Option<&str>, bedtime_night_present: bool) -> BedtimeAnswer {
    match value {
        Some("snooze") => BedtimeAnswer::Snooze,
        Some("skip") if bedtime_night_present => BedtimeAnswer::SkipTonight,
        _ if bedtime_night_present => BedtimeAnswer::Dismiss,
        _ => BedtimeAnswer::None,
    }
}

pub fn snooze_until_ms(now_ms: i64, snooze_ms: i64) -> i64 {
    now_ms + snooze_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rules() {
        assert!(clock_needed(30, 0, false, "off", false));
        assert!(clock_needed(0, 0, false, "bedtime", false));
        assert!(clock_needed(0, 0, false, "always", true));
        assert!(!clock_needed(0, 0, false, "always", false));
        assert_eq!(next_clock_delay_ms(true, 100), 15_000);
        assert_eq!(next_clock_delay_ms(false, 60_000), 61_000);
        assert_eq!(next_clock_delay_ms(false, 3_600_000), 900_000);
        assert!(is_playing(10_000, 9_000, 0, 2_000));
        assert!(!is_playing(10_000, 8_000, 0, 2_000));
    }

    #[test]
    fn remaining_and_bedtime() {
        assert_eq!(remaining_seconds(LimitStatus::Off, 30, 0, 10), None);
        assert_eq!(remaining_seconds(LimitStatus::Ok, 30, 900, 600), Some(2100));
        assert_eq!(
            remaining_seconds(LimitStatus::Reached, 30, 0, 2000),
            Some(-200)
        );
        assert!(bedtime_skipped(Some("2026-12-22"), Some("2026-12-22")));
        assert!(!bedtime_skipped(None, None));
        assert!(bedtime_due(true, true, Some("n"), Some("other"), 100, 100));
        assert!(!bedtime_due(true, true, Some("n"), Some("n"), 100, 0));
        assert!(!bedtime_due(true, true, Some("n"), None, 99, 100));
        assert!(bedtime_waiting(true, true, true));
        assert!(!bedtime_waiting(true, true, false));
        assert!(bedtime_status_active(true, false));
        assert!(!bedtime_status_active(true, true));
        assert!(show_bedtime_prompt(true, false, false));
        assert!(!show_bedtime_prompt(true, true, false));
        assert!(!show_bedtime_prompt(true, false, true));
    }

    #[test]
    fn grayscale_rules() {
        assert!(grayscale_active("always", false, LimitStatus::Off));
        assert!(grayscale_active("bedtime", true, LimitStatus::Off));
        assert!(!grayscale_active("bedtime", false, LimitStatus::Reached));
        assert!(grayscale_active("limit", false, LimitStatus::Reached));
        assert!(!grayscale_active("off", true, LimitStatus::Reached));
        assert_eq!(
            grayscale_classes(true, "app"),
            GrayscaleClasses {
                grayscale: true,
                grayscale_content: false,
                grayscale_except_downloads: false
            }
        );
        assert_eq!(
            grayscale_classes(true, "notDownloaded"),
            GrayscaleClasses {
                grayscale: false,
                grayscale_content: true,
                grayscale_except_downloads: true
            }
        );
        assert_eq!(tab_preview_filter(true, "content"), "content");
        assert_eq!(tab_preview_filter(false, "content"), "");
    }

    #[test]
    fn limit_transitions() {
        let watch = LimitKind::Watch;
        assert_eq!(
            limit_transition(watch, LimitStatus::Ok, Some(LimitStatus::Ok), "pause", true),
            LimitTransition::None
        );
        assert_eq!(
            limit_transition(watch, LimitStatus::Warning, None, "pause", false),
            LimitTransition::WarnToast
        );
        // Already over the limit at startup: no reached reaction.
        assert_eq!(
            limit_transition(watch, LimitStatus::Reached, None, "pause", true),
            LimitTransition::None
        );
        assert_eq!(
            limit_transition(
                LimitKind::Shorts,
                LimitStatus::Reached,
                Some(LimitStatus::Warning),
                "remind",
                false
            ),
            LimitTransition::ReachedToast
        );
        assert_eq!(
            limit_transition(
                LimitKind::Shorts,
                LimitStatus::Reached,
                Some(LimitStatus::Ok),
                "fit",
                true
            ),
            LimitTransition::PauseUntilEnd { shorts_only: true }
        );
        assert_eq!(
            limit_transition(
                watch,
                LimitStatus::Reached,
                Some(LimitStatus::Ok),
                "fit",
                false
            ),
            LimitTransition::None
        );
        assert_eq!(
            limit_transition(
                watch,
                LimitStatus::Reached,
                Some(LimitStatus::Ok),
                "pause",
                true
            ),
            LimitTransition::PauseAndPrompt { shorts_only: false }
        );
        assert_eq!(
            limit_transition(
                watch,
                LimitStatus::Reached,
                Some(LimitStatus::Ok),
                "pause",
                false
            ),
            LimitTransition::None
        );
    }

    #[test]
    fn break_and_prompt_options() {
        assert!(break_due(30, 1800));
        assert!(!break_due(0, 9999));
        assert_eq!(
            break_action(true, false, "remind"),
            BreakAction::RemindToast
        );
        assert_eq!(
            break_action(true, false, "pause"),
            BreakAction::PauseAndPrompt
        );
        assert_eq!(break_action(true, true, "pause"), BreakAction::None);
        assert_eq!(
            prompt_option_values(Some("watch"), false, false),
            ["ok", "extend", "ignore"]
        );
        assert_eq!(
            prompt_option_values(Some("shorts"), true, false),
            ["ok", "allow", "ignore"]
        );
        assert_eq!(prompt_option_values(Some("watch"), true, true), ["ok"]);
        assert_eq!(prompt_option_values(Some("break"), false, false), ["ok"]);
        assert_eq!(
            prompt_option_values(Some("bedtime"), false, false),
            ["ok", "snooze", "skip"]
        );
        assert!(prompt_option_values(None, false, false).is_empty());
    }

    #[test]
    fn extension_math_and_answers() {
        assert_eq!(extend_extra_seconds(2000, 30, 900), 1100);
        assert_eq!(extend_extra_seconds(1000, 30, 900), 900);
        assert_eq!(allow_video_extra_seconds(1700, 300.2, 30, 0), 201);
        assert_eq!(allow_video_extra_seconds(1700, 300.2, 30, 500), 500);
        assert_eq!(needed_duration_seconds(61.1), 62);
        assert_eq!(left_duration_seconds(-5), 0);
        assert_eq!(format_seconds_minutes(20.0), 1);
        assert_eq!(format_seconds_minutes(150.0), 3);
        assert_eq!(bedtime_answer(Some("snooze"), false), BedtimeAnswer::Snooze);
        assert_eq!(
            bedtime_answer(Some("skip"), true),
            BedtimeAnswer::SkipTonight
        );
        assert_eq!(bedtime_answer(Some("skip"), false), BedtimeAnswer::None);
        assert_eq!(bedtime_answer(Some("ok"), true), BedtimeAnswer::Dismiss);
        assert_eq!(snooze_until_ms(1000, 600_000), 601_000);
    }
}
