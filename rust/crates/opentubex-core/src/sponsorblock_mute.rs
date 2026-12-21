//! Temporary SponsorBlock muting, ported from
//! `src/renderer/helpers/player/sponsorBlockMute.js`. The JavaScript
//! `getMuted`/`setMuted` callbacks become the owned `muted` field: the
//! viewer changing the mute is a direct write to it, followed by
//! `handle_volume_change`. The unit tests below mirror
//! `tests/unit/sponsorblock-mute.test.mjs`.

use std::collections::HashSet;

#[derive(Debug, Default)]
pub struct SponsorBlockMuteController {
    pub muted: bool,
    sources: HashSet<String>,
    suppressed_sources: HashSet<String>,
    muted_before_sponsor_block: bool,
    overridden: bool,
    pending_muted_value: Option<bool>,
    /// Whether the element's current mute came from SponsorBlock rather
    /// than the viewer.
    muted_by_sponsor_block: bool,
}

impl SponsorBlockMuteController {
    pub fn new(muted: bool) -> Self {
        Self {
            muted,
            ..Default::default()
        }
    }

    fn apply_muted(&mut self, muted: bool) {
        if self.muted == muted {
            return;
        }
        self.pending_muted_value = Some(muted);
        self.muted = muted;
    }

    fn should_mute(&self) -> bool {
        self.sources
            .iter()
            .any(|source| !self.suppressed_sources.contains(source))
    }

    pub fn set_source_active(&mut self, source: &str, active: bool) {
        let was_active = !self.sources.is_empty();
        let was_muted_by_sponsor_block = self.should_mute();

        if active {
            self.sources.insert(source.to_string());
        } else {
            self.sources.remove(source);
            self.suppressed_sources.remove(source);
        }

        let is_active = !self.sources.is_empty();
        if !was_active && is_active {
            self.muted_before_sponsor_block = self.muted;
            self.overridden = false;
            let should_mute = self.should_mute();
            self.apply_muted(should_mute);
        } else if was_active && !is_active {
            if !self.overridden {
                let restore = self.muted_before_sponsor_block;
                self.apply_muted(restore);
            }
            self.overridden = false;
        } else if is_active && was_muted_by_sponsor_block != self.should_mute() && !self.overridden
        {
            let should_mute = self.should_mute();
            self.apply_muted(should_mute);
        }
    }

    /// Returns whether the change was SponsorBlock's own.
    pub fn handle_volume_change(&mut self) -> bool {
        if self.pending_muted_value == Some(self.muted) {
            self.pending_muted_value = None;
            self.muted_by_sponsor_block = self.muted;
            return true;
        }

        // Changing only the volume keeps SponsorBlock's mute; unmuting
        // ends it.
        if !self.muted {
            self.muted_by_sponsor_block = false;
        }

        if !self.sources.is_empty() {
            self.overridden = true;
        }
        false
    }

    pub fn enforce_muted(&mut self) {
        if self.sources.is_empty() {
            return;
        }
        self.overridden = false;
        self.apply_muted(true);
    }

    pub fn set_source_suppressed(&mut self, source: &str, suppressed: bool) {
        if !self.sources.contains(source) {
            self.suppressed_sources.remove(source);
            return;
        }
        if self.suppressed_sources.contains(source) == suppressed {
            return;
        }
        if suppressed {
            self.suppressed_sources.insert(source.to_string());
        } else {
            self.suppressed_sources.remove(source);
        }
        self.overridden = false;
        let should_mute = self.should_mute();
        self.apply_muted(should_mute);
    }

    pub fn reset(&mut self) {
        let was_active = !self.sources.is_empty();
        self.sources.clear();
        self.suppressed_sources.clear();
        if was_active && !self.overridden {
            let restore = self.muted_before_sponsor_block;
            self.apply_muted(restore);
        }
        self.overridden = false;
    }

    pub fn is_muted_by_sponsor_block(&self) -> bool {
        self.muted_by_sponsor_block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporarily_mutes_while_sponsorblock_sources_are_active() {
        let mut controller = SponsorBlockMuteController::new(false);

        controller.set_source_active("segment", true);
        assert!(controller.muted);
        assert!(controller.handle_volume_change());

        controller.set_source_active("preview", true);
        controller.set_source_active("segment", false);
        assert!(controller.muted);

        controller.set_source_active("preview", false);
        assert!(!controller.muted);
    }

    #[test]
    fn preserves_a_user_mute_override_after_the_segment() {
        let mut controller = SponsorBlockMuteController::new(false);

        controller.set_source_active("segment", true);
        controller.handle_volume_change();
        controller.muted = false;
        assert!(!controller.handle_volume_change());
        controller.set_source_suppressed("segment", false);
        assert!(!controller.muted);

        controller.set_source_active("segment", false);
        assert!(!controller.muted);
    }

    #[test]
    fn can_reapply_mute_after_a_user_override() {
        let mut controller = SponsorBlockMuteController::new(false);

        controller.set_source_active("segment", true);
        controller.handle_volume_change();
        controller.muted = false;
        controller.handle_volume_change();

        controller.enforce_muted();
        assert!(controller.muted);
        controller.handle_volume_change();

        controller.set_source_active("segment", false);
        assert!(!controller.muted);
    }

    #[test]
    fn restores_a_pre_existing_mute_after_temporary_segment_unmute() {
        let mut controller = SponsorBlockMuteController::new(true);

        controller.set_source_active("segment", true);
        controller.set_source_suppressed("segment", true);
        assert!(!controller.muted);
        controller.handle_volume_change();

        controller.set_source_active("segment", false);
        assert!(controller.muted);
    }

    #[test]
    fn tells_its_own_mute_apart_from_the_viewer_muting() {
        let mut controller = SponsorBlockMuteController::new(false);

        controller.set_source_active("segment", true);
        controller.handle_volume_change();
        assert!(controller.is_muted_by_sponsor_block());

        // The viewer changes only the volume during the segment.
        controller.handle_volume_change();
        assert!(controller.is_muted_by_sponsor_block());

        controller.muted = false;
        controller.handle_volume_change();
        controller.muted = true;
        controller.handle_volume_change();
        assert!(!controller.is_muted_by_sponsor_block());
    }
}
