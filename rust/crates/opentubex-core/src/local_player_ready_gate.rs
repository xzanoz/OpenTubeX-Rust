//! The player-script readiness gate of a video load, ported from
//! `ensurePlayerReady` inside `loadLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`. Loading the script itself is
//! already ported in `local_player_script_load`.
//!
//! Caller boundary: the player script, its loading promise, and the
//! session stay with the caller, which loads the script when this
//! gate says so, assigns it to the session when told to, and reports
//! each attempt's outcome back. There is no direct JavaScript unit
//! test for this gate, so the tests follow the source branches.

/// What one `ensurePlayerReady` call does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnsureAction {
    /// Start loading the script. Script setup and `/next` only depend
    /// on the HTML session, so the load starts them together, and the
    /// first call happens eagerly, before anything needs the script.
    StartLoad,
    /// A load is already running; share its promise.
    JoinLoad,
    /// The script is ready; the kept promise is already resolved.
    AlreadyReady,
    /// A player was already loaded (the direct and IP-block paths
    /// bring one), so `player ??= await loadPlayerScript(...)` skips
    /// the load and only the session assignment remains.
    AssignExisting,
}

/// The gate's state: the memoized `playerReady` promise, and whether
/// a player object exists yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerReadyGate {
    state: GateState,
    has_player: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GateState {
    #[default]
    Idle,
    Loading,
    Ready,
}

impl PlayerReadyGate {
    /// A load whose session may already carry a player.
    pub fn new(has_player: bool) -> Self {
        PlayerReadyGate {
            state: GateState::Idle,
            has_player,
        }
    }

    pub fn has_player(&self) -> bool {
        self.has_player
    }

    pub fn is_ready(&self) -> bool {
        self.state == GateState::Ready
    }

    /// One `ensurePlayerReady` call.
    pub fn ensure(&mut self) -> EnsureAction {
        match self.state {
            GateState::Loading => EnsureAction::JoinLoad,
            GateState::Ready => EnsureAction::AlreadyReady,
            GateState::Idle if self.has_player => {
                self.state = GateState::Ready;
                EnsureAction::AssignExisting
            }
            GateState::Idle => {
                self.state = GateState::Loading;
                EnsureAction::StartLoad
            }
        }
    }

    /// The load the gate started settled. On success the player now
    /// exists and is assigned to the session
    /// (`htmlExtracts.session.player = player`), and the promise is
    /// kept, so later calls are already ready. On failure the memo is
    /// cleared (`playerReady.catch(() => { playerReady = null })`), so
    /// the next caller that actually needs the script retries, and
    /// nothing is assigned. Returns whether to assign the player to
    /// the session.
    pub fn finish_load(&mut self, succeeded: bool) -> bool {
        if succeeded {
            self.has_player = true;
            self.state = GateState::Ready;
            true
        } else {
            self.state = GateState::Idle;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_call_starts_the_load_and_later_ones_join_it() {
        let mut gate = PlayerReadyGate::new(false);
        assert_eq!(gate.ensure(), EnsureAction::StartLoad);
        assert_eq!(gate.ensure(), EnsureAction::JoinLoad);
        assert!(!gate.is_ready());
        assert!(!gate.has_player());
    }

    #[test]
    fn a_successful_load_assigns_the_player_and_stays_ready() {
        let mut gate = PlayerReadyGate::new(false);
        assert_eq!(gate.ensure(), EnsureAction::StartLoad);
        assert!(gate.finish_load(true));
        assert!(gate.has_player());
        assert!(gate.is_ready());
        assert_eq!(gate.ensure(), EnsureAction::AlreadyReady);
        assert_eq!(gate.ensure(), EnsureAction::AlreadyReady);
    }

    #[test]
    fn a_failed_load_clears_the_memo_for_a_retry() {
        let mut gate = PlayerReadyGate::new(false);
        assert_eq!(gate.ensure(), EnsureAction::StartLoad);
        assert!(!gate.finish_load(false));
        assert!(!gate.has_player());
        assert!(!gate.is_ready());
        // The background attempt failed before a caller needed the
        // script, so the next ensure starts over instead of joining
        // the rejected promise.
        assert_eq!(gate.ensure(), EnsureAction::StartLoad);
        assert!(gate.finish_load(true));
        assert_eq!(gate.ensure(), EnsureAction::AlreadyReady);
    }

    #[test]
    fn an_existing_player_skips_the_load() {
        let mut gate = PlayerReadyGate::new(true);
        assert_eq!(gate.ensure(), EnsureAction::AssignExisting);
        assert!(gate.is_ready());
        assert_eq!(gate.ensure(), EnsureAction::AlreadyReady);
    }

    #[test]
    fn repeated_failures_keep_retrying() {
        let mut gate = PlayerReadyGate::new(false);
        for _ in 0..3 {
            assert_eq!(gate.ensure(), EnsureAction::StartLoad);
            assert!(!gate.finish_load(false));
        }
        assert_eq!(gate.ensure(), EnsureAction::StartLoad);
    }
}
