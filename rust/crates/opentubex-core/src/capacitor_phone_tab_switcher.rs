//! Port of the pure decisions in
//! `src/renderer/components/TopNav/CapacitorPhoneTabSwitcher.vue`,
//! the lazy-loading wrapper around the tab bar's switcher of the
//! same name.
//!
//! Caller boundary: the dynamic import, mounting, translations,
//! the store's tab list, the startup-splash wait, and the inner
//! switcher's swipe handling stay with the caller. This module
//! holds which of the wrapper's two faces renders, the load
//! promise's lifecycle, and how the exposed swipe calls delegate
//! before the inner component exists. There is no JavaScript unit
//! test for this component; the tests below follow the source
//! branches.

pub const FALLBACK_CLASS: &str = "capacitorPhoneTabSwitcher";
pub const FALLBACK_BUTTON_CLASS: &str = "capacitorPhoneTabSwitcherButton";
pub const COUNT_CLASS: &str = "capacitorPhoneTabCount";
/// Dialog the fallback button announces, before the real switcher
/// replaces it.
pub const DIALOG_ID: &str = "capacitor-phone-tab-dialog";
pub const FALLBACK_ICON: [&str; 2] = ["fas", "layer-group"];
/// Translation keys composing the fallback button's label; the
/// second is pluralized by the tab count.
pub const TITLE_KEY: &str = "Tab Organizer.Title";
pub const OPEN_TAB_COUNT_KEY: &str = "Tab Organizer.Open Tab Count";

/// Which face renders. The loaded switcher wins whenever it
/// exists, even when disabled (it receives `enabled` as a prop);
/// the fallback button shows only while loading and enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    LoadedSwitcher,
    FallbackButton,
    Nothing,
}

pub fn render_mode(switcher_loaded: bool, enabled: bool) -> RenderMode {
    if switcher_loaded {
        RenderMode::LoadedSwitcher
    } else if enabled {
        RenderMode::FallbackButton
    } else {
        RenderMode::Nothing
    }
}

/// The fallback button's label and title: the organizer title, a
/// colon, and the pluralized open-tab count. The count badge
/// itself is hidden from assistive technology.
pub fn trigger_label(title: &str, open_tab_count_label: &str) -> String {
    let mut label = String::from(title);
    label.push_str(": ");
    label.push_str(open_tab_count_label);
    label
}

/// The fallback button's fixed attributes: it announces a dialog
/// that is not expanded yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackButton {
    pub aria_haspopup: &'static str,
    pub aria_expanded: &'static str,
    pub aria_controls: &'static str,
}

pub const FALLBACK_BUTTON: FallbackButton = FallbackButton {
    aria_haspopup: "dialog",
    aria_expanded: "false",
    aria_controls: DIALOG_ID,
};

/// The load promise's lifecycle. One load is shared by every
/// caller until it settles; a failure clears it so the next call
/// retries, and unmounting neither cancels the load nor lets its
/// result be assigned, though the promise still resolves with the
/// component for whoever awaited it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LoadState {
    load_in_flight_or_done: bool,
    unmounted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadRequest {
    StartLoad,
    ReuseLoad,
}

impl LoadState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&mut self) -> LoadRequest {
        if self.load_in_flight_or_done {
            LoadRequest::ReuseLoad
        } else {
            self.load_in_flight_or_done = true;
            LoadRequest::StartLoad
        }
    }

    /// Whether the loaded component is assigned for rendering.
    /// The promise keeps its value either way, so later loads
    /// still reuse it.
    pub fn on_load_succeeded(&self) -> bool {
        !self.unmounted
    }

    /// A failure clears the promise and rethrows to the caller;
    /// background preloads swallow that throw themselves.
    pub fn on_load_failed(&mut self) {
        self.load_in_flight_or_done = false;
    }

    pub fn on_before_unmount(&mut self) {
        self.unmounted = true;
    }

    pub fn is_unmounted(&self) -> bool {
        self.unmounted
    }
}

/// Whether the `enabled` watcher preloads the switcher. It runs
/// immediately on mount and on every change, but only an enabled
/// value schedules anything, and the scheduled callback rechecks
/// unmounting after the startup splash hides. Disabling never
/// unloads.
pub fn preloads_on_enabled_change(enabled: bool) -> bool {
    enabled
}

pub fn preload_runs_after_splash(unmounted: bool) -> bool {
    !unmounted
}

/// How one exposed swipe call delegates. `begin` is the only call
/// that starts loading when the inner switcher is missing, and it
/// reports `false` then; the rest silently do nothing, and
/// `finish` reports the inner result or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeCall {
    Begin { committed: bool },
    Update,
    Finish,
    Resize,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDelegation {
    Delegate,
    StartLoadAndReportFalse,
    DoNothing,
}

pub fn swipe_delegation(call: SwipeCall, inner_swipe_present: bool) -> SwipeDelegation {
    if inner_swipe_present {
        SwipeDelegation::Delegate
    } else if matches!(call, SwipeCall::Begin { .. }) {
        SwipeDelegation::StartLoadAndReportFalse
    } else {
        SwipeDelegation::DoNothing
    }
}

/// The early click on the fallback button: wait for the switcher
/// to load and mount, then, only if its swipe begins committed,
/// finish it at once, uncancelled and forced open. A missing
/// switcher or a refused begin does nothing more. Load failures
/// propagate to the click handler.
pub fn early_click_finishes(inner_swipe_present: bool, begin_result: bool) -> bool {
    inner_swipe_present && begin_result
}

/// The arguments that forced finish is called with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarlyFinish {
    pub elapsed: u64,
    pub cancelled: bool,
    pub force_open: bool,
}

pub const EARLY_FINISH: EarlyFinish = EarlyFinish {
    elapsed: 0,
    cancelled: false,
    force_open: true,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_switcher_wins_even_when_disabled() {
        assert_eq!(render_mode(true, true), RenderMode::LoadedSwitcher);
        assert_eq!(render_mode(true, false), RenderMode::LoadedSwitcher);
        assert_eq!(render_mode(false, true), RenderMode::FallbackButton);
        assert_eq!(render_mode(false, false), RenderMode::Nothing);
        assert_eq!(trigger_label("Tabs", "3 open tabs"), "Tabs: 3 open tabs");
    }

    #[test]
    fn one_load_is_shared_and_failure_allows_retry() {
        let mut load = LoadState::new();
        assert_eq!(load.load(), LoadRequest::StartLoad);
        assert_eq!(load.load(), LoadRequest::ReuseLoad);
        assert!(load.on_load_succeeded());
        assert_eq!(load.load(), LoadRequest::ReuseLoad);

        let mut failing = LoadState::new();
        assert_eq!(failing.load(), LoadRequest::StartLoad);
        failing.on_load_failed();
        assert_eq!(failing.load(), LoadRequest::StartLoad);
    }

    #[test]
    fn unmount_blocks_assignment_and_preload_but_not_the_promise() {
        let mut load = LoadState::new();
        load.load();
        load.on_before_unmount();
        assert!(load.is_unmounted());
        assert!(!load.on_load_succeeded());
        assert_eq!(load.load(), LoadRequest::ReuseLoad);
        assert!(preloads_on_enabled_change(true));
        assert!(!preloads_on_enabled_change(false));
        assert!(preload_runs_after_splash(false));
        assert!(!preload_runs_after_splash(true));
    }

    #[test]
    fn only_begin_loads_when_the_inner_switcher_is_missing() {
        for call in [
            SwipeCall::Begin { committed: false },
            SwipeCall::Begin { committed: true },
        ] {
            assert_eq!(
                swipe_delegation(call, false),
                SwipeDelegation::StartLoadAndReportFalse
            );
            assert_eq!(swipe_delegation(call, true), SwipeDelegation::Delegate);
        }
        for call in [
            SwipeCall::Update,
            SwipeCall::Finish,
            SwipeCall::Resize,
            SwipeCall::Cancel,
        ] {
            assert_eq!(swipe_delegation(call, false), SwipeDelegation::DoNothing);
            assert_eq!(swipe_delegation(call, true), SwipeDelegation::Delegate);
        }
    }

    #[test]
    fn early_click_finishes_only_a_begun_swipe() {
        assert!(early_click_finishes(true, true));
        assert!(!early_click_finishes(true, false));
        assert!(!early_click_finishes(false, true));
        assert!(!early_click_finishes(false, false));
    }
}
