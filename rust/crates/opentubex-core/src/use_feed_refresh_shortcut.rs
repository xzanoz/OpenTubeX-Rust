//! Port of `src/renderer/composables/useFeedRefreshShortcut.js`.
//!
//! Caller boundary: Vue lifecycle hooks, the document `keydown`
//! listener, tab presentation, the event target, keyboard-shortcut
//! matching (`matchesKeyboardShortcut`), the store, `canRefresh`, and
//! `refresh` itself stay with the caller, which reports their results
//! and performs the `preventDefault` plus refresh when told to. No
//! JavaScript unit test covers this composable directly, so the tests
//! follow the source branches.

/// What a Vue lifecycle hook does with the document listener. Adding
/// the same handler twice is a no-op in the DOM, so mounting and then
/// activating does not double-handle a key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenerAction {
    Add,
    Remove,
}

/// The lifecycle moments the composable hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Mounted,
    Activated,
    Deactivated,
    BeforeUnmount,
}

/// `onMounted`/`onActivated` add the listener;
/// `onDeactivated`/`onBeforeUnmount` remove it. Tabs stay mounted
/// while not presented, hence the deactivation removal.
pub fn listener_action(lifecycle: Lifecycle) -> ListenerAction {
    match lifecycle {
        Lifecycle::Mounted | Lifecycle::Activated => ListenerAction::Add,
        Lifecycle::Deactivated | Lifecycle::BeforeUnmount => ListenerAction::Remove,
    }
}

/// One `keydown` event, reduced to what the handler reads. The caller
/// computes `target_is_editable` as the target being an `HTMLElement`
/// matching `input, textarea, select` or being content-editable, and
/// the three `matches_*` flags with `matchesKeyboardShortcut` against
/// the refresh, reload-tab, and reload-tab-alt shortcuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeedRefreshKeydown {
    /// `isTabPresented.value`; `None` when there is no tab context
    /// value, which the JavaScript treats as presented.
    pub tab_presented: Option<bool>,
    pub target_is_editable: bool,
    /// `event.repeat`: the key is being held down.
    pub repeat: bool,
    pub matches_refresh: bool,
    pub is_electron: bool,
    /// `store.getters.getSelectedTabIds.length`.
    pub selected_tab_count: i64,
    pub matches_reload_tab: bool,
    pub matches_reload_tab_alt: bool,
    /// `canRefresh()`. The JavaScript only calls it once a shortcut
    /// matched; the caller can use [`shortcut_matches`] to keep that
    /// laziness and pass the result in here.
    pub can_refresh: bool,
}

/// Whether the event is the refresh shortcut, or a reload-tab
/// shortcut in an Electron window with at most one selected tab (a
/// single-tab window has no tab bar to reload from, so the feed
/// refreshes instead). Guard failures (background tab, editable
/// target, key repeat) match nothing.
pub fn shortcut_matches(event: &FeedRefreshKeydown) -> bool {
    if event.tab_presented == Some(false) || event.target_is_editable || event.repeat {
        return false;
    }
    event.matches_refresh
        || (event.is_electron
            && event.selected_tab_count <= 1
            && (event.matches_reload_tab || event.matches_reload_tab_alt))
}

/// Whether the handler calls `event.preventDefault()` and `refresh()`.
pub fn should_refresh(event: &FeedRefreshKeydown) -> bool {
    shortcut_matches(event) && event.can_refresh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refresh_event() -> FeedRefreshKeydown {
        FeedRefreshKeydown {
            tab_presented: Some(true),
            matches_refresh: true,
            can_refresh: true,
            ..FeedRefreshKeydown::default()
        }
    }

    #[test]
    fn listener_follows_the_lifecycle() {
        assert_eq!(listener_action(Lifecycle::Mounted), ListenerAction::Add);
        assert_eq!(listener_action(Lifecycle::Activated), ListenerAction::Add);
        assert_eq!(
            listener_action(Lifecycle::Deactivated),
            ListenerAction::Remove
        );
        assert_eq!(
            listener_action(Lifecycle::BeforeUnmount),
            ListenerAction::Remove
        );
    }

    #[test]
    fn refresh_shortcut_refreshes_when_allowed() {
        assert!(should_refresh(&refresh_event()));
        // No tab context value counts as presented.
        let event = FeedRefreshKeydown {
            tab_presented: None,
            ..refresh_event()
        };
        assert!(should_refresh(&event));
        let event = FeedRefreshKeydown {
            can_refresh: false,
            ..refresh_event()
        };
        assert!(!should_refresh(&event));
        assert!(shortcut_matches(&event));
    }

    #[test]
    fn background_tabs_editable_targets_and_repeats_are_ignored() {
        for event in [
            FeedRefreshKeydown {
                tab_presented: Some(false),
                ..refresh_event()
            },
            FeedRefreshKeydown {
                target_is_editable: true,
                ..refresh_event()
            },
            FeedRefreshKeydown {
                repeat: true,
                ..refresh_event()
            },
        ] {
            assert!(!should_refresh(&event));
        }
    }

    #[test]
    fn reload_tab_shortcuts_only_in_single_tab_electron_windows() {
        let reload = FeedRefreshKeydown {
            matches_refresh: false,
            is_electron: true,
            selected_tab_count: 1,
            matches_reload_tab: true,
            ..refresh_event()
        };
        assert!(should_refresh(&reload));
        let reload_alt = FeedRefreshKeydown {
            matches_reload_tab: false,
            matches_reload_tab_alt: true,
            selected_tab_count: 0,
            ..reload
        };
        assert!(should_refresh(&reload_alt));
        for event in [
            FeedRefreshKeydown {
                selected_tab_count: 2,
                ..reload
            },
            FeedRefreshKeydown {
                is_electron: false,
                ..reload
            },
            FeedRefreshKeydown {
                matches_reload_tab: false,
                ..reload
            },
        ] {
            assert!(!should_refresh(&event));
        }
    }
}
