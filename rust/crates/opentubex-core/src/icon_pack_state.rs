//! The active icon pack, ported from
//! `src/renderer/icons/iconPackState.js`. The packs themselves are the
//! ones `tests/unit/icon-packs.test.mjs` checks the bundles for.
//!
//! Loading a pack's bundle, `localStorage` and the reactive current pack
//! stay with the caller: it reads and writes [`STARTUP_ICON_PACK_KEY`],
//! starts the load [`IconPackState::begin_load`] numbers, and reports how
//! it ended to [`IconPackState::finish_load`], remembering the pack that
//! applied so the next launch can start loading its bundle before the
//! settings datastore finishes reading.

/// The icon packs the renderer can use, in their usual order.
pub const ICON_PACKS: [&str; 2] = ["material", "remix"];

/// The pack a fresh start uses, and the one an unknown saved value falls
/// back to.
pub const DEFAULT_ICON_PACK: &str = "material";

/// Where the active pack is remembered for the next launch.
pub const STARTUP_ICON_PACK_KEY: &str = "opentubex-startup-icon-pack";

/// Whether a value names an icon pack.
pub fn is_icon_pack(pack: Option<&str>) -> bool {
    pack.is_some_and(|pack| ICON_PACKS.contains(&pack))
}

/// The pack to preload at startup: the remembered one, or the default
/// when nothing valid was remembered (including when storage was
/// unavailable, which the caller reports as `None`).
pub fn startup_icon_pack(saved: Option<&str>) -> &'static str {
    ICON_PACKS
        .iter()
        .copied()
        .find(|pack| Some(*pack) == saved)
        .unwrap_or(DEFAULT_ICON_PACK)
}

/// The value to remember for the next launch, or `None` to remember
/// nothing: an unknown pack is never stored.
pub fn startup_pack_to_remember(pack: &str) -> Option<&str> {
    is_icon_pack(Some(pack)).then_some(pack)
}

/// How a pack load ended, from the caller's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadOutcome {
    /// The pack became the active selection.
    Applied,
    /// A newer selection started meanwhile, so this one changed nothing.
    Superseded,
    /// The pack could not load (or names no pack), and the active
    /// selection stayed.
    Failed,
}

/// The active pack and the sequence that orders overlapping selections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPackState {
    current: &'static str,
    selection_sequence: u64,
}

impl Default for IconPackState {
    fn default() -> Self {
        Self::new()
    }
}

impl IconPackState {
    pub fn new() -> Self {
        Self {
            current: DEFAULT_ICON_PACK,
            selection_sequence: 0,
        }
    }

    /// The active pack.
    pub fn current(&self) -> &'static str {
        self.current
    }

    /// Start loading a pack: the sequence number to report back with, or
    /// `None` when the pack names nothing, which fails at once and does
    /// not supersede a load already running.
    pub fn begin_load(&mut self, pack: &str) -> Option<u64> {
        if !is_icon_pack(Some(pack)) {
            return None;
        }
        self.selection_sequence += 1;
        Some(self.selection_sequence)
    }

    /// A load ended. On success the newest selection applies and is
    /// remembered for the next launch; a superseded one changes nothing,
    /// whether it loaded or failed. A failed newest selection keeps the
    /// active pack. Returns the outcome and the pack to remember, if any.
    pub fn finish_load(
        &mut self,
        pack: &'static str,
        sequence: u64,
        loaded: bool,
    ) -> (LoadOutcome, Option<&'static str>) {
        if sequence != self.selection_sequence {
            return (LoadOutcome::Superseded, None);
        }
        if !loaded {
            return (LoadOutcome::Failed, None);
        }
        self.current = pack;
        (LoadOutcome::Applied, Some(pack))
    }

    /// Whether a load's outcome means the pack became the active
    /// selection, as `setIconPack` reports.
    pub fn became_active(outcome: LoadOutcome) -> bool {
        outcome == LoadOutcome::Applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_packs_are_packs() {
        assert!(is_icon_pack(Some("material")));
        assert!(is_icon_pack(Some("remix")));
        for pack in [None, Some(""), Some("Material"), Some("fontawesome")] {
            assert!(!is_icon_pack(pack), "{pack:?}");
        }
    }

    #[test]
    fn startup_preloads_the_remembered_pack_or_the_default() {
        assert_eq!(startup_icon_pack(Some("remix")), "remix");
        assert_eq!(startup_icon_pack(Some("material")), "material");
        assert_eq!(startup_icon_pack(None), "material");
        assert_eq!(startup_icon_pack(Some("unknown")), "material");
    }

    #[test]
    fn only_a_known_pack_is_remembered() {
        assert_eq!(startup_pack_to_remember("remix"), Some("remix"));
        assert_eq!(startup_pack_to_remember("unknown"), None);
    }

    #[test]
    fn a_loaded_pack_applies_and_is_remembered() {
        let mut state = IconPackState::new();
        assert_eq!(state.current(), "material");
        let sequence = state.begin_load("remix").unwrap();
        let (outcome, remember) = state.finish_load("remix", sequence, true);
        assert_eq!(outcome, LoadOutcome::Applied);
        assert!(IconPackState::became_active(outcome));
        assert_eq!(remember, Some("remix"));
        assert_eq!(state.current(), "remix");
    }

    #[test]
    fn a_failed_load_keeps_the_active_pack() {
        let mut state = IconPackState::new();
        let sequence = state.begin_load("remix").unwrap();
        let (outcome, remember) = state.finish_load("remix", sequence, false);
        assert_eq!(outcome, LoadOutcome::Failed);
        assert!(!IconPackState::became_active(outcome));
        assert_eq!(remember, None);
        assert_eq!(state.current(), "material");
    }

    #[test]
    fn a_newer_selection_supersedes_an_older_one() {
        let mut state = IconPackState::new();
        let older = state.begin_load("remix").unwrap();
        let newer = state.begin_load("material").unwrap();
        // The older load finishing, either way, changes nothing.
        assert_eq!(
            state.finish_load("remix", older, true),
            (LoadOutcome::Superseded, None)
        );
        assert_eq!(state.current(), "material");
        assert_eq!(
            state.finish_load("material", newer, true).0,
            LoadOutcome::Applied
        );

        let older = state.begin_load("remix").unwrap();
        let _newer = state.begin_load("material").unwrap();
        assert_eq!(
            state.finish_load("remix", older, false).0,
            LoadOutcome::Superseded
        );
    }

    #[test]
    fn an_unknown_pack_fails_without_superseding() {
        let mut state = IconPackState::new();
        let sequence = state.begin_load("remix").unwrap();
        assert_eq!(state.begin_load("unknown"), None);
        assert_eq!(
            state.finish_load("remix", sequence, true).0,
            LoadOutcome::Applied
        );
        assert_eq!(state.current(), "remix");
    }
}
