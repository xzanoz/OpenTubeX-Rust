//! Cross-tab mini player, ported from
//! `src/renderer/helpers/crossTabMiniPlayer.js`.
//! The unit tests below mirror `tests/unit/cross-tab-mini-player.test.mjs`.
//!
//! Coordinates the single scroll mini player that may be shown outside its
//! source tab. Multiple logical tabs can keep a player mounted, but only
//! the most recently left video tab should float above the presented tab.
//! Candidates are ids; the caller reports whether a candidate can show
//! (and whether showing it succeeded) and applies the effects returned.

/// Show or hide a candidate, by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Show(u64),
    Hide(u64),
}

#[derive(Debug, Default)]
pub struct CrossTabMiniPlayer {
    latest_candidate: Option<u64>,
    owner: Option<u64>,
}

impl CrossTabMiniPlayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that a player tab was left and show it when the preference
    /// allows.
    pub fn mark_inactive(
        &mut self,
        candidate: u64,
        can_show: bool,
        show_succeeds: bool,
    ) -> Vec<Effect> {
        self.latest_candidate = Some(candidate);
        self.refresh(candidate, can_show, show_succeeds)
    }

    /// Stop presenting a player that has become the active tab again.
    pub fn mark_active(&mut self, candidate: u64) {
        if self.latest_candidate == Some(candidate) {
            self.latest_candidate = None;
        }
        self.release_ownership(candidate);
    }

    /// Apply preference and playback-state changes to a mounted candidate.
    pub fn refresh(&mut self, candidate: u64, can_show: bool, show_succeeds: bool) -> Vec<Effect> {
        if self.owner == Some(candidate) && !can_show {
            self.owner = None;
            return vec![Effect::Hide(candidate)];
        }
        if self.latest_candidate == Some(candidate) && can_show {
            return self.show_candidate(candidate, show_succeeds);
        }
        Vec::new()
    }

    pub fn is_owner(&self, candidate: u64) -> bool {
        self.owner == Some(candidate)
    }

    /// Whether the presented tab must yield its own scroll mini player. A
    /// player the user hid keeps its ownership so it can keep playing
    /// until its tab is revisited, but it must not stop the presented tab
    /// from docking.
    pub fn has_visible(&self, owner_dismissed: bool) -> bool {
        self.owner.is_some() && !owner_dismissed
    }

    /// Release a player that no longer presents its detached mini player.
    pub fn release_ownership(&mut self, candidate: u64) {
        if self.owner == Some(candidate) {
            self.owner = None;
        }
    }

    /// Remove an unmounted player from the coordinator.
    pub fn unregister(&mut self, candidate: u64) {
        if self.latest_candidate == Some(candidate) {
            self.latest_candidate = None;
        }
        self.release_ownership(candidate);
    }

    fn show_candidate(&mut self, candidate: u64, show_succeeds: bool) -> Vec<Effect> {
        if self.owner == Some(candidate) {
            return Vec::new();
        }
        let mut effects = Vec::new();
        if let Some(owner) = self.owner {
            effects.push(Effect::Hide(owner));
        }
        self.owner = Some(candidate);
        effects.push(Effect::Show(candidate));
        // A hidden tab that cannot measure its player stays inline, so it
        // must not keep ownership and stop the presented tab from docking
        // its own player.
        if !show_succeeds {
            self.owner = None;
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A candidate recording its show/hide calls, as in the JS test.
    #[derive(Default)]
    struct Candidate {
        calls: Vec<&'static str>,
        can_show: bool,
        dismissed: bool,
    }

    impl Candidate {
        fn new() -> Self {
            Self {
                can_show: true,
                ..Self::default()
            }
        }
    }

    fn apply(candidates: &mut [Candidate], effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Show(id) => candidates[id as usize].calls.push("show"),
                Effect::Hide(id) => candidates[id as usize].calls.push("hide"),
            }
        }
    }

    #[test]
    fn only_the_most_recently_left_tab_owns_the_mini_player() {
        let mut coordinator = CrossTabMiniPlayer::new();
        let mut candidates = [Candidate::new(), Candidate::new()];
        let (first, second) = (0, 1);

        let effects = coordinator.mark_inactive(first, candidates[0].can_show, true);
        apply(&mut candidates, effects);
        assert!(coordinator.has_visible(candidates[0].dismissed));
        assert!(coordinator.is_owner(first));
        assert_eq!(candidates[0].calls, ["show"]);

        let effects = coordinator.mark_inactive(second, candidates[1].can_show, true);
        apply(&mut candidates, effects);
        assert!(!coordinator.is_owner(first));
        assert!(coordinator.is_owner(second));
        assert_eq!(candidates[0].calls, ["show", "hide"]);
        assert_eq!(candidates[1].calls, ["show"]);

        candidates[1].can_show = false;
        let effects = coordinator.refresh(second, candidates[1].can_show, true);
        apply(&mut candidates, effects);
        assert!(!coordinator.is_owner(second));
        assert_eq!(candidates[1].calls, ["show", "hide"]);

        candidates[1].can_show = true;
        let effects = coordinator.refresh(second, candidates[1].can_show, true);
        apply(&mut candidates, effects);
        assert!(coordinator.is_owner(second));
        assert_eq!(candidates[1].calls, ["show", "hide", "show"]);

        coordinator.mark_active(second);
        assert!(!coordinator.has_visible(false));
        assert!(!coordinator.is_owner(second));

        coordinator.unregister(first);
        coordinator.unregister(second);
    }

    #[test]
    fn a_hidden_mini_player_releases_its_ownership() {
        let mut coordinator = CrossTabMiniPlayer::new();
        coordinator.mark_inactive(0, true, true);
        assert!(coordinator.has_visible(false));

        coordinator.release_ownership(0);
        assert!(!coordinator.has_visible(false));
        assert!(!coordinator.is_owner(0));

        coordinator.unregister(0);
    }

    #[test]
    fn a_dismissed_mini_player_keeps_ownership_without_blocking() {
        let mut coordinator = CrossTabMiniPlayer::new();
        let mut player = Candidate::new();
        coordinator.mark_inactive(0, player.can_show, true);
        player.dismissed = true;
        assert!(coordinator.is_owner(0));
        assert!(!coordinator.has_visible(player.dismissed));

        coordinator.unregister(0);
    }
}
