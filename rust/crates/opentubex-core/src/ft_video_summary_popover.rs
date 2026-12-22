//! Port of `src/renderer/components/FtVideoSummaryPopover/FtVideoSummaryPopover.vue`.
//!
//! Caller boundary: rendering `FtCardHoverPopover`, translating the
//! heading and disclaimer, and fetching the summary through
//! `getLocalVideoSummary` stay with the caller. This module keeps the
//! prop shape and the values handed to the popover. There is no JS unit
//! test for this component; tests come from the source branches.

/// i18n key of the popover heading.
pub const HEADING_KEY: &str = "Video.AI-generated video summary";
/// i18n key of the popover disclaimer.
pub const DISCLAIMER_KEY: &str = "Video.Quality and accuracy may vary";
/// FontAwesome icon in the heading: `['fas', 'robot']`.
pub const ICON: (&str, &str) = ("fas", "robot");

/// The component's props: `videoId` is required, `target` (the card that
/// shows the summary while the pointer rests on it) defaults to `null`,
/// modelled here as `None` for an absent target element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FtVideoSummaryPopoverProps<'a> {
    pub target_present: bool,
    pub video_id: &'a str,
}

impl<'a> FtVideoSummaryPopoverProps<'a> {
    /// Props with the default `null` target.
    pub fn new(video_id: &'a str) -> Self {
        Self {
            target_present: false,
            video_id,
        }
    }

    /// The `content-key` handed to the popover: the video id itself, so
    /// a new video reloads the summary.
    pub fn content_key(&self) -> &'a str {
        self.video_id
    }

    /// The argument `load()` passes to `getLocalVideoSummary`.
    pub fn load_argument(&self) -> &'a str {
        self.video_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_defaults_to_absent() {
        let props = FtVideoSummaryPopoverProps::new("abc123");
        assert!(!props.target_present);
        assert_eq!(props.video_id, "abc123");
    }

    #[test]
    fn content_key_and_load_follow_the_video_id() {
        let props = FtVideoSummaryPopoverProps {
            target_present: true,
            video_id: "xyz789",
        };
        assert!(props.target_present);
        assert_eq!(props.content_key(), "xyz789");
        assert_eq!(props.load_argument(), "xyz789");
    }

    #[test]
    fn empty_video_id_passes_through_unchanged() {
        let props = FtVideoSummaryPopoverProps::new("");
        assert_eq!(props.content_key(), "");
        assert_eq!(props.load_argument(), "");
    }

    #[test]
    fn popover_labels() {
        assert_eq!(HEADING_KEY, "Video.AI-generated video summary");
        assert_eq!(DISCLAIMER_KEY, "Video.Quality and accuracy may vary");
        assert_eq!(ICON, ("fas", "robot"));
    }
}
