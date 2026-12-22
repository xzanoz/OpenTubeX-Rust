//! Port of `src/main/pictureInPictureIcon.js`.
//!
//! No JS unit test covers this module directly, so the tests below follow
//! the branches of the source. Caller boundary: finding the native
//! window, setting its icon, waiting between attempts, and logging
//! failures stay with the caller (Electron/native code); this module
//! tracks which showing is current and which windows are visible, and
//! tells the caller what to do at each step of the retry loop.

pub const FIND_ATTEMPTS: usize = 10;
pub const FIND_INTERVAL_MS: u64 = 100;

/// What the caller does before a find attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeforeAttempt {
    /// Wait this long first (the window manager may list the window
    /// only once it handled the mapping), then find.
    WaitThenFind {
        wait_ms: u64,
    },
    Find,
    /// This showing was hidden or replaced, or the attempts ran out.
    Stop,
}

/// What the caller does with a find attempt's outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindOutcome<Handle> {
    /// No window yet; try the next attempt.
    Retry,
    /// Recorded as visible; apply the icon to this handle.
    Apply(Handle),
    /// This showing was hidden or replaced while finding.
    Stop,
}

/// Tracks the visible Picture-in-Picture window of each owner (the web
/// contents that opened it) and the latest showing of each.
pub struct PictureInPictureIcon<Owner, Handle> {
    visible: Vec<(Owner, Handle)>,
    showings: Vec<(Owner, u64)>,
    next_showing: u64,
}

impl<Owner, Handle> Default for PictureInPictureIcon<Owner, Handle> {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            showings: Vec::new(),
            next_showing: 0,
        }
    }
}

impl<Owner: Eq, Handle: Clone + Eq> PictureInPictureIcon<Owner, Handle> {
    pub fn new() -> Self {
        Self {
            visible: Vec::new(),
            showings: Vec::new(),
            next_showing: 0,
        }
    }

    /// Starts a showing for `owner`, replacing any earlier one, and
    /// returns its token for the attempt calls.
    pub fn shown(&mut self, owner: Owner) -> u64 {
        self.next_showing += 1;
        let showing = self.next_showing;
        match self.showings.iter_mut().find(|(known, _)| *known == owner) {
            Some((_, current)) => *current = showing,
            None => self.showings.push((owner, showing)),
        }
        showing
    }

    fn is_current(&self, owner: &Owner, showing: u64) -> bool {
        self.showings
            .iter()
            .any(|(known, current)| known == owner && *current == showing)
    }

    /// The step before attempt `attempt` (0-based) of a showing.
    pub fn before_attempt(&self, owner: &Owner, showing: u64, attempt: usize) -> BeforeAttempt {
        if attempt >= FIND_ATTEMPTS || !self.is_current(owner, showing) {
            return BeforeAttempt::Stop;
        }
        if attempt > 0 {
            BeforeAttempt::WaitThenFind {
                wait_ms: FIND_INTERVAL_MS,
            }
        } else {
            BeforeAttempt::Find
        }
    }

    /// Records a find attempt's result. `None` is "no window yet".
    pub fn found(
        &mut self,
        owner: Owner,
        showing: u64,
        handle: Option<Handle>,
    ) -> FindOutcome<Handle> {
        if !self.is_current(&owner, showing) {
            return FindOutcome::Stop;
        }
        let Some(handle) = handle else {
            return FindOutcome::Retry;
        };
        match self.visible.iter_mut().find(|(known, _)| *known == owner) {
            Some((_, current)) => *current = handle.clone(),
            None => self.visible.push((owner, handle.clone())),
        }
        FindOutcome::Apply(handle)
    }

    /// A find attempt failed; the original logs and gives up on this
    /// showing. Returns whether the showing was still current.
    pub fn find_failed(&self, owner: &Owner, showing: u64) -> bool {
        self.is_current(owner, showing)
    }

    pub fn hidden(&mut self, owner: &Owner) {
        self.showings.retain(|(known, _)| known != owner);
        self.visible.retain(|(known, _)| known != owner);
    }

    /// The distinct visible handles, in the order their owners first
    /// showed, for applying a newly selected icon.
    pub fn refresh_handles(&self) -> Vec<Handle> {
        let mut handles: Vec<Handle> = Vec::new();
        for (_, handle) in &self.visible {
            if !handles.contains(handle) {
                handles.push(handle.clone());
            }
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attempts_wait_between_tries_and_stop_at_the_limit() {
        let mut icon = PictureInPictureIcon::<&str, u64>::new();
        let showing = icon.shown("owner");
        assert_eq!(
            icon.before_attempt(&"owner", showing, 0),
            BeforeAttempt::Find
        );
        assert_eq!(
            icon.before_attempt(&"owner", showing, 1),
            BeforeAttempt::WaitThenFind { wait_ms: 100 }
        );
        assert_eq!(
            icon.before_attempt(&"owner", showing, FIND_ATTEMPTS - 1),
            BeforeAttempt::WaitThenFind { wait_ms: 100 }
        );
        assert_eq!(
            icon.before_attempt(&"owner", showing, FIND_ATTEMPTS),
            BeforeAttempt::Stop
        );
    }

    #[test]
    fn a_found_window_is_recorded_and_applied() {
        let mut icon = PictureInPictureIcon::<&str, u64>::new();
        let showing = icon.shown("owner");
        assert_eq!(icon.found("owner", showing, None), FindOutcome::Retry);
        assert_eq!(icon.found("owner", showing, Some(7)), FindOutcome::Apply(7));
        assert_eq!(icon.refresh_handles(), vec![7]);
    }

    #[test]
    fn hiding_or_reshowing_stales_the_earlier_showing() {
        let mut icon = PictureInPictureIcon::<&str, u64>::new();
        let first = icon.shown("owner");
        icon.hidden(&"owner");
        assert_eq!(icon.before_attempt(&"owner", first, 0), BeforeAttempt::Stop);
        assert_eq!(icon.found("owner", first, Some(7)), FindOutcome::Stop);
        assert!(!icon.find_failed(&"owner", first));

        let second = icon.shown("owner");
        let third = icon.shown("owner");
        assert_ne!(second, third);
        assert_eq!(
            icon.before_attempt(&"owner", second, 1),
            BeforeAttempt::Stop
        );
        assert_eq!(
            icon.before_attempt(&"owner", third, 1),
            BeforeAttempt::WaitThenFind { wait_ms: 100 }
        );
    }

    #[test]
    fn refresh_applies_once_per_distinct_visible_window() {
        let mut icon = PictureInPictureIcon::<&str, u64>::new();
        for (owner, handle) in [("a", 7), ("b", 7), ("c", 9)] {
            let showing = icon.shown(owner);
            assert_eq!(
                icon.found(owner, showing, Some(handle)),
                FindOutcome::Apply(handle)
            );
        }
        assert_eq!(icon.refresh_handles(), vec![7, 9]);
        // Re-showing an owner keeps its place but takes the new handle.
        let showing = icon.shown("a");
        icon.found("a", showing, Some(9));
        assert_eq!(icon.refresh_handles(), vec![9, 7]);
        icon.hidden(&"b");
        icon.hidden(&"c");
        assert_eq!(icon.refresh_handles(), vec![9]);
    }
}
