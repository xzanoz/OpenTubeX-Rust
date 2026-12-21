//! The router's `scrollBehavior`, ported from
//! `src/renderer/router/index.js`. Vue Router, `window.history`, and the
//! timer stay with the caller: it passes the platform flag, the history
//! state's `preserveScroll` flag and entries, and the saved position, then
//! applies the returned decision (including the `replaceState` payload and
//! the delayed resolution). The tests below mirror
//! `tests/unit/router-scroll.test.mjs`.

/// How long web navigation waits before restoring or resetting scroll.
pub const RESTORE_DELAY_MS: u64 = 500;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollPosition {
    pub left: f64,
    pub top: f64,
}

#[derive(Debug, PartialEq)]
pub enum ScrollAction {
    /// Return `false`: saved-position restoration belongs to the tab
    /// navigation service (native) or the viewport is preserved for this
    /// one navigation (web query-state save). No timer is started.
    LeaveScrollAlone,
    /// Resolve after [`RESTORE_DELAY_MS`] with this position: the saved
    /// one on Back/Forward, or the top on a fresh navigation.
    ResolveAfterDelay(ScrollPosition),
}

#[derive(Debug, PartialEq)]
pub struct ScrollDecision<V> {
    pub action: ScrollAction,
    /// The history state to write back with `replaceState`, with
    /// `preserveScroll` removed, when it was set. The original writes it
    /// even when a saved position wins, so preservation lasts one
    /// navigation only.
    pub replace_state: Option<Vec<(String, V)>>,
}

/// Decides one navigation's scrolling. `is_native` is the original's
/// `process.env.IS_NATIVE` (Capacitor tabs restore their own viewport);
/// `history_state` is `window.history.state` as entries, when it is an
/// object; `saved_position` is Vue Router's saved position, if any.
pub fn scroll_behavior<V: Clone>(
    is_native: bool,
    history_state: Option<&[(String, V)]>,
    saved_position: Option<ScrollPosition>,
) -> ScrollDecision<V> {
    // Logical tabs restore their own viewport after presenting the target.
    // A delayed router reset would move a restored floating player back inline.
    if is_native {
        return ScrollDecision {
            action: ScrollAction::LeaveScrollAlone,
            replace_state: None,
        };
    }

    let preserve_scroll =
        history_state.is_some_and(|state| state.iter().any(|(key, _)| key == "preserveScroll"));
    // The caller only passes entries when `preserveScroll === true`; the
    // key's presence here stands for that, and it is consumed either way.
    let replace_state = preserve_scroll.then(|| {
        history_state
            .unwrap_or_default()
            .iter()
            .filter(|(key, _)| key != "preserveScroll")
            .cloned()
            .collect()
    });

    if saved_position.is_none() && preserve_scroll {
        return ScrollDecision {
            action: ScrollAction::LeaveScrollAlone,
            replace_state,
        };
    }

    ScrollDecision {
        action: ScrollAction::ResolveAfterDelay(saved_position.unwrap_or(ScrollPosition {
            left: 0.0,
            top: 0.0,
        })),
        replace_state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn capacitor_leaves_saved_scroll_restoration_to_the_tab_service() {
        // The JS test sets IS_CAPACITOR and IS_NATIVE; the code checks the latter.
        let decision = scroll_behavior::<String>(true, None, None);
        assert_eq!(decision.action, ScrollAction::LeaveScrollAlone);
        assert_eq!(decision.replace_state, None);
    }

    #[test]
    fn web_navigation_still_restores_browser_history_scrolling() {
        let position = ScrollPosition {
            left: 0.0,
            top: 750.0,
        };
        let decision = scroll_behavior::<String>(false, None, Some(position));
        assert_eq!(decision.action, ScrollAction::ResolveAfterDelay(position));
        assert_eq!(decision.replace_state, None);
    }

    #[test]
    fn web_query_state_saves_preserve_the_viewport_for_one_navigation() {
        let history = state(&[
            ("preserveScroll", "true"),
            ("current", "/history"),
            ("unrelated", "retain"),
        ]);
        let decision = scroll_behavior(false, Some(&history), None);
        assert_eq!(decision.action, ScrollAction::LeaveScrollAlone);
        assert_eq!(
            decision.replace_state,
            Some(state(&[("current", "/history"), ("unrelated", "retain")]))
        );

        // The flag is gone for the next navigation, which resets to the top.
        let next = scroll_behavior::<String>(false, decision.replace_state.as_deref(), None);
        assert_eq!(
            next.action,
            ScrollAction::ResolveAfterDelay(ScrollPosition {
                left: 0.0,
                top: 0.0
            })
        );
        assert_eq!(next.replace_state, None);
    }

    #[test]
    fn web_back_navigation_restores_its_saved_position_even_when_preserved() {
        let history = state(&[("preserveScroll", "true")]);
        let position = ScrollPosition {
            left: 0.0,
            top: 750.0,
        };
        let decision = scroll_behavior(false, Some(&history), Some(position));
        assert_eq!(decision.action, ScrollAction::ResolveAfterDelay(position));
        assert_eq!(decision.replace_state, Some(Vec::new()));
    }
}
