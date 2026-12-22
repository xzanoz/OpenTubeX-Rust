//! Port of `src/renderer/components/FtBlockedItem/FtBlockedItem.vue`.
//!
//! Caller boundary: rendering the slot, the reveal button, i18n, Vue's
//! watcher/`nextTick`, the session-wide `revealedBlockedItems` set from
//! `helpers/blockedItems`, and moving keyboard focus into the revealed
//! content stay with the caller. This module keeps the pure state logic:
//! whether the item is covered, what a blocked-flag change does to a
//! previous reveal, and what revealing records. There is no JS unit test
//! for this component; the tests below follow the source branches.

/// What the template renders for an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockedItemRender {
    /// Not blocked: the slot renders bare.
    BareSlot,
    /// Blocked and covered: inert, `aria-hidden="true"`, reveal button shown.
    Covered,
    /// Blocked but revealed: content interactive, no reveal button.
    Revealed,
}

/// The component's reveal state: `revealedHere` plus whether the session
/// set already holds this item's reveal key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockedItemState {
    pub revealed_here: bool,
    pub revealed_in_session: bool,
}

impl BlockedItemState {
    /// The `covered` computed: covered unless revealed here, or revealed
    /// earlier in the session under a non-null reveal key.
    pub fn covered(self, has_reveal_key: bool) -> bool {
        !self.revealed_here && (!has_reveal_key || !self.revealed_in_session)
    }

    pub fn render(self, blocked: bool, has_reveal_key: bool) -> BlockedItemRender {
        if !blocked {
            BlockedItemRender::BareSlot
        } else if self.covered(has_reveal_key) {
            BlockedItemRender::Covered
        } else {
            BlockedItemRender::Revealed
        }
    }

    /// The watcher on `blocked`: an item blocked again (false -> true) is
    /// covered again, clearing both the local reveal and, when a reveal key
    /// exists, the session entry. Other transitions change nothing.
    /// Returns whether the caller must delete the reveal key from the
    /// session set.
    pub fn on_blocked_change(
        &mut self,
        blocked: bool,
        was_blocked: bool,
        has_reveal_key: bool,
    ) -> bool {
        if !blocked || was_blocked {
            return false;
        }
        self.revealed_here = false;
        if has_reveal_key {
            self.revealed_in_session = false;
            true
        } else {
            false
        }
    }

    /// `reveal()`: mark revealed here and, with a reveal key, in the
    /// session set. Returns whether the caller must add the key to the
    /// session set (and then focus the first focusable element inside).
    pub fn reveal(&mut self, has_reveal_key: bool) -> bool {
        self.revealed_here = true;
        if has_reveal_key {
            self.revealed_in_session = true;
            true
        } else {
            false
        }
    }
}

/// The reveal button's icon, as the template's `['fas', 'eye']`.
pub const REVEAL_ICON: [&str; 2] = ["fas", "eye"];

/// Selector the caller queries after reveal to keep keyboard focus inside
/// the item, copied from the source.
pub const FOCUS_AFTER_REVEAL_SELECTOR: &str =
    ":is(a[href], button:not([disabled]), [tabindex]):not([tabindex=\"-1\"])";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unblocked_item_renders_bare_slot() {
        let state = BlockedItemState::default();
        assert_eq!(state.render(false, false), BlockedItemRender::BareSlot);
        assert_eq!(state.render(false, true), BlockedItemRender::BareSlot);
    }

    #[test]
    fn blocked_item_starts_covered() {
        let state = BlockedItemState::default();
        assert!(state.covered(false));
        assert!(state.covered(true));
        assert_eq!(state.render(true, true), BlockedItemRender::Covered);
    }

    #[test]
    fn session_reveal_only_counts_with_a_key() {
        let state = BlockedItemState {
            revealed_here: false,
            revealed_in_session: true,
        };
        assert!(!state.covered(true));
        assert_eq!(state.render(true, true), BlockedItemRender::Revealed);
        // Without a key the session set is never consulted.
        assert!(state.covered(false));
    }

    #[test]
    fn reveal_without_key_stays_local() {
        let mut state = BlockedItemState::default();
        assert!(!state.reveal(false));
        assert!(state.revealed_here);
        assert!(!state.revealed_in_session);
        assert_eq!(state.render(true, false), BlockedItemRender::Revealed);
    }

    #[test]
    fn reveal_with_key_records_session_entry() {
        let mut state = BlockedItemState::default();
        assert!(state.reveal(true));
        assert!(state.revealed_here);
        assert!(state.revealed_in_session);
    }

    #[test]
    fn reblocking_covers_again_and_clears_session() {
        let mut state = BlockedItemState {
            revealed_here: true,
            revealed_in_session: true,
        };
        assert!(state.on_blocked_change(true, false, true));
        assert_eq!(state, BlockedItemState::default());
        assert_eq!(state.render(true, true), BlockedItemRender::Covered);
    }

    #[test]
    fn reblocking_without_key_only_clears_local() {
        let mut state = BlockedItemState {
            revealed_here: true,
            revealed_in_session: true,
        };
        assert!(!state.on_blocked_change(true, false, false));
        assert!(!state.revealed_here);
        assert!(state.revealed_in_session);
    }

    #[test]
    fn other_transitions_change_nothing() {
        let mut state = BlockedItemState {
            revealed_here: true,
            revealed_in_session: true,
        };
        // Unblocking and staying blocked both leave the reveal alone.
        assert!(!state.on_blocked_change(false, true, true));
        assert!(!state.on_blocked_change(true, true, true));
        assert!(!state.on_blocked_change(false, false, true));
        assert!(state.revealed_here);
        assert!(state.revealed_in_session);
    }

    #[test]
    fn reveal_affordances_match_template() {
        assert_eq!(REVEAL_ICON, ["fas", "eye"]);
        assert!(FOCUS_AFTER_REVEAL_SELECTOR.contains("a[href]"));
        assert!(FOCUS_AFTER_REVEAL_SELECTOR.ends_with(":not([tabindex=\"-1\"])"));
    }
}
