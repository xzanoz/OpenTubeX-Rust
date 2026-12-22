//! Android predictive Back gesture, ported from
//! `src/renderer/helpers/androidBackGesture.js`. The unit tests below
//! mirror `tests/unit/android-back-gesture.test.mjs`.
//!
//! The caller owns the DOM, animations and navigation: it keeps the
//! previews themselves (registered here by tab ID or element identity),
//! tries to begin them, and executes the [`GestureEffect`]s the handler
//! returns, reporting each awaited finish or Back through
//! [`AndroidBackGestureHandler::settled`] or
//! [`AndroidBackGestureHandler::failed`].

use std::collections::HashMap;
use std::hash::Hash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidBackEdge {
    Left,
    Right,
    None,
}

/// Finish from the held position; reversing at zero would replay from
/// the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettleAction {
    Play,
    Reverse,
    Nothing,
}

pub fn settle_android_back_animation(commit: bool, current_time: f64) -> SettleAction {
    if !commit && current_time == 0.0 {
        SettleAction::Nothing
    } else if commit {
        SettleAction::Play
    } else {
        SettleAction::Reverse
    }
}

/// Previews and page factories registered by key: a tab ID for players
/// and pages, an element identity for sheets and views (the JS WeakMaps
/// become caller-assigned IDs). Registering returns a token; removing
/// with an old token cannot remove a replacement.
#[derive(Debug)]
pub struct AndroidBackRegistry<K, V> {
    entries: HashMap<K, (u64, V)>,
    next_token: u64,
}

impl<K: Eq + Hash, V> Default for AndroidBackRegistry<K, V> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            next_token: 0,
        }
    }
}

impl<K: Eq + Hash, V> AndroidBackRegistry<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, key: K, value: V) -> u64 {
        self.next_token += 1;
        self.entries.insert(key, (self.next_token, value));
        self.next_token
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|(_, value)| value)
    }

    pub fn unregister(&mut self, key: &K, token: u64) {
        if self.entries.get(key).is_some_and(|(t, _)| *t == token) {
            self.entries.remove(key);
        }
    }
}

/// Use the first preview that can begin; the rest keep their ordinary
/// Back. Candidates are indices into the caller's preview list, where a
/// missing preview's `begin` simply returns false.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CombinedAndroidBackPreviews {
    active: Option<usize>,
}

impl CombinedAndroidBackPreviews {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(
        &mut self,
        count: usize,
        edge: AndroidBackEdge,
        mut begin: impl FnMut(usize, AndroidBackEdge) -> bool,
    ) -> bool {
        self.active = (0..count).find(|&index| begin(index, edge));
        self.active.is_some()
    }

    /// The preview to update, if one began.
    pub fn update(&self) -> Option<usize> {
        self.active
    }

    /// The preview to finish, if one began.
    pub fn finish(&self) -> Option<usize> {
        self.active
    }

    /// The preview to cancel, if one began.
    pub fn cancel(&self) -> Option<usize> {
        self.active
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GesturePhase {
    Start { edge: AndroidBackEdge },
    Progress { progress: f64, drag: Option<f64> },
    Commit,
    Cancel,
}

/// Work for the caller, in order. `FinishPreview` and `Back` are
/// awaited: report completion before handling further effects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GestureEffect {
    CancelPreview,
    UpdatePreview { progress: f64, drag: f64 },
    FinishPreview { commit: bool },
    Back,
}

/// Keep the selected action for the whole gesture. Cancel never invokes
/// Back; button navigation (a commit without a start) uses the normal
/// handler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidBackGestureHandler {
    preview: bool,
    finishing: bool,
    disposed: bool,
    pending_commits: usize,
}

impl AndroidBackGestureHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// `begin_preview` is only called on a start that may select a
    /// preview; it reports whether the candidate began.
    pub fn handle(
        &mut self,
        phase: GesturePhase,
        begin_preview: impl FnOnce(AndroidBackEdge) -> bool,
    ) -> Vec<GestureEffect> {
        if self.disposed {
            return Vec::new();
        }
        if self.finishing {
            // A later press must act on the layer/history after the
            // current action.
            if phase == GesturePhase::Commit {
                self.pending_commits += 1;
            }
            return Vec::new();
        }
        match phase {
            GesturePhase::Start { edge } => {
                let mut effects = Vec::new();
                if self.preview {
                    effects.push(GestureEffect::CancelPreview);
                    self.preview = false;
                }
                self.preview = begin_preview(edge);
                effects
            }
            GesturePhase::Progress { progress, drag } => {
                if self.preview {
                    // Progress eases out. Drag is how far the finger
                    // moved across the page.
                    vec![GestureEffect::UpdatePreview {
                        progress: progress.clamp(0.0, 1.0),
                        drag: drag.unwrap_or(progress).clamp(0.0, 1.0),
                    }]
                } else {
                    Vec::new()
                }
            }
            GesturePhase::Commit | GesturePhase::Cancel => {
                self.finishing = true;
                if self.preview {
                    vec![GestureEffect::FinishPreview {
                        commit: phase == GesturePhase::Commit,
                    }]
                } else if phase == GesturePhase::Commit {
                    vec![GestureEffect::Back]
                } else {
                    // Nothing to finish; settle right away.
                    self.finishing = false;
                    Vec::new()
                }
            }
        }
    }

    /// The awaited finish or Back completed. Queued commits run one at
    /// a time, each reported through here again.
    pub fn settled(&mut self) -> Vec<GestureEffect> {
        if !self.finishing {
            return Vec::new();
        }
        if !self.disposed && self.pending_commits > 0 {
            self.pending_commits -= 1;
            return vec![GestureEffect::Back];
        }
        self.preview = false;
        self.finishing = false;
        self.pending_commits = 0;
        Vec::new()
    }

    /// The awaited finish or Back failed: queued commits are dropped
    /// and later gestures are not left locked. The caller propagates
    /// the error itself.
    pub fn failed(&mut self) {
        self.preview = false;
        self.finishing = false;
        self.pending_commits = 0;
    }

    pub fn dispose(&mut self) -> Vec<GestureEffect> {
        self.disposed = true;
        if self.preview {
            self.preview = false;
            vec![GestureEffect::CancelPreview]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(handler: &mut AndroidBackGestureHandler, available: bool) -> Vec<GestureEffect> {
        handler.handle(
            GesturePhase::Start {
                edge: AndroidBackEdge::None,
            },
            |_| available,
        )
    }

    fn progress(handler: &mut AndroidBackGestureHandler, progress: f64) -> Vec<GestureEffect> {
        handler.handle(
            GesturePhase::Progress {
                progress,
                drag: None,
            },
            |_| unreachable!(),
        )
    }

    #[test]
    fn predictive_cancellation_restores_the_preview_without_navigating() {
        let mut handler = AndroidBackGestureHandler::new();
        assert!(start(&mut handler, true).is_empty());
        assert_eq!(
            progress(&mut handler, 0.35),
            [GestureEffect::UpdatePreview {
                progress: 0.35,
                drag: 0.35
            }]
        );
        progress(&mut handler, 0.1);
        assert_eq!(
            handler.handle(GesturePhase::Cancel, |_| unreachable!()),
            [GestureEffect::FinishPreview { commit: false }]
        );
        assert!(handler.settled().is_empty());
    }

    #[test]
    fn later_back_presses_wait_for_the_current_gesture_to_settle() {
        let mut handler = AndroidBackGestureHandler::new();
        start(&mut handler, true);
        assert_eq!(
            progress(&mut handler, 1.2),
            [GestureEffect::UpdatePreview {
                progress: 1.0,
                drag: 1.0
            }]
        );
        assert_eq!(
            handler.handle(GesturePhase::Commit, |_| unreachable!()),
            [GestureEffect::FinishPreview { commit: true }]
        );
        assert!(handler
            .handle(GesturePhase::Commit, |_| unreachable!())
            .is_empty());
        assert!(progress(&mut handler, 0.5).is_empty());
        assert_eq!(handler.settled(), [GestureEffect::Back]);
        assert!(handler.settled().is_empty());
    }

    #[test]
    fn ordinary_back_handles_buttons_and_unavailable_destinations() {
        let mut handler = AndroidBackGestureHandler::new();
        assert_eq!(
            handler.handle(GesturePhase::Commit, |_| unreachable!()),
            [GestureEffect::Back]
        );
        handler.settled();
        start(&mut handler, false);
        assert!(handler
            .handle(GesturePhase::Cancel, |_| unreachable!())
            .is_empty());
        start(&mut handler, false);
        assert_eq!(
            handler.handle(GesturePhase::Commit, |_| unreachable!()),
            [GestureEffect::Back]
        );
    }

    #[test]
    fn back_pressed_while_cancellation_restores_runs_after_restoration() {
        let mut handler = AndroidBackGestureHandler::new();
        start(&mut handler, true);
        handler.handle(GesturePhase::Cancel, |_| unreachable!());
        handler.handle(GesturePhase::Commit, |_| unreachable!());
        handler.handle(GesturePhase::Commit, |_| unreachable!());
        assert_eq!(handler.settled(), [GestureEffect::Back]);
        assert_eq!(handler.settled(), [GestureEffect::Back]);
        assert!(handler.settled().is_empty());
    }

    #[test]
    fn teardown_discards_queued_presses_and_cancels_a_held_gesture() {
        let mut handler = AndroidBackGestureHandler::new();
        start(&mut handler, true);
        handler.handle(GesturePhase::Commit, |_| unreachable!());
        handler.handle(GesturePhase::Commit, |_| unreachable!());
        assert_eq!(handler.dispose(), [GestureEffect::CancelPreview]);
        assert!(handler.settled().is_empty());

        let mut handler = AndroidBackGestureHandler::new();
        start(&mut handler, true);
        assert_eq!(handler.dispose(), [GestureEffect::CancelPreview]);
        assert!(handler
            .handle(GesturePhase::Commit, |_| unreachable!())
            .is_empty());
    }

    #[test]
    fn a_failed_handoff_does_not_leave_subsequent_gestures_locked() {
        let mut handler = AndroidBackGestureHandler::new();
        start(&mut handler, true);
        handler.handle(GesturePhase::Commit, |_| unreachable!());
        handler.failed();
        assert_eq!(
            handler.handle(GesturePhase::Commit, |_| unreachable!()),
            [GestureEffect::Back]
        );
    }

    #[test]
    fn retained_players_are_selected_by_tab_and_old_unmount_cannot_remove_replacement() {
        let mut players = AndroidBackRegistry::new();
        let remove_first = players.register("one", "first");
        let remove_second = players.register("one", "second");
        let remove_other = players.register("two", "first");
        players.unregister(&"one", remove_first);
        assert_eq!(players.get(&"one"), Some(&"second"));
        assert_eq!(players.get(&"two"), Some(&"first"));
        players.unregister(&"one", remove_second);
        players.unregister(&"two", remove_other);
        assert_eq!(players.get(&"one"), None);
    }

    #[test]
    fn combined_previews_use_the_first_that_can_begin() {
        let mut calls = Vec::new();
        let mut combined = CombinedAndroidBackPreviews::new();
        let began = combined.begin(3, AndroidBackEdge::Left, |index, _| {
            calls.push(index);
            index == 2
        });
        assert!(began);
        assert_eq!(calls, [0, 1, 2]);
        assert_eq!(combined.update(), Some(2));
        assert_eq!(combined.finish(), Some(2));
        assert!(!CombinedAndroidBackPreviews::new().begin(1, AndroidBackEdge::None, |_, _| false));
    }

    #[test]
    fn settling_reverses_from_the_held_position() {
        assert_eq!(
            settle_android_back_animation(false, 0.0),
            SettleAction::Nothing
        );
        assert_eq!(
            settle_android_back_animation(false, 90.0),
            SettleAction::Reverse
        );
        assert_eq!(settle_android_back_animation(true, 0.0), SettleAction::Play);
    }
}
