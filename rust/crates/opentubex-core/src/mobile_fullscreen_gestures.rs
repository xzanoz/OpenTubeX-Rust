//! Pure gesture math from
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useMobileFullscreenGestures.js`:
//! swipe resistance, commit rules, tap zones, and seek-swipe targets.
//!
//! Caller boundary: pointer events, Vue refs, DOM styles, haptics,
//! timers, and player callbacks stay with the caller; this module only
//! turns distances and times the caller measured into decisions.

/// A vertical swipe of this distance commits on release, even without a fling.
pub const MOBILE_SWIPE_COMMIT_DISTANCE: f64 = 64.0;
/// The video follows the finger up to the commit distance, then resists,
/// approaching this much further travel.
pub const MOBILE_FULLSCREEN_SWIPE_OVERSHOOT: f64 = 60.0;
pub const MOBILE_FULLSCREEN_SWIPE_MAX_OFFSET: f64 =
    MOBILE_SWIPE_COMMIT_DISTANCE + MOBILE_FULLSCREEN_SWIPE_OVERSHOOT;
/// How much the video grows toward fullscreen, or shrinks out of it,
/// at the maximum offset.
pub const MOBILE_FULLSCREEN_SWIPE_MAX_SCALE: f64 = 0.05;
/// A tap on the mini-player bar restores the player despite this much drift.
pub const MOBILE_RESTORE_TAP_SLOP: f64 = 28.0;
/// Once the bar has visibly moved with the finger further than this,
/// releasing cancels the dismissal instead of restoring.
pub const MOBILE_DISMISS_TAP_SLOP: f64 = 16.0;
/// Matches the spring that returns a cancelled swipe in App.css.
pub const MOBILE_FULLSCREEN_SWIPE_SETTLE_MS: u64 = 400;
/// A run of double taps seeks once no further tap followed for this long.
pub const MOBILE_SEEK_COMMIT_DELAY_MS: u64 = 600;
pub const DOUBLE_TAP_WINDOW_MS: u64 = 350;
/// Movement past this locks a gesture direction or cancels a tap.
pub const GESTURE_LOCK_DISTANCE: f64 = 12.0;
/// A tap must finish within this long to count.
pub const TAP_MAX_ELAPSED_MS: f64 = 450.0;
/// Click and touchend suppression after a handled gesture.
pub const SUPPRESS_CLICK_MS: u64 = 350;
/// The surfaces that App.css moves with the swipe offset and scale.
pub const MOBILE_FULLSCREEN_SWIPE_SURFACES: &str =
    ":scope > :is(.player, .countdownPoster, .musicAudioSurface)";

/// Upward swipes grow the video toward fullscreen and downward swipes
/// shrink it; offset is signed, negative upward.
pub fn fullscreen_swipe_scale(offset: f64) -> f64 {
    1.0 - offset / MOBILE_FULLSCREEN_SWIPE_MAX_OFFSET * MOBILE_FULLSCREEN_SWIPE_MAX_SCALE
}

/// Track the finger up to the commit distance, then resist without a
/// hard stop. Moving back past the start returns to rest instead of
/// reversing. `directional_distance` is positive in the swipe's
/// commit direction; the returned offset is signed for CSS, positive
/// downward (leaving fullscreen), negative upward (entering).
pub fn fullscreen_swipe_offset(directional_distance: f64, fullscreen: bool) -> f64 {
    let distance = directional_distance.max(0.0);
    let overshoot = (distance - MOBILE_SWIPE_COMMIT_DISTANCE).max(0.0);
    let offset = distance.min(MOBILE_SWIPE_COMMIT_DISTANCE)
        + MOBILE_FULLSCREEN_SWIPE_OVERSHOOT * overshoot
            / (MOBILE_FULLSCREEN_SWIPE_OVERSHOOT + overshoot);
    if fullscreen {
        offset
    } else {
        -offset
    }
}

pub fn past_commit(directional_distance: f64) -> bool {
    directional_distance >= MOBILE_SWIPE_COMMIT_DISTANCE
}

/// Left third seeks back, right third seeks forward, middle is neutral.
/// Missing or zero-width bounds count as the middle.
pub fn tap_direction(client_x: f64, bounds_left: f64, bounds_width: f64) -> i32 {
    let relative_x = if bounds_width > 0.0 {
        (client_x - bounds_left) / bounds_width
    } else {
        0.5
    };
    if relative_x <= 0.35 {
        -1
    } else if relative_x >= 0.65 {
        1
    } else {
        0
    }
}

/// Side swipes adjust only in fullscreen, so the inline player keeps
/// its vertical swipes; only the three known actions survive.
pub fn swipe_action<'a>(
    side: Option<&str>,
    fullscreen: bool,
    restoring: bool,
    shorts: bool,
    requested: &'a str,
) -> &'a str {
    if side.is_none() || !fullscreen || restoring || shorts {
        return "disabled";
    }
    match requested {
        "brightness" | "volume" | "speed" => requested,
        _ => "disabled",
    }
}

/// Horizontal seeking locks once sideways movement dominates.
pub fn horizontal_lock(delta_x: f64, delta_y: f64) -> bool {
    delta_x.abs() >= GESTURE_LOCK_DISTANCE && delta_x.abs() > delta_y.abs() * 1.5
}

/// At most two minutes per player width keeps long videos controllable;
/// the preview time is clamped to the seekable range.
pub fn seek_swipe_time(start_time: f64, start: f64, end: f64, delta_x: f64, width: f64) -> f64 {
    let seconds = (delta_x / width * (120.0_f64).min(end - start)).round();
    (start_time + seconds).clamp(start, end)
}

/// Sideways swipes on the bar play the next video to the left and the
/// previous one to the right; a bar that cannot skip resists at a
/// quarter of the finger travel.
pub fn skip_direction(delta_x: f64) -> i32 {
    if delta_x < 0.0 {
        1
    } else {
        -1
    }
}

pub fn skip_offset(delta_x: f64, can_skip: bool) -> f64 {
    if can_skip {
        delta_x
    } else {
        delta_x / 4.0
    }
}

/// A mini-player drag whose whole path is shorter commits past its
/// halfway point; other swipes use the full commit distance.
pub fn commit_distance(minimizing: bool, mini_player_distance: f64) -> f64 {
    if minimizing {
        MOBILE_SWIPE_COMMIT_DISTANCE.min(mini_player_distance / 2.0)
    } else {
        MOBILE_SWIPE_COMMIT_DISTANCE
    }
}

/// A short swipe still commits when it is flung fast enough.
pub fn swipe_committed(distance: f64, commit_distance: f64, elapsed_ms: f64) -> bool {
    let elapsed = elapsed_ms.max(1.0);
    distance >= commit_distance || (distance >= 28.0 && distance / elapsed >= 0.55)
}

/// A restore tap on the bar: uncommitted, quick, and within the slop
/// for its kind; a dismissing or skipping bar uses the tighter slop.
pub fn is_restore_tap(
    return_target: bool,
    committed: bool,
    elapsed_ms: f64,
    drift: f64,
    dismissing_or_skipping: bool,
) -> bool {
    let slop = if dismissing_or_skipping {
        MOBILE_DISMISS_TAP_SLOP
    } else {
        MOBILE_RESTORE_TAP_SLOP
    };
    return_target && !committed && elapsed_ms <= TAP_MAX_ELAPSED_MS && drift < slop
}

/// A surface tap counts only when quick and nearly still.
pub fn is_surface_tap(elapsed_ms: f64, distance: f64) -> bool {
    elapsed_ms <= TAP_MAX_ELAPSED_MS && distance <= GESTURE_LOCK_DISTANCE
}

/// A second title tap close in time and space blocks the first one's
/// gesture from starting another.
pub fn blocks_previous_title_tap(elapsed_ms: f64, distance: f64) -> bool {
    elapsed_ms < DOUBLE_TAP_WINDOW_MS as f64 && distance <= 32.0
}

/// The settled dismissal offset: fully off by its height plus margin,
/// or back at rest.
pub fn dismiss_settle_offset(commit: bool, height: f64) -> f64 {
    if commit {
        height + 96.0
    } else {
        0.0
    }
}

/// Double-tap seek runs clamp to the seekable range.
pub fn double_tap_seek_target(
    origin: f64,
    accumulated: f64,
    seconds: f64,
    start: f64,
    end: f64,
) -> f64 {
    (origin + accumulated + seconds).clamp(start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_offset_resists_past_commit() {
        assert_eq!(fullscreen_swipe_offset(0.0, false), 0.0);
        assert_eq!(fullscreen_swipe_offset(32.0, false), -32.0);
        assert_eq!(fullscreen_swipe_offset(64.0, true), 64.0);
        // Overshoot approaches but never reaches the maximum offset.
        let far = fullscreen_swipe_offset(10_000.0, true);
        assert!(far > 64.0 && far < MOBILE_FULLSCREEN_SWIPE_MAX_OFFSET);
        // Moving back past the start rests instead of reversing.
        assert_eq!(fullscreen_swipe_offset(-20.0, true), 0.0);
        assert!(past_commit(64.0));
        assert!(!past_commit(63.0));
    }

    #[test]
    fn scale_grows_upward_and_shrinks_downward() {
        assert_eq!(fullscreen_swipe_scale(0.0), 1.0);
        assert!((fullscreen_swipe_scale(-124.0) - 1.05).abs() < 1e-9);
        assert!((fullscreen_swipe_scale(124.0) - 0.95).abs() < 1e-9);
    }

    #[test]
    fn tap_zones_split_at_thirds() {
        assert_eq!(tap_direction(10.0, 0.0, 100.0), -1);
        assert_eq!(tap_direction(35.0, 0.0, 100.0), -1);
        assert_eq!(tap_direction(50.0, 0.0, 100.0), 0);
        assert_eq!(tap_direction(65.0, 0.0, 100.0), 1);
        assert_eq!(tap_direction(10.0, 0.0, 0.0), 0);
    }

    #[test]
    fn swipe_action_needs_fullscreen_side() {
        assert_eq!(
            swipe_action(Some("left"), true, false, false, "volume"),
            "volume"
        );
        assert_eq!(
            swipe_action(Some("left"), false, false, false, "volume"),
            "disabled"
        );
        assert_eq!(swipe_action(None, true, false, false, "volume"), "disabled");
        assert_eq!(
            swipe_action(Some("right"), true, true, false, "speed"),
            "disabled"
        );
        assert_eq!(
            swipe_action(Some("right"), true, false, true, "speed"),
            "disabled"
        );
        assert_eq!(
            swipe_action(Some("right"), true, false, false, "zoom"),
            "disabled"
        );
    }

    #[test]
    fn seek_swipe_caps_and_clamps() {
        assert!(horizontal_lock(30.0, 10.0));
        assert!(!horizontal_lock(30.0, 25.0));
        assert!(!horizontal_lock(11.0, 0.0));
        // Half the width over a long video seeks one minute.
        assert_eq!(seek_swipe_time(600.0, 0.0, 3600.0, 50.0, 100.0), 660.0);
        assert_eq!(seek_swipe_time(10.0, 0.0, 3600.0, -100.0, 100.0), 0.0);
        assert_eq!(double_tap_seek_target(100.0, 20.0, 10.0, 0.0, 120.0), 120.0);
    }

    #[test]
    fn commit_and_fling_rules() {
        assert_eq!(commit_distance(false, 40.0), 64.0);
        assert_eq!(commit_distance(true, 40.0), 20.0);
        assert_eq!(commit_distance(true, 400.0), 64.0);
        assert!(swipe_committed(64.0, 64.0, 900.0));
        assert!(swipe_committed(28.0, 64.0, 50.0));
        assert!(!swipe_committed(28.0, 64.0, 100.0));
        assert!(!swipe_committed(20.0, 64.0, 10.0));
    }

    #[test]
    fn tap_and_skip_rules() {
        assert!(is_restore_tap(true, false, 200.0, 20.0, false));
        assert!(!is_restore_tap(true, false, 200.0, 20.0, true));
        assert!(!is_restore_tap(true, true, 200.0, 5.0, false));
        assert!(!is_restore_tap(false, false, 200.0, 5.0, false));
        assert!(is_surface_tap(450.0, 12.0));
        assert!(!is_surface_tap(451.0, 5.0));
        assert!(blocks_previous_title_tap(300.0, 32.0));
        assert!(!blocks_previous_title_tap(350.0, 10.0));
        assert_eq!(skip_direction(-5.0), 1);
        assert_eq!(skip_direction(5.0), -1);
        assert_eq!(skip_offset(-40.0, true), -40.0);
        assert_eq!(skip_offset(-40.0, false), -10.0);
        assert_eq!(dismiss_settle_offset(true, 80.0), 176.0);
        assert_eq!(dismiss_settle_offset(false, 80.0), 0.0);
    }
}
