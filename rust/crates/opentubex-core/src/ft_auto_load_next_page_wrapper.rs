//! Port of `src/renderer/components/FtAutoLoadNextPageWrapper.vue`
//! (pure logic).
//!
//! Caller boundary: the Intersection Observer (`vVisibility`), reading
//! the `generalAutoLoadMorePaginatedItemsEnabled` store getter,
//! rendering `FtLoader`/the slot, `nextTick`, and all DOM focus work
//! stay with the caller. This module decides when the loader replaces
//! the slot, when a visibility change emits `load-next-page`, and when
//! focus is handed back to the slot. There is no JS unit test for this
//! component; the tests below follow the source branches.

pub const DEFAULT_LOADING: bool = false;
pub const DEFAULT_PAUSED: bool = false;

/// i18n key of the loader label.
pub const LOADER_LABEL_KEY: &str = "Global.Loading More";

/// The observer fires only once the sentinel intersects the viewport
/// bottom edge.
pub const ROOT_MARGIN: &str = "0% 0% 0% 0%";

/// Selector for the first focusable element focus returns to.
pub const FOCUSABLE_SELECTOR: &str = "button, [href], [tabindex]:not([tabindex=\"-1\"])";

/// The template shows the loader while loading, or while automatic
/// loading is enabled and not paused (the slot, with its manual
/// request control, shows otherwise).
pub fn shows_loader(loading: bool, auto_load_enabled: bool, paused: bool) -> bool {
    loading || (auto_load_enabled && !paused)
}

/// `observeVisibilityOptions` is the observer options only while
/// automatic loading is enabled and not paused, and `false` otherwise.
pub fn observes_visibility(auto_load_enabled: bool, paused: bool) -> bool {
    auto_load_enabled && !paused
}

/// The observer callback also fires when the sentinel becomes hidden;
/// only a visible sentinel requests the next page. The caller only
/// registers the callback when [`observes_visibility`] holds, but the
/// guard is kept here so the decision is complete in one place.
pub fn should_emit_load_next_page(auto_load_enabled: bool, paused: bool, is_visible: bool) -> bool {
    observes_visibility(auto_load_enabled, paused) && is_visible
}

/// Focus hand-back across the loader replacing the slot: the watcher
/// remembers whether the slot held focus when loading started, and
/// once loading ends (after the caller's `nextTick`) focus returns to
/// the slot's first focusable element unless focus already landed
/// somewhere other than the document body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FocusRestore {
    had_focus: bool,
}

impl FocusRestore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loading started: record `root.contains(document.activeElement)`.
    /// A missing root or active element records `false`, matching the
    /// original's `?? false`.
    pub fn on_loading_started(&mut self, root_contains_active_element: bool) {
        self.had_focus = root_contains_active_element;
    }

    /// Loading ended and the slot is back. `active_element_is_body_or_none`
    /// is the caller's post-`nextTick` check
    /// `!document.activeElement || document.activeElement === document.body`.
    /// Returns whether the caller should focus the element matching
    /// [`FOCUSABLE_SELECTOR`]. The remembered focus is consumed either
    /// way, as in the original.
    pub fn on_loading_ended(&mut self, active_element_is_body_or_none: bool) -> bool {
        if !self.had_focus {
            return false;
        }
        self.had_focus = false;
        active_element_is_body_or_none
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_shows_while_loading_or_auto_loading() {
        assert!(shows_loader(true, false, false));
        assert!(shows_loader(true, true, true));
        assert!(shows_loader(false, true, false));
        assert!(!shows_loader(false, true, true));
        assert!(!shows_loader(false, false, false));
    }

    #[test]
    fn visibility_observed_only_when_auto_and_not_paused() {
        assert!(observes_visibility(true, false));
        assert!(!observes_visibility(true, true));
        assert!(!observes_visibility(false, false));
    }

    #[test]
    fn next_page_requested_only_when_sentinel_visible() {
        assert!(should_emit_load_next_page(true, false, true));
        // The callback also fires when hidden; that requests nothing.
        assert!(!should_emit_load_next_page(true, false, false));
        assert!(!should_emit_load_next_page(true, true, true));
        assert!(!should_emit_load_next_page(false, false, true));
    }

    #[test]
    fn focus_returns_only_if_slot_had_it() {
        let mut restore = FocusRestore::new();
        restore.on_loading_started(true);
        assert!(restore.on_loading_ended(true));
        // Consumed: a second end without a new start does nothing.
        assert!(!restore.on_loading_ended(true));

        let mut restore = FocusRestore::new();
        restore.on_loading_started(false);
        assert!(!restore.on_loading_ended(true));
    }

    #[test]
    fn focus_not_stolen_from_another_element() {
        let mut restore = FocusRestore::new();
        restore.on_loading_started(true);
        assert!(!restore.on_loading_ended(false));
        // Still consumed even though focus was not restored.
        assert!(!restore.on_loading_ended(true));
    }
}
