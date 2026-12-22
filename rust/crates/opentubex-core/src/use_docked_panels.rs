//! The pure decisions of `useDockedPanels.js`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/useDockedPanels.js`),
//! the docks beside the video in fullscreen and full window whose
//! content the page provides.
//!
//! Caller boundary: Vue reactivity and watchers, the teleport
//! targets, emitting `dock-panel-change`, waiting for the slide-out
//! transition, the panel memory and availability predicates from
//! `dockedPanels.js`, and the chapters dock the player fills itself
//! stay with the caller. There is no JavaScript unit test for this
//! composable, so the tests below follow its rules. Preserved
//! quirks: a closing dock reports only after it has slid out, and
//! the transcript and SponsorBlock panels stay closed for the next
//! video.

/// The page-provided panels in the order of their docks' markup,
/// which is also the order they are remembered and closed in.
pub const PAGE_DOCKED_PANELS: [&str; 8] = [
    "metadata",
    "transcript",
    "sponsorBlock",
    "liveChat",
    "comments",
    "playlist",
    "queue",
    "recommendations",
];

/// The order panels reopen when the player enters fullscreen or
/// full-window mode, chapters first.
pub const RESTORE_ORDER: [&str; 9] = [
    "chapters",
    "comments",
    "liveChat",
    "metadata",
    "transcript",
    "sponsorBlock",
    "queue",
    "recommendations",
    "playlist",
];

/// A dock opens only when asked, when the player has content for
/// it, and in fullscreen or full window.
pub fn panel_opens(should_open: bool, available: bool, presentation_active: bool) -> bool {
    should_open && available && presentation_active
}

/// When a dock change is reported to the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportTiming {
    /// At once: openings, and closings with nothing to slide.
    Immediate,
    /// After the slide-out, so the content leaves with the panel
    /// instead of emptying it at the start of the slide.
    AfterSlideOut,
}

/// A closing dock waits for its slide only while the presentation
/// is steady: not while the mode is changing, not while the player
/// unmounts (its teardown closes report at once), and not once
/// fullscreen or full window has ended.
pub fn report_timing(
    open: bool,
    has_target: bool,
    presentation_mode_changing: bool,
    unmounting: bool,
    presentation_active: bool,
) -> ReportTiming {
    if open || !has_target || presentation_mode_changing || unmounting || !presentation_active {
        ReportTiming::Immediate
    } else {
        ReportTiming::AfterSlideOut
    }
}

/// The open panels the next video's player reopens, in restore
/// order. The transcript and SponsorBlock panels stay closed for
/// the next video.
pub fn panels_for_next_video(shown: &[(&str, bool)]) -> Vec<&'static str> {
    RESTORE_ORDER
        .iter()
        .filter(|panel| **panel != "transcript" && **panel != "sponsorBlock")
        .filter(|panel| {
            shown
                .iter()
                .any(|(name, is_shown)| name == *panel && *is_shown)
        })
        .copied()
        .collect()
}

/// What happens when a panel loses its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnavailableAction {
    /// The panel also stays closed the next time the player enters
    /// fullscreen.
    pub forget: bool,
    /// An open panel closes.
    pub close: bool,
}

pub fn on_panel_unavailable(forget_when_unavailable: bool, shown: bool) -> UnavailableAction {
    UnavailableAction {
        forget: forget_when_unavailable,
        close: shown,
    }
}

/// Restoring only happens inside fullscreen or full window, and
/// only panels the memory still holds reopen.
pub fn should_restore(presentation_active: bool, remembered: bool) -> bool {
    presentation_active && remembered
}

/// Whether toggling a dock that is still sliding out reopens it:
/// the page still reports it as open, so the toggle reopens it
/// instead of closing it again.
pub fn reopen_closing_panel(has_pending_close: bool) -> bool {
    has_pending_close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_open_only_with_content_in_presentation() {
        assert!(panel_opens(true, true, true));
        assert!(!panel_opens(true, false, true));
        assert!(!panel_opens(true, true, false));
        assert!(!panel_opens(false, true, true));
    }

    #[test]
    fn closings_wait_for_the_slide_only_when_steady() {
        assert_eq!(
            report_timing(false, true, false, false, true),
            ReportTiming::AfterSlideOut
        );
        assert_eq!(
            report_timing(true, true, false, false, true),
            ReportTiming::Immediate
        );
        assert_eq!(
            report_timing(false, false, false, false, true),
            ReportTiming::Immediate
        );
        assert_eq!(
            report_timing(false, true, true, false, true),
            ReportTiming::Immediate
        );
        assert_eq!(
            report_timing(false, true, false, true, true),
            ReportTiming::Immediate
        );
        assert_eq!(
            report_timing(false, true, false, false, false),
            ReportTiming::Immediate
        );
    }

    #[test]
    fn next_video_skips_transcript_and_sponsor_block() {
        let shown = [
            ("chapters", true),
            ("transcript", true),
            ("sponsorBlock", true),
            ("queue", true),
            ("comments", false),
        ];
        assert_eq!(panels_for_next_video(&shown), ["chapters", "queue"]);
    }

    #[test]
    fn unavailable_panels_close_and_may_be_forgotten() {
        assert_eq!(
            on_panel_unavailable(true, true),
            UnavailableAction {
                forget: true,
                close: true
            }
        );
        assert_eq!(
            on_panel_unavailable(false, false),
            UnavailableAction {
                forget: false,
                close: false
            }
        );
        assert!(should_restore(true, true));
        assert!(!should_restore(false, true));
        assert!(reopen_closing_panel(true));
        assert!(!reopen_closing_panel(false));
    }

    #[test]
    fn orders_match_the_markup_and_restore_rules() {
        assert_eq!(PAGE_DOCKED_PANELS[0], "metadata");
        assert_eq!(PAGE_DOCKED_PANELS.len(), 8);
        assert_eq!(RESTORE_ORDER[0], "chapters");
        assert_eq!(RESTORE_ORDER.len(), 9);
    }
}
