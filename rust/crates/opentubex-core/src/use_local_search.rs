//! Port of `src/renderer/composables/useLocalSearch.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns the DOM and the listener: it adds its find handler
//! for [`LOCAL_SEARCH_EVENT`] on mount and removes it before unmount,
//! reports whether the event was already prevented, whether its tab
//! is presented, and what its target control looks like, then runs
//! the returned action (preventing the event's default, and opening
//! the search or focusing the control).

/// The event a page or prompt handles to take over Find before the
/// general find bar opens.
pub const LOCAL_SEARCH_EVENT: &str = "opentubex:focus-local-search";

/// What the caller knows about the target control, which can be the
/// button that reveals a collapsed search field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalSearchTarget {
    /// The control sits inside an `[inert]` or `:disabled` ancestor
    /// (the source's `closest('[inert], :disabled')`).
    pub inert_or_disabled: bool,
    /// The control contains a disabled input.
    pub has_disabled_input: bool,
}

/// What the find handler does with the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalSearchAction {
    /// Leave the event to the general find bar.
    Ignore,
    /// Prevent the event's default and run the caller's open callback.
    PreventAndOpen,
    /// Prevent the event's default and focus the target control.
    PreventAndFocus,
}

/// Decides a find event. `tab_presented` is `None` outside a tab
/// context, where the source's `isTabPresented?.value` is undefined
/// and only an explicit `false` leaves the event alone. `target` is
/// `None` while the control is not mounted, and `has_open` says
/// whether the caller gave an open callback instead of relying on
/// the control's own focus.
pub fn handle_find(
    default_prevented: bool,
    tab_presented: Option<bool>,
    target: Option<LocalSearchTarget>,
    has_open: bool,
) -> LocalSearchAction {
    if default_prevented || tab_presented == Some(false) {
        return LocalSearchAction::Ignore;
    }
    let Some(target) = target else {
        return LocalSearchAction::Ignore;
    };
    if target.inert_or_disabled || target.has_disabled_input {
        return LocalSearchAction::Ignore;
    }
    if has_open {
        LocalSearchAction::PreventAndOpen
    } else {
        LocalSearchAction::PreventAndFocus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENABLED: Option<LocalSearchTarget> = Some(LocalSearchTarget {
        inert_or_disabled: false,
        has_disabled_input: false,
    });

    #[test]
    fn focuses_the_control_by_default() {
        assert_eq!(
            handle_find(false, Some(true), ENABLED, false),
            LocalSearchAction::PreventAndFocus
        );
        // Outside a tab context the event is still handled.
        assert_eq!(
            handle_find(false, None, ENABLED, false),
            LocalSearchAction::PreventAndFocus
        );
    }

    #[test]
    fn opens_instead_of_focusing_when_asked() {
        assert_eq!(
            handle_find(false, Some(true), ENABLED, true),
            LocalSearchAction::PreventAndOpen
        );
    }

    #[test]
    fn leaves_prevented_events_and_hidden_tabs_alone() {
        assert_eq!(
            handle_find(true, Some(true), ENABLED, false),
            LocalSearchAction::Ignore
        );
        assert_eq!(
            handle_find(false, Some(false), ENABLED, true),
            LocalSearchAction::Ignore
        );
    }

    #[test]
    fn leaves_missing_or_disabled_controls_alone() {
        assert_eq!(
            handle_find(false, Some(true), None, false),
            LocalSearchAction::Ignore
        );
        for target in [
            LocalSearchTarget {
                inert_or_disabled: true,
                has_disabled_input: false,
            },
            LocalSearchTarget {
                inert_or_disabled: false,
                has_disabled_input: true,
            },
        ] {
            assert_eq!(
                handle_find(false, Some(true), Some(target), true),
                LocalSearchAction::Ignore
            );
        }
    }
}
