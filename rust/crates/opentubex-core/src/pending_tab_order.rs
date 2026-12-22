//! Reconciling a pending local tab reorder with incoming snapshots,
//! ported from `src/renderer/tabs/pendingTabOrder.js`.
//!
//! Caller boundary: the tab store owns the tab objects and the pending
//! order; it supplies each tab's ID through `id_of`. Where JavaScript
//! returns the input array unchanged, this returns a clone of it.
//! The unit tests mirror the `reconcilePendingTabOrder` cases of
//! `tests/unit/tab-reorder.test.mjs`; the reference-identity assertion
//! there becomes a value-equality assertion here.

use std::collections::{HashMap, HashSet};

/// Keep the newest local reorder visible while older main-process
/// snapshots arrive. New tabs are appended and closed tabs are removed
/// from the pending order until the matching snapshot acknowledges it.
pub fn reconcile_pending_tab_order<T: Clone>(
    tabs: &[T],
    pending_tab_order: Option<&[String]>,
    acknowledged: bool,
    id_of: impl Fn(&T) -> &str,
) -> (Vec<T>, Option<Vec<String>>) {
    let Some(pending_tab_order) = pending_tab_order else {
        return (tabs.to_vec(), None);
    };
    if acknowledged {
        return (tabs.to_vec(), None);
    }

    // Like the JavaScript `Map`, a later tab with a duplicate ID wins.
    let mut tabs_by_id: HashMap<&str, &T> = HashMap::new();
    for tab in tabs {
        tabs_by_id.insert(id_of(tab), tab);
    }
    let pending_tab_ids: HashSet<&str> = pending_tab_order.iter().map(String::as_str).collect();

    let mut reconciled_order: Vec<String> = pending_tab_order
        .iter()
        .filter(|tab_id| tabs_by_id.contains_key(tab_id.as_str()))
        .cloned()
        .collect();
    reconciled_order.extend(
        tabs.iter()
            .map(id_of)
            .filter(|tab_id| !pending_tab_ids.contains(tab_id))
            .map(str::to_string),
    );

    let reconciled_tabs = reconciled_order
        .iter()
        .map(|tab_id| tabs_by_id[tab_id.as_str()].clone())
        .collect();
    (reconciled_tabs, Some(reconciled_order))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(tabs: &[String]) -> Vec<&str> {
        tabs.iter().map(String::as_str).collect()
    }

    fn order(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn reconcile(
        tabs: &[&str],
        pending: Option<&[&str]>,
        acknowledged: bool,
    ) -> (Vec<String>, Option<Vec<String>>) {
        let tabs = order(tabs);
        let pending = pending.map(order);
        reconcile_pending_tab_order(&tabs, pending.as_deref(), acknowledged, |tab| tab)
    }

    #[test]
    fn keeps_the_newest_local_order_through_stale_acknowledgments() {
        let newest = ["a", "b", "e", "c", "d"];
        let (tabs, pending) = reconcile(&["c", "d", "a", "b", "e"], Some(&newest), false);
        assert_eq!(ids(&tabs), newest);
        assert_eq!(pending, Some(order(&newest)));

        let (tabs, pending) = reconcile(&newest, Some(&newest), true);
        assert_eq!(ids(&tabs), newest);
        assert_eq!(pending, None);
    }

    #[test]
    fn keeps_a_pending_order_when_a_stale_snapshot_matches_it() {
        let newest = ["a", "b", "e", "c", "d"];
        let (tabs, pending) = reconcile(&newest, Some(&newest), false);
        assert_eq!(ids(&tabs), newest);
        assert_eq!(pending, Some(order(&newest)));
    }

    #[test]
    fn reconciles_opened_and_closed_tabs_into_a_pending_order() {
        let (tabs, pending) = reconcile(
            &["a", "b", "d", "e", "f"],
            Some(&["a", "c", "b", "e", "d"]),
            false,
        );
        assert_eq!(ids(&tabs), ["a", "b", "e", "d", "f"]);
        assert_eq!(pending, Some(order(&["a", "b", "e", "d", "f"])));
    }

    #[test]
    fn accepts_the_authoritative_order_when_a_reorder_is_rejected() {
        let authoritative = ["a", "b", "f", "c", "d", "e"];
        let (tabs, pending) = reconcile(&authoritative, Some(&["a", "c", "b", "e", "d"]), true);
        assert_eq!(ids(&tabs), authoritative);
        assert_eq!(pending, None);
    }

    #[test]
    fn without_a_pending_order_tabs_pass_through() {
        let (tabs, pending) = reconcile(&["a", "b"], None, false);
        assert_eq!(ids(&tabs), ["a", "b"]);
        assert_eq!(pending, None);

        let (tabs, pending) = reconcile(&["a", "b"], None, true);
        assert_eq!(ids(&tabs), ["a", "b"]);
        assert_eq!(pending, None);
    }
}
