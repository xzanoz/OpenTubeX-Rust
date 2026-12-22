//! SponsorBlock full-video label categories and action resolution,
//! ported from `src/renderer/helpers/player/sponsorBlockFullVideo.js`.
//!
//! Caller boundary: the SponsorBlock helpers own fetching and submitting
//! segments; they pass the segment fields this module reads. A missing
//! JavaScript `actionType` (`null` or `undefined`) is `None` here.
//! `tests/unit/sponsorblock-video-labels.test.mjs` exercises
//! `selectSponsorBlockFullVideoLabel` only indirectly through the label
//! lookup (a full-video sponsor segment is chosen, an empty segment list
//! yields no label); those cases are mirrored below and the remaining
//! tests are derived from the branches of the source.

pub const SPONSORBLOCK_FULL_VIDEO_CATEGORIES: [&str; 3] =
    ["sponsor", "selfpromo", "exclusive_access"];

const SPONSORBLOCK_FULL_VIDEO_CATEGORY_PRIORITY: [&str; 3] =
    ["sponsor", "exclusive_access", "selfpromo"];

/// The segment fields this module reads.
#[derive(Debug, Clone, PartialEq)]
pub struct SponsorBlockSegment {
    pub category: String,
    pub action_type: Option<String>,
    pub start_time: f64,
    pub end_time: f64,
}

pub fn is_sponsor_block_full_video_category(category: &str) -> bool {
    SPONSORBLOCK_FULL_VIDEO_CATEGORIES.contains(&category)
}

pub fn is_sponsor_block_full_video_segment(segment: &SponsorBlockSegment) -> bool {
    is_sponsor_block_full_video_category(&segment.category)
        && matches!(segment.action_type.as_deref(), None | Some("full"))
}

pub fn resolve_sponsor_block_action_type(
    category: &str,
    action_type: Option<&str>,
) -> &'static str {
    if category == "poi_highlight" {
        return "poi";
    }

    if category == "exclusive_access"
        || (action_type == Some("full") && is_sponsor_block_full_video_category(category))
    {
        return "full";
    }

    if action_type == Some("mute") {
        return "mute";
    }

    "skip"
}

pub fn get_sponsor_block_submission_segment_times(segment: &SponsorBlockSegment) -> [f64; 2] {
    if segment.action_type.as_deref() == Some("full") {
        return [0.0, 0.0];
    }

    if segment.action_type.as_deref() == Some("poi") {
        [segment.start_time, segment.start_time]
    } else {
        [segment.start_time, segment.end_time]
    }
}

pub fn select_sponsor_block_full_video_label(
    segments: &[SponsorBlockSegment],
) -> Option<&SponsorBlockSegment> {
    for category in SPONSORBLOCK_FULL_VIDEO_CATEGORY_PRIORITY {
        let segment = segments.iter().find(|candidate| {
            candidate.category == category && is_sponsor_block_full_video_segment(candidate)
        });

        if segment.is_some() {
            return segment;
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(category: &str, action_type: Option<&str>) -> SponsorBlockSegment {
        SponsorBlockSegment {
            category: category.to_string(),
            action_type: action_type.map(str::to_string),
            start_time: 10.0,
            end_time: 20.0,
        }
    }

    #[test]
    fn full_video_categories_are_the_three_labels() {
        for category in ["sponsor", "selfpromo", "exclusive_access"] {
            assert!(is_sponsor_block_full_video_category(category));
        }
        for category in ["intro", "poi_highlight", "filler", ""] {
            assert!(!is_sponsor_block_full_video_category(category));
        }
    }

    #[test]
    fn a_full_video_segment_needs_a_label_category_and_no_other_action() {
        assert!(is_sponsor_block_full_video_segment(&segment(
            "sponsor",
            Some("full")
        )));
        assert!(is_sponsor_block_full_video_segment(&segment(
            "selfpromo",
            None
        )));
        assert!(!is_sponsor_block_full_video_segment(&segment(
            "sponsor",
            Some("skip")
        )));
        assert!(!is_sponsor_block_full_video_segment(&segment(
            "intro",
            Some("full")
        )));
    }

    #[test]
    fn action_type_resolution_follows_the_source_order() {
        assert_eq!(
            resolve_sponsor_block_action_type("poi_highlight", Some("mute")),
            "poi"
        );
        assert_eq!(
            resolve_sponsor_block_action_type("exclusive_access", Some("skip")),
            "full"
        );
        assert_eq!(
            resolve_sponsor_block_action_type("sponsor", Some("full")),
            "full"
        );
        assert_eq!(
            resolve_sponsor_block_action_type("intro", Some("full")),
            "skip"
        );
        assert_eq!(
            resolve_sponsor_block_action_type("intro", Some("mute")),
            "mute"
        );
        assert_eq!(resolve_sponsor_block_action_type("intro", None), "skip");
        assert_eq!(
            resolve_sponsor_block_action_type("sponsor", Some("skip")),
            "skip"
        );
    }

    #[test]
    fn submission_times_depend_on_the_action() {
        assert_eq!(
            get_sponsor_block_submission_segment_times(&segment("sponsor", Some("full"))),
            [0.0, 0.0]
        );
        assert_eq!(
            get_sponsor_block_submission_segment_times(&segment("poi_highlight", Some("poi"))),
            [10.0, 10.0]
        );
        assert_eq!(
            get_sponsor_block_submission_segment_times(&segment("intro", Some("skip"))),
            [10.0, 20.0]
        );
        assert_eq!(
            get_sponsor_block_submission_segment_times(&segment("intro", None)),
            [10.0, 20.0]
        );
    }

    #[test]
    fn label_selection_mirrors_the_video_labels_test() {
        let segments = [segment("sponsor", Some("full"))];
        assert_eq!(
            select_sponsor_block_full_video_label(&segments),
            Some(&segments[0])
        );
        assert_eq!(select_sponsor_block_full_video_label(&[]), None);
    }

    #[test]
    fn label_selection_prefers_sponsor_then_exclusive_access() {
        let segments = [
            segment("selfpromo", Some("full")),
            segment("exclusive_access", None),
            segment("sponsor", Some("skip")),
        ];
        assert_eq!(
            select_sponsor_block_full_video_label(&segments).map(|found| found.category.as_str()),
            Some("exclusive_access")
        );

        let segments = [
            segment("exclusive_access", Some("full")),
            segment("sponsor", None),
        ];
        assert_eq!(
            select_sponsor_block_full_video_label(&segments).map(|found| found.category.as_str()),
            Some("sponsor")
        );

        let segments = [segment("intro", Some("full"))];
        assert_eq!(select_sponsor_block_full_video_label(&segments), None);
    }
}
