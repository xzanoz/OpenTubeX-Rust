//! Port of `src/renderer/helpers/player/keepControlsShown.js`.
//!
//! In JavaScript a `WeakMap` holds one reason set per Shaka controls
//! object. Here the caller owns one [`KeepControlsShown`] per controls
//! object and assigns the returned flag to
//! `controls.getConfig().showUIAlways` after every update; Shaka's
//! `configure()` starts from a copy of the current config, so the flag
//! survives rebuilds. The parity test mirrors the Picture-in-Picture and
//! drag overlap in `tests/unit/seek-preview-bar.test.mjs`.

use std::collections::HashSet;

/// The reasons one controls object must stay shown. Controls stay shown
/// while any reason holds, so one reason ending does not hide the
/// controls another one still needs.
#[derive(Debug, Default)]
pub struct KeepControlsShown {
    reasons: HashSet<String>,
}

impl KeepControlsShown {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or removes `reason` and returns the new `showUIAlways` value:
    /// whether any reason still holds.
    pub fn keep_controls_shown(&mut self, reason: &str, keep: bool) -> bool {
        if keep {
            self.reasons.insert(reason.to_owned());
        } else {
            self.reasons.remove(reason);
        }
        !self.reasons.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_reasons_keep_the_controls_shown_until_both_end() {
        let mut controls = KeepControlsShown::new();
        // A drag holds the controls, then Picture-in-Picture starts too.
        assert!(controls.keep_controls_shown("seekDrag", true));
        assert!(controls.keep_controls_shown("pictureInPicture", true));
        // Ending the drag must not hide the Picture-in-Picture controls.
        assert!(controls.keep_controls_shown("seekDrag", false));
        // A second drag starts, then Picture-in-Picture ends.
        assert!(controls.keep_controls_shown("seekDrag", true));
        assert!(controls.keep_controls_shown("pictureInPicture", false));
        // Both ended, so the controls fade again.
        assert!(!controls.keep_controls_shown("seekDrag", false));
    }

    #[test]
    fn repeating_or_unknown_reasons_change_nothing_extra() {
        let mut controls = KeepControlsShown::new();
        assert!(!controls.keep_controls_shown("pictureInPicture", false));
        assert!(controls.keep_controls_shown("pictureInPicture", true));
        assert!(controls.keep_controls_shown("pictureInPicture", true));
        assert!(!controls.keep_controls_shown("pictureInPicture", false));
    }

    #[test]
    fn separate_controls_have_separate_reasons() {
        let mut first = KeepControlsShown::new();
        let mut second = KeepControlsShown::new();
        assert!(first.keep_controls_shown("pictureInPicture", true));
        assert!(!second.keep_controls_shown("pictureInPicture", false));
        assert!(!first.keep_controls_shown("pictureInPicture", false));
    }
}
