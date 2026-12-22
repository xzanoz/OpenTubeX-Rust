//! Port of the pure decisions in `src/renderer/platform/tabs.js`:
//! which platform implementation the build selects, what each one
//! can do, the no-op results of the web (`none`) implementation, and
//! how create/close/synced-session calls are normalized before they
//! reach Electron or Capacitor.
//!
//! Caller boundary: `window.ftElectron.tabs`, the Capacitor tab
//! service, `crypto.randomUUID`, promises, and the sync-session
//! route lookup (`getSyncTabRoute`) stay with the caller. It asks
//! here what a platform supports and what a call resolves to when
//! the platform cannot do it. Preserved quirks: Electron wins over
//! Capacitor when both flags are set; Capacitor inherits every
//! `none` no-op it does not override (so it cannot select, move,
//! reorder, pin, color, duplicate, or group tabs); closing on
//! Capacitor always reports tabs remain, because the last tab is
//! replaced by a landing tab; a failed Electron `closeMultiple`
//! also reports tabs remain; and the web organizer result claims
//! tabs remain even though nothing ran.

/// The three implementations the source picks between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsPlatform {
    Electron,
    Capacitor,
    /// The web build: every method is a no-op.
    None,
}

/// `process.env.IS_ELECTRON ? electron : IS_CAPACITOR ? capacitor :
/// none`. Both flags set still picks Electron.
pub fn select_tabs_platform(is_electron: bool, is_capacitor: bool) -> TabsPlatform {
    if is_electron {
        TabsPlatform::Electron
    } else if is_capacitor {
        TabsPlatform::Capacitor
    } else {
        TabsPlatform::None
    }
}

/// One method of the `TabsPlatform` interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsMethod {
    OnStateUpdated,
    GetState,
    Create,
    Activate,
    SetSelected,
    Close,
    CloseMultiple,
    Duplicate,
    Move,
    Reorder,
    SetPinned,
    SetColor,
    RestoreClosed,
    ClearClosed,
    CreateGroup,
    UpdateGroup,
    DeleteGroup,
    SetGroup,
    RunOrganizerAction,
    Reload,
    SetSkipSilence,
    OpenSyncedSession,
}

/// Whether a platform really implements a method, rather than
/// inheriting the `none` no-op. Electron implements all of them;
/// Capacitor overrides only create, activate, close, restoreClosed,
/// clearClosed, reload, and openSyncedSession.
pub fn tabs_method_supported(platform: TabsPlatform, method: TabsMethod) -> bool {
    match platform {
        TabsPlatform::Electron => true,
        TabsPlatform::Capacitor => matches!(
            method,
            TabsMethod::Create
                | TabsMethod::Activate
                | TabsMethod::Close
                | TabsMethod::RestoreClosed
                | TabsMethod::ClearClosed
                | TabsMethod::Reload
                | TabsMethod::OpenSyncedSession
        ),
        TabsPlatform::None => false,
    }
}

/// What a no-op method resolves to, for the methods whose return
/// value callers read. `None` here means the JS returns `undefined`
/// (or a promise of it) or the method is not a no-op on that
/// platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsNoopResult {
    /// `null`: getState, create, duplicate, restoreClosed,
    /// createGroup, and reorder's request ID.
    Null,
    /// `false`: setSelected, close, closeMultiple, clearClosed,
    /// updateGroup, deleteGroup, and openSyncedSession.
    False,
    /// `0`: setGroup moved no tabs.
    Zero,
    /// The organizer's `{ success: false, hasRemainingTabs: true }`.
    OrganizerFailure,
}

pub fn tabs_noop_result(platform: TabsPlatform, method: TabsMethod) -> Option<TabsNoopResult> {
    if tabs_method_supported(platform, method) {
        return None;
    }
    Some(match method {
        TabsMethod::GetState
        | TabsMethod::Create
        | TabsMethod::Duplicate
        | TabsMethod::RestoreClosed
        | TabsMethod::CreateGroup
        | TabsMethod::Reorder => TabsNoopResult::Null,
        TabsMethod::SetSelected
        | TabsMethod::Close
        | TabsMethod::CloseMultiple
        | TabsMethod::ClearClosed
        | TabsMethod::UpdateGroup
        | TabsMethod::DeleteGroup
        | TabsMethod::OpenSyncedSession => TabsNoopResult::False,
        TabsMethod::SetGroup => TabsNoopResult::Zero,
        TabsMethod::RunOrganizerAction => TabsNoopResult::OrganizerFailure,
        // The void methods: onStateUpdated still returns an
        // unsubscribe function, the rest return undefined.
        TabsMethod::OnStateUpdated
        | TabsMethod::Activate
        | TabsMethod::Move
        | TabsMethod::SetPinned
        | TabsMethod::SetColor
        | TabsMethod::Reload
        | TabsMethod::SetSkipSilence => return None,
    })
}

/// The options `create` is called with. `make_active` and
/// `is_incognito` keep the JS tri-state: only an explicit `false`
/// deactivates, only an explicit `true` is incognito.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CreateTabOptions<'a> {
    pub route: Option<&'a str>,
    pub url: Option<&'a str>,
    pub title: Option<&'a str>,
    pub make_active: Option<bool>,
    pub is_incognito: Option<bool>,
}

/// How Capacitor's `createTab` receives the options: the route, the
/// title defaulting to empty, active unless explicitly `false`, and
/// incognito only when explicitly `true`. The `url` option is
/// dropped; Capacitor never reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapacitorCreateTab<'a> {
    pub route: Option<&'a str>,
    pub title: &'a str,
    pub make_active: bool,
    pub is_incognito: bool,
}

pub fn capacitor_create_tab(options: CreateTabOptions<'_>) -> CapacitorCreateTab<'_> {
    CapacitorCreateTab {
        route: options.route,
        title: options.title.unwrap_or(""),
        make_active: options.make_active != Some(false),
        is_incognito: options.is_incognito == Some(true),
    }
}

/// Whether tabs remain after a close, per platform. Electron reads
/// `hasRemainingTabs` off the result, defaulting to `false` when
/// the result or field is missing. Capacitor always reports `true`
/// (closing the last tab replaces it with a landing tab) and the
/// web no-op always `false`.
pub fn close_has_remaining_tabs(
    platform: TabsPlatform,
    electron_result: Option<Option<bool>>,
) -> bool {
    match platform {
        TabsPlatform::Electron => electron_result.flatten().unwrap_or(false),
        TabsPlatform::Capacitor => true,
        TabsPlatform::None => false,
    }
}

/// `closeMultiple` on Electron: like `close`, but a rejected call
/// is caught, logged, and reported as tabs remaining. On the other
/// platforms it is the `none` no-op, `false`, even on Capacitor,
/// which does not override it.
pub fn close_multiple_has_remaining_tabs(
    platform: TabsPlatform,
    electron_result: Result<Option<Option<bool>>, ()>,
) -> bool {
    match platform {
        TabsPlatform::Electron => match electron_result {
            Ok(result) => result.flatten().unwrap_or(false),
            Err(()) => true,
        },
        TabsPlatform::Capacitor | TabsPlatform::None => false,
    }
}

/// Whether `setSelected` keeps a selection: only Electron does, and
/// it returns `true` after forwarding; the others return `false`
/// without forwarding.
pub fn set_selected_keeps_selection(platform: TabsPlatform) -> bool {
    platform == TabsPlatform::Electron
}

/// One tab of a synced session being opened on Electron: created
/// with the caller's route for its URL, its title defaulting to
/// empty, and only the last tab made active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedSessionTab<'a> {
    pub title: &'a str,
    pub make_active: bool,
}

/// The Electron `openSyncedSession` plan for `titles` (each tab's
/// optional title, in session order). An empty session creates
/// nothing and still resolves `true`, unlike the other platforms'
/// `false`; see [`open_synced_session_result`].
pub fn electron_synced_session_plan<'a>(titles: &[Option<&'a str>]) -> Vec<SyncedSessionTab<'a>> {
    titles
        .iter()
        .enumerate()
        .map(|(index, title)| SyncedSessionTab {
            title: title.unwrap_or(""),
            make_active: index + 1 == titles.len(),
        })
        .collect()
}

/// Whether opening a synced session reports success: Electron and
/// Capacitor do (Capacitor forwards to its service), the web no-op
/// reports `false`.
pub fn open_synced_session_result(platform: TabsPlatform) -> bool {
    platform != TabsPlatform::None
}

/// Whether `reorder` returns a request ID the new state confirms:
/// only Electron, which mints a UUID; the others return `null`.
pub fn reorder_returns_request_id(platform: TabsPlatform) -> bool {
    platform == TabsPlatform::Electron
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electron_wins_over_capacitor() {
        assert_eq!(select_tabs_platform(true, true), TabsPlatform::Electron);
        assert_eq!(select_tabs_platform(true, false), TabsPlatform::Electron);
        assert_eq!(select_tabs_platform(false, true), TabsPlatform::Capacitor);
        assert_eq!(select_tabs_platform(false, false), TabsPlatform::None);
    }

    #[test]
    fn capacitor_overrides_only_its_seven_methods() {
        for method in [
            TabsMethod::Create,
            TabsMethod::Activate,
            TabsMethod::Close,
            TabsMethod::RestoreClosed,
            TabsMethod::ClearClosed,
            TabsMethod::Reload,
            TabsMethod::OpenSyncedSession,
        ] {
            assert!(tabs_method_supported(TabsPlatform::Capacitor, method));
            assert_eq!(tabs_noop_result(TabsPlatform::Capacitor, method), None);
        }
        for method in [
            TabsMethod::SetSelected,
            TabsMethod::CloseMultiple,
            TabsMethod::Duplicate,
            TabsMethod::Move,
            TabsMethod::Reorder,
            TabsMethod::SetPinned,
            TabsMethod::SetColor,
            TabsMethod::CreateGroup,
            TabsMethod::SetGroup,
            TabsMethod::RunOrganizerAction,
            TabsMethod::SetSkipSilence,
            TabsMethod::GetState,
        ] {
            assert!(!tabs_method_supported(TabsPlatform::Capacitor, method));
            assert!(tabs_method_supported(TabsPlatform::Electron, method));
            assert!(!tabs_method_supported(TabsPlatform::None, method));
        }
    }

    #[test]
    fn noop_results_match_the_web_implementation() {
        let none = TabsPlatform::None;
        assert_eq!(
            tabs_noop_result(none, TabsMethod::Create),
            Some(TabsNoopResult::Null)
        );
        assert_eq!(
            tabs_noop_result(none, TabsMethod::Reorder),
            Some(TabsNoopResult::Null)
        );
        assert_eq!(
            tabs_noop_result(none, TabsMethod::Close),
            Some(TabsNoopResult::False)
        );
        assert_eq!(
            tabs_noop_result(none, TabsMethod::SetGroup),
            Some(TabsNoopResult::Zero)
        );
        assert_eq!(
            tabs_noop_result(none, TabsMethod::RunOrganizerAction),
            Some(TabsNoopResult::OrganizerFailure)
        );
        assert_eq!(tabs_noop_result(none, TabsMethod::Activate), None);
        // Capacitor inherits the organizer and setGroup no-ops.
        assert_eq!(
            tabs_noop_result(TabsPlatform::Capacitor, TabsMethod::RunOrganizerAction),
            Some(TabsNoopResult::OrganizerFailure)
        );
    }

    #[test]
    fn capacitor_create_normalizes_options() {
        assert_eq!(
            capacitor_create_tab(CreateTabOptions {
                route: Some("/watch/abc"),
                url: Some("https://example.com"),
                title: None,
                make_active: None,
                is_incognito: None,
            }),
            CapacitorCreateTab {
                route: Some("/watch/abc"),
                title: "",
                make_active: true,
                is_incognito: false,
            }
        );
        let explicit = capacitor_create_tab(CreateTabOptions {
            title: Some("Title"),
            make_active: Some(false),
            is_incognito: Some(true),
            ..Default::default()
        });
        assert_eq!(explicit.title, "Title");
        assert!(!explicit.make_active);
        assert!(explicit.is_incognito);
    }

    #[test]
    fn close_results_per_platform() {
        assert!(close_has_remaining_tabs(
            TabsPlatform::Electron,
            Some(Some(true))
        ));
        assert!(!close_has_remaining_tabs(
            TabsPlatform::Electron,
            Some(Some(false))
        ));
        assert!(!close_has_remaining_tabs(
            TabsPlatform::Electron,
            Some(None)
        ));
        assert!(!close_has_remaining_tabs(TabsPlatform::Electron, None));
        assert!(close_has_remaining_tabs(TabsPlatform::Capacitor, None));
        assert!(!close_has_remaining_tabs(TabsPlatform::None, None));
    }

    #[test]
    fn close_multiple_failure_reports_tabs_remaining() {
        assert!(close_multiple_has_remaining_tabs(
            TabsPlatform::Electron,
            Err(())
        ));
        assert!(!close_multiple_has_remaining_tabs(
            TabsPlatform::Electron,
            Ok(None)
        ));
        assert!(!close_multiple_has_remaining_tabs(
            TabsPlatform::Capacitor,
            Err(())
        ));
    }

    #[test]
    fn synced_session_activates_only_the_last_tab() {
        assert_eq!(
            electron_synced_session_plan(&[Some("One"), None, Some("Three")]),
            [
                SyncedSessionTab {
                    title: "One",
                    make_active: false
                },
                SyncedSessionTab {
                    title: "",
                    make_active: false
                },
                SyncedSessionTab {
                    title: "Three",
                    make_active: true
                },
            ]
        );
        assert!(electron_synced_session_plan(&[]).is_empty());
        assert!(open_synced_session_result(TabsPlatform::Electron));
        assert!(open_synced_session_result(TabsPlatform::Capacitor));
        assert!(!open_synced_session_result(TabsPlatform::None));
        assert!(set_selected_keeps_selection(TabsPlatform::Electron));
        assert!(!set_selected_keeps_selection(TabsPlatform::Capacitor));
        assert!(reorder_returns_request_id(TabsPlatform::Electron));
        assert!(!reorder_returns_request_id(TabsPlatform::None));
    }
}
