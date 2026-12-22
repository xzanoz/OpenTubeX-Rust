//! Port of `src/renderer/directives/vVisibility.js`.
//! Caller boundary: the Vue directive hooks, the element `WeakMap`, and the
//! real `IntersectionObserver` stay with the caller. Identity-compared JS
//! values (callback, root element, threshold array) are opaque ids the
//! caller assigns per object; this module decides whether an update keeps,
//! stops, or restarts observation and dedupes visibility callbacks.

/// JS `threshold`: a number compares by value, an array by identity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VisibilityThreshold {
    Number(f64),
    List(u64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibilityOptions<'a> {
    pub callback_id: u64,
    pub root_id: Option<u64>,
    pub root_margin: Option<&'a str>,
    pub threshold: Option<VisibilityThreshold>,
}

/// JS `sameOptions`: every field `===`, with missing options/intersection
/// reading as `undefined` on both sides.
pub fn same_visibility_options(
    a: Option<VisibilityOptions<'_>>,
    b: Option<VisibilityOptions<'_>>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            x.callback_id == y.callback_id
                && x.root_id == y.root_id
                && x.root_margin == y.root_margin
                && match (x.threshold, y.threshold) {
                    (None, None) => true,
                    // JS === : NaN is unequal to itself, -0 equals 0.
                    (
                        Some(VisibilityThreshold::Number(p)),
                        Some(VisibilityThreshold::Number(q)),
                    ) => p == q,
                    (Some(VisibilityThreshold::List(p)), Some(VisibilityThreshold::List(q))) => {
                        p == q
                    }
                    _ => false,
                }
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityUpdate {
    /// Same options: keep the observer, only refresh the stored options so
    /// the newest callback object receives later results.
    KeepObserver,
    /// No options bound (`false`/`null`/`undefined`): disconnect.
    StopObserving,
    /// Disconnect any old observer and start a fresh one, whose first
    /// result is always reported.
    RestartObserver,
}

pub fn visibility_update(
    current: Option<VisibilityOptions<'_>>,
    next: Option<VisibilityOptions<'_>>,
) -> VisibilityUpdate {
    if current.is_some() && next.is_some() && same_visibility_options(current, next) {
        VisibilityUpdate::KeepObserver
    } else if next.is_none() {
        VisibilityUpdate::StopObserving
    } else {
        VisibilityUpdate::RestartObserver
    }
}

/// The observer callback's `wasVisible` dedupe for one observer lifetime.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct VisibilityTracker {
    was_visible: Option<bool>,
}

impl VisibilityTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// `entries.some(entry => entry.isIntersecting)`; returns the value to
    /// pass to the callback, or `None` when it repeats the previous result.
    pub fn on_entries(&mut self, is_intersecting: &[bool]) -> Option<bool> {
        let is_visible = is_intersecting.iter().any(|entry| *entry);
        if self.was_visible == Some(is_visible) {
            return None;
        }
        self.was_visible = Some(is_visible);
        Some(is_visible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(callback_id: u64) -> VisibilityOptions<'static> {
        VisibilityOptions {
            callback_id,
            root_id: None,
            root_margin: None,
            threshold: None,
        }
    }

    #[test]
    fn identical_options_keep_the_observer() {
        let current = options(1);
        assert_eq!(
            visibility_update(Some(current), Some(current)),
            VisibilityUpdate::KeepObserver
        );
    }

    #[test]
    fn any_changed_field_restarts_and_unbinding_stops() {
        let base = options(1);
        for changed in [
            options(2),
            VisibilityOptions {
                root_id: Some(9),
                ..base
            },
            VisibilityOptions {
                root_margin: Some("10px"),
                ..base
            },
            VisibilityOptions {
                threshold: Some(VisibilityThreshold::Number(0.5)),
                ..base
            },
        ] {
            assert_eq!(
                visibility_update(Some(base), Some(changed)),
                VisibilityUpdate::RestartObserver
            );
        }
        assert_eq!(
            visibility_update(Some(base), None),
            VisibilityUpdate::StopObserving
        );
        assert_eq!(
            visibility_update(None, None),
            VisibilityUpdate::StopObserving
        );
        assert_eq!(
            visibility_update(None, Some(base)),
            VisibilityUpdate::RestartObserver
        );
    }

    #[test]
    fn threshold_identity_and_nan_follow_strict_equality() {
        let list = |id| VisibilityOptions {
            threshold: Some(VisibilityThreshold::List(id)),
            ..options(1)
        };
        assert!(same_visibility_options(Some(list(3)), Some(list(3))));
        assert!(!same_visibility_options(Some(list(3)), Some(list(4))));
        let nan = VisibilityOptions {
            threshold: Some(VisibilityThreshold::Number(f64::NAN)),
            ..options(1)
        };
        assert!(!same_visibility_options(Some(nan), Some(nan)));
        let neg_zero = VisibilityOptions {
            threshold: Some(VisibilityThreshold::Number(-0.0)),
            ..options(1)
        };
        let zero = VisibilityOptions {
            threshold: Some(VisibilityThreshold::Number(0.0)),
            ..options(1)
        };
        assert!(same_visibility_options(Some(neg_zero), Some(zero)));
        assert!(same_visibility_options(None, None));
        assert!(!same_visibility_options(Some(options(1)), None));
    }

    #[test]
    fn tracker_reports_first_result_then_only_changes() {
        let mut tracker = VisibilityTracker::new();
        assert_eq!(tracker.on_entries(&[false]), Some(false));
        assert_eq!(tracker.on_entries(&[false, false]), None);
        assert_eq!(tracker.on_entries(&[false, true]), Some(true));
        assert_eq!(tracker.on_entries(&[true]), None);
        assert_eq!(tracker.on_entries(&[]), Some(false));
        // A restarted observer reports its first result again.
        let mut fresh = VisibilityTracker::new();
        assert_eq!(fresh.on_entries(&[]), Some(false));
    }
}
