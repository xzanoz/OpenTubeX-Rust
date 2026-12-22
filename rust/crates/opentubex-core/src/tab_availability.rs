//! Port of `src/main/tabs/tabAvailability.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source
//! function.
//!
//! Caller boundary: `None` stands for a missing (`null`/`undefined`) tab,
//! and the tab's transfer-staged flag arrives as `Option<bool>` because
//! the source only rejects the exact value `true`. The deferred id sets
//! arrive as slices the caller owns.

/// Whether a tab can be activated: it exists, is not staged for transfer,
/// and is in neither deferred set.
pub fn is_tab_activatable(
    tab: Option<(&str, Option<bool>)>,
    deferred_close_tab_ids: &[&str],
    deferred_unload_tab_ids: &[&str],
) -> bool {
    match tab {
        Some((id, is_transfer_staged)) => {
            is_transfer_staged != Some(true)
                && !deferred_close_tab_ids.contains(&id)
                && !deferred_unload_tab_ids.contains(&id)
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tab_is_not_activatable() {
        assert!(!is_tab_activatable(None, &[], &[]));
    }

    #[test]
    fn plain_tab_is_activatable() {
        assert!(is_tab_activatable(Some(("a", None)), &[], &[]));
        assert!(is_tab_activatable(Some(("a", Some(false))), &["b"], &["c"]));
    }

    #[test]
    fn transfer_staged_tab_is_not_activatable() {
        assert!(!is_tab_activatable(Some(("a", Some(true))), &[], &[]));
    }

    #[test]
    fn deferred_close_or_unload_tab_is_not_activatable() {
        assert!(!is_tab_activatable(Some(("a", None)), &["a"], &[]));
        assert!(!is_tab_activatable(Some(("a", None)), &[], &["a"]));
    }
}
