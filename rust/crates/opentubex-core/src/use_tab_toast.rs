//! Port of `src/renderer/composables/useTabToast.js`.
//!
//! Caller boundary: Vue `inject(tabPresentedKey)` and the DOM `showToast`
//! stay with the caller. This only decides whether a toast fired from a
//! tab is shown or swallowed because that tab is in the background.

/// A `showToast` wrapper bound to one tab's presented state.
///
/// `presented: None` mirrors no injected provider (web build, single
/// view): there are no background tabs, so every toast shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabToast {
    pub presented: Option<bool>,
}

impl TabToast {
    pub fn new(presented: Option<bool>) -> Self {
        Self { presented }
    }

    /// Shows the toast through `show` unless this tab is not presented.
    /// `time`, `action` and `abort_signal` default to `None`, mirroring
    /// the original's `null` defaults, and pass through untouched.
    /// Returns whether the toast was shown.
    pub fn toast<M, A, S>(
        &self,
        message: M,
        time: Option<i64>,
        action: Option<A>,
        abort_signal: Option<S>,
        show: impl FnOnce(M, Option<i64>, Option<A>, Option<S>),
    ) -> bool {
        if self.presented == Some(false) {
            return false;
        }
        show(message, time, action, abort_signal);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_tab_swallows_toast() {
        let toast = TabToast::new(Some(false));
        let mut shown = Vec::new();
        let result = toast.toast(
            "API error",
            None::<i64>,
            None::<()>,
            None::<()>,
            |m, _, _, _| shown.push(m),
        );
        assert!(!result);
        assert!(shown.is_empty());
    }

    #[test]
    fn presented_tab_shows_toast_with_arguments_untouched() {
        let toast = TabToast::new(Some(true));
        let mut shown = None;
        let result = toast.toast(
            "Saved",
            Some(3000),
            Some("undo"),
            Some("signal"),
            |m, t, a, s| {
                shown = Some((m, t, a, s));
            },
        );
        assert!(result);
        assert_eq!(
            shown,
            Some(("Saved", Some(3000), Some("undo"), Some("signal")))
        );
    }

    #[test]
    fn no_provider_shows_toast_with_null_defaults() {
        // Web build / single view: inject returned null.
        let toast = TabToast::default();
        let mut shown = None;
        let result = toast.toast(
            "Hello",
            None::<i64>,
            None::<()>,
            None::<()>,
            |m, t, a, s| {
                shown = Some((m, t, a, s));
            },
        );
        assert!(result);
        assert_eq!(shown, Some(("Hello", None, None, None)));
    }
}
