//! Tab loading IPC, ported from `TabNavigationService.setLoadingSource` in
//! `src/renderer/tabs/TabNavigationService.js`. Tests mirror
//! `tests/unit/tab-loading-ipc.test.mjs`.
//!
//! Several sources can mark one tab as loading; the caller only reports the
//! aggregate transition returned here to `ftElectron.tabs.setLoading`.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct TabLoadingSources {
    by_tab_id: HashMap<String, HashSet<String>>,
}

impl TabLoadingSources {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one source's loading state for a tab. Returns
    /// `Some((is_loading, tab_id))` only when the tab's aggregate loading
    /// state changes, matching the IPC messages the JS sends.
    pub fn set_loading_source(
        &mut self,
        tab_id: &str,
        source: &str,
        is_loading: bool,
    ) -> Option<(bool, String)> {
        let sources = self.by_tab_id.entry(tab_id.to_string()).or_default();
        let was_loading = !sources.is_empty();
        if is_loading {
            sources.insert(source.to_string());
        } else {
            sources.remove(source);
        }
        let now_loading = !sources.is_empty();
        if !now_loading {
            self.by_tab_id.remove(tab_id);
        }
        (was_loading != now_loading).then(|| (now_loading, tab_id.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_ipc_reports_only_aggregate_transitions_across_loading_sources() {
        let mut navigation = TabLoadingSources::new();
        let mut messages = Vec::new();
        for (tab_id, source, is_loading) in [
            ("tab", "loader", false),
            ("tab", "route", true),
            ("tab", "loader", true),
            ("tab", "loader", true),
            ("tab", "route", false),
            ("other", "loader", true),
            ("tab", "loader", false),
            ("tab", "loader", false),
        ] {
            if let Some(message) = navigation.set_loading_source(tab_id, source, is_loading) {
                messages.push(message);
            }
        }
        assert_eq!(
            messages,
            [
                (true, "tab".to_string()),
                (true, "other".to_string()),
                (false, "tab".to_string()),
            ]
        );
    }
}
