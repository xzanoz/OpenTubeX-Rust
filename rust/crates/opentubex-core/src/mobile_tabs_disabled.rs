//! Port of the mobile-tabs-disabled behavior: the Capacitor branch of
//! `openInternalPath` (`src/renderer/helpers/utils.js`), the disabled
//! checks in `syncSessions` (`src/renderer/helpers/sync-server.js`), and
//! the incoming-request gate in `src/renderer/store/modules/sync-server.js`.
//! The unit tests below mirror `tests/unit/mobile-tabs-disabled.test.mjs`.
//!
//! Caller boundary: creating tabs, toasts, fetching and merging sessions
//! stay with the caller; this is the decision each step follows.

/// What `openInternalPath` does on Capacitor for a modified navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenAction {
    /// Create a tab (also for a new-window request: mobile has no windows).
    CreateTab,
    /// Navigate in the current page.
    PushPresented,
}

pub fn open_action(
    tabs_enabled: bool,
    do_create_new_tab: bool,
    do_create_new_window: bool,
) -> OpenAction {
    if (do_create_new_tab || do_create_new_window) && tabs_enabled {
        OpenAction::CreateTab
    } else {
        OpenAction::PushPresented
    }
}

/// The "Opened in a Background Tab" confirmation: only after successful
/// creation, only for a background tab, not on iOS, and callers that open
/// several lazily loaded tabs confirm them together instead.
pub fn confirm_background_tab(
    created_tab: bool,
    make_active: bool,
    is_ios: bool,
    lazy_load: bool,
) -> bool {
    created_tab && !make_active && !is_ios && !lazy_load
}

/// `syncSessions` rechecks this before fetching, after fetching, and after
/// applying, so disabling tabs at any point skips the rest of the sync
/// (no upload, no shared-tabs setting change). Desktop never skips.
pub fn sync_skipped(is_capacitor: bool, enable_mobile_tabs: bool) -> bool {
    is_capacitor && !enable_mobile_tabs
}

/// Sessions worth publishing: windows with only incognito tabs have
/// nothing to share. Returns the publishable tab counts, or `None` when
/// the device has only such windows and keeps its synced tabs as they were.
pub fn publishable_sessions(session_tab_counts: &[usize]) -> Option<Vec<usize>> {
    let local: Vec<usize> = session_tab_counts
        .iter()
        .copied()
        .filter(|count| *count > 0)
        .collect();
    if !session_tab_counts.is_empty() && local.is_empty() {
        None
    } else {
        Some(local)
    }
}

/// Incoming video requests wait while mobile tabs are disabled; desktop
/// always accepts requests addressed to it.
pub fn accepts_incoming_request(
    is_capacitor: bool,
    enable_mobile_tabs: bool,
    addressed_to_this_device: bool,
) -> bool {
    addressed_to_this_device && (!is_capacitor || enable_mobile_tabs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_tab_confirmation_waits_for_successful_creation() {
        // Nothing is confirmed before creation resolves, nor when it rejects
        assert!(!confirm_background_tab(false, false, false, false));
        assert!(confirm_background_tab(true, false, false, false));
        assert!(!confirm_background_tab(true, true, false, false));
    }

    #[test]
    fn modified_navigation_stays_in_the_current_page_with_tabs_disabled() {
        for new_window in [true, false] {
            assert_eq!(
                open_action(false, !new_window, new_window),
                OpenAction::PushPresented
            );
        }
        assert_eq!(open_action(true, true, false), OpenAction::CreateTab);
        assert_eq!(open_action(true, false, false), OpenAction::PushPresented);
    }

    #[test]
    fn disabled_mobile_tabs_skip_session_sync_at_every_phase() {
        // Before a fetch, during a fetch, and during application
        assert!(sync_skipped(true, false));
        assert!(!sync_skipped(true, true));
        assert!(!sync_skipped(false, false));
        assert!(!sync_skipped(false, true));
    }

    #[test]
    fn sessions_with_only_incognito_tabs_stay_unpublished() {
        assert_eq!(publishable_sessions(&[0]), None);
        assert_eq!(publishable_sessions(&[0, 1]), Some(vec![1]));
        assert_eq!(publishable_sessions(&[]), Some(vec![]));
    }

    #[test]
    fn incoming_video_requests_wait_while_mobile_tabs_are_disabled() {
        for mobile in [true, false] {
            for enabled in [true, false] {
                assert_eq!(
                    accepts_incoming_request(mobile, enabled, true),
                    !mobile || enabled
                );
            }
        }
    }
}
