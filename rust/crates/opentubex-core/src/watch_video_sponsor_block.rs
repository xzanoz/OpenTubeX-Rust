//! Pure rules from `src/renderer/components/WatchVideoSponsorBlock/WatchVideoSponsorBlock.vue`.
//! Caller owns Vue reactivity, i18n, panel sizing/scroll, and rendering.

pub const PANEL_MAX_BLOCK_SIZE_PX: u32 = 500;
pub const HEADER_BLOCK_SIZE_PX: u32 = 52;
pub const PANEL_HEIGHT_STORAGE_KEY: &str = "opentubex-sponsorblock-panel-height";
pub const EMITS: [&str; 8] = [
    "auto-skip-change",
    "category-vote",
    "channel-whitelist-change",
    "close",
    "copy-and-downvote",
    "refresh",
    "skip",
    "vote",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinutesSaved {
    LessThanAMinute,
    WholeMinutes(u64),
}

/// Non-finite/negative minutes become zero; a positive value rounding to
/// zero is reported as less than a minute instead of zero minutes.
pub fn minutes_saved(minutes: f64) -> MinutesSaved {
    let safe = if minutes.is_finite() {
        minutes.max(0.0)
    } else {
        0.0
    };
    let total = safe.round() as u64;
    if safe > 0.0 && total == 0 {
        MinutesSaved::LessThanAMinute
    } else {
        MinutesSaved::WholeMinutes(total)
    }
}

/// Selecting a segment clears editing and toggles the selection.
/// Returns `(selected, editing)`.
pub fn select_segment<'a>(
    selected: Option<&'a str>,
    uuid: &'a str,
) -> (Option<&'a str>, Option<&'a str>) {
    let next = if selected == Some(uuid) {
        None
    } else {
        Some(uuid)
    };
    (next, None)
}

pub fn toggle_segment_editing<'a>(editing: Option<&'a str>, uuid: &'a str) -> Option<&'a str> {
    if editing == Some(uuid) {
        None
    } else {
        Some(uuid)
    }
}

/// A segment is passed once playback reaches its end; `poi` segments use
/// their start time and full-video segments never count as passed.
pub fn segment_passed(
    action_type: &str,
    start_time: f64,
    end_time: f64,
    is_full_video: bool,
    current_time: f64,
) -> bool {
    if is_full_video {
        return false;
    }
    let boundary = if action_type == "poi" {
        start_time
    } else {
        end_time
    };
    boundary.is_finite() && current_time >= boundary
}

/// Whether a newly computed passed set equals the previous one, so the
/// caller can keep the old set identity and skip re-rendering.
pub fn same_uuid_set(previous: &[&str], passed: &[&str]) -> bool {
    previous.len() == passed.len() && passed.iter().all(|uuid| previous.contains(uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_saved_rounding() {
        assert_eq!(minutes_saved(0.4), MinutesSaved::LessThanAMinute);
        assert_eq!(minutes_saved(0.0), MinutesSaved::WholeMinutes(0));
        assert_eq!(minutes_saved(-3.0), MinutesSaved::WholeMinutes(0));
        assert_eq!(minutes_saved(f64::NAN), MinutesSaved::WholeMinutes(0));
        assert_eq!(minutes_saved(61.6), MinutesSaved::WholeMinutes(62));
    }

    #[test]
    fn selection_toggles_and_clears_editing() {
        assert_eq!(select_segment(None, "a"), (Some("a"), None));
        assert_eq!(select_segment(Some("a"), "a"), (None, None));
        assert_eq!(select_segment(Some("a"), "b"), (Some("b"), None));
        assert_eq!(toggle_segment_editing(None, "a"), Some("a"));
        assert_eq!(toggle_segment_editing(Some("a"), "a"), None);
    }

    #[test]
    fn passed_uses_end_except_poi() {
        assert!(segment_passed("skip", 10.0, 20.0, false, 20.0));
        assert!(!segment_passed("skip", 10.0, 20.0, false, 19.9));
        assert!(segment_passed("poi", 10.0, 20.0, false, 10.0));
        assert!(!segment_passed("skip", 10.0, 20.0, true, 99.0));
        assert!(!segment_passed("skip", 10.0, f64::NAN, false, 99.0));
    }

    #[test]
    fn same_set_ignores_order() {
        assert!(same_uuid_set(&["a", "b"], &["b", "a"]));
        assert!(!same_uuid_set(&["a"], &["a", "b"]));
        assert!(!same_uuid_set(&["a", "b"], &["a", "c"]));
    }

    #[test]
    fn emits_and_layout_constants() {
        assert_eq!(std::hint::black_box(EMITS).len(), 8);
        assert!(
            std::hint::black_box(PANEL_MAX_BLOCK_SIZE_PX)
                > std::hint::black_box(HEADER_BLOCK_SIZE_PX)
        );
    }
}
