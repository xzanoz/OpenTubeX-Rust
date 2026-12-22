//! The startup decisions of `src/renderer/main.js`. The name carries the
//! folder because `src/preload/main.js` is ported separately as
//! `preload_main`.
//!
//! Caller boundary: Vue app creation, router/store/i18n installation,
//! dynamic imports, datastore opens, `localStorage`, the DOM, Electron's
//! `window.ftElectron` listeners, and every helper it installs stay with
//! the caller, which supplies the build flags (`IS_ELECTRON`, `IS_ANDROID`,
//! `IS_CAPACITOR`, `IS_NATIVE`, `NODE_ENV`) and executes the plan in source
//! order. There is no direct JavaScript unit test for this file, so the
//! tests below follow the branches of the source instead.

/// Build-time platform flags the decisions read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Build {
    pub is_electron: bool,
    pub is_android: bool,
    pub is_capacitor: bool,
    pub is_native: bool,
    pub is_development: bool,
}

/// `installNetworkFetch` options: the persisted privacy choice loads
/// before the first probe, so internet checks start disabled; Electron
/// disables CORS and supplies its request-error lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkFetchPlan {
    pub check_internet: bool,
    pub internet_checks_enabled: bool,
    pub cors_disabled: bool,
    pub electron_request_error: bool,
}

pub fn network_fetch_plan(build: Build) -> NetworkFetchPlan {
    NetworkFetchPlan {
        check_internet: true,
        internet_checks_enabled: false,
        cors_disabled: build.is_electron,
        electron_request_error: build.is_electron,
    }
}

/// `app.config.performance` is development-only.
pub fn performance_tracking(build: Build) -> bool {
    build.is_development
}

/// The Android background renderer runs background tasks instead of
/// starting the app; its datastore import would load NeDB at startup,
/// which throws in the desktop app, so it loads only on that path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererStart {
    BackgroundTasks,
    StartApp,
}

pub fn renderer_start(is_android_background_renderer: bool) -> RendererStart {
    if is_android_background_renderer {
        RendererStart::BackgroundTasks
    } else {
        RendererStart::StartApp
    }
}

/// Which subscription-cache read overlaps the startup datastore opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionPrefetch {
    None,
    /// The compact startup snapshot from IndexedDB, when available.
    Snapshot,
    All,
}

pub fn subscription_prefetch(build: Build, has_snapshot_prefetch: bool) -> SubscriptionPrefetch {
    if !build.is_capacitor {
        SubscriptionPrefetch::None
    } else if has_snapshot_prefetch {
        SubscriptionPrefetch::Snapshot
    } else {
        SubscriptionPrefetch::All
    }
}

/// A saved Capacitor tab session, reduced to what startup reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedSession {
    pub active_tab_id: Option<String>,
    /// `(tab id, route fullPath)`; `None` path for a tab without one.
    pub tabs: Vec<(String, Option<String>)>,
}

/// The initial route to preload: the active tab's path, else the first
/// tab's, only when it is an in-app path. A corrupt or missing session
/// preloads nothing (the source swallows the parse error).
pub fn initial_route_to_preload(session: Option<&SavedSession>) -> Option<&str> {
    let session = session?;
    let active = session
        .active_tab_id
        .as_ref()
        .and_then(|id| session.tabs.iter().find(|(tab_id, _)| tab_id == id));
    let path = active.or_else(|| session.tabs.first())?.1.as_deref()?;
    path.starts_with('/').then_some(path)
}

/// When the metered-network observer starts: after the Android datastore
/// reads (a restored Watch page picks its starting quality once loaded,
/// which takes longer than this answer), or right away elsewhere. Either
/// outcome of the reads starts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeteredObservation {
    AfterDatastores,
    Immediately,
}

pub fn metered_observation(build: Build) -> MeteredObservation {
    if build.is_android {
        MeteredObservation::AfterDatastores
    } else {
        MeteredObservation::Immediately
    }
}

/// Whether startup must open the library through the handover/datastore
/// path at all: the web app's library lives in browser storage, which can
/// be unavailable or held by another tab; native non-Android builds skip
/// straight to mounting.
pub fn opens_library(build: Build) -> bool {
    build.is_android || !build.is_native
}

/// Capacitor never hands the library over between tabs.
pub fn checks_library_handover(build: Build) -> bool {
    opens_library(build) && !build.is_capacitor
}

/// What startup shows once the router is ready and the library path ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupOutcome {
    Mount,
    /// Another tab holds the library: the storage screen, without reading
    /// or writing app storage.
    StorageInUseElsewhere,
    /// Storage unavailable (plain http, failed open): the storage screen
    /// with the error.
    StorageError,
}

pub fn startup_outcome(
    build: Build,
    library_in_use_elsewhere: bool,
    storage_failed: bool,
) -> StartupOutcome {
    if !opens_library(build) {
        StartupOutcome::Mount
    } else if checks_library_handover(build) && library_in_use_elsewhere {
        StartupOutcome::StorageInUseElsewhere
    } else if storage_failed {
        StartupOutcome::StorageError
    } else {
        StartupOutcome::Mount
    }
}

/// On takeover, pending setting writes get this long to settle before the
/// library closes anyway.
pub const SETTING_WRITES_TIMEOUT_MS: u64 = 3000;

/// Whether to keep waiting for setting writes: stop when none are pending
/// or the timeout won the race.
pub fn keep_waiting_for_setting_writes(pending: bool, timed_out: bool) -> bool {
    pending && !timed_out
}

/// Native page scrollbar only on Capacitor.
pub fn native_page_scrollbar(build: Build) -> bool {
    build.is_capacitor
}

/// The Electron settings-window request: toggling while it is open on a
/// view other than about/downloads hides it; anything else shows the
/// requested view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsWindowAction {
    Hide,
    Show,
}

pub fn settings_window_action(
    toggle: bool,
    window_open: bool,
    current_view: &str,
) -> SettingsWindowAction {
    let open_elsewhere = window_open && !matches!(current_view, "about" | "downloads");
    if toggle && open_elsewhere {
        SettingsWindowAction::Hide
    } else {
        SettingsWindowAction::Show
    }
}

/// A change-view request navigates only with a route; a missing tab id
/// falls back to the active tab. Returns the tab to push to.
pub fn change_view_tab<'a>(
    route: Option<&str>,
    tab_id: Option<&'a str>,
    active_tab_id: &'a str,
) -> Option<&'a str> {
    route.filter(|route| !route.is_empty())?;
    Some(tab_id.unwrap_or(active_tab_id))
}

/// yt-dlp download history loads only where yt-dlp is supported and this
/// is not the background renderer; events buffer first either way, and
/// Capacitor waits for the startup splash to hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadsLoad {
    None,
    WhenSplashHidden,
    Immediately,
}

pub fn downloads_load(
    supports_yt_dlp: bool,
    is_android_background_renderer: bool,
    build: Build,
) -> DownloadsLoad {
    if !supports_yt_dlp || is_android_background_renderer {
        DownloadsLoad::None
    } else if build.is_capacitor {
        DownloadsLoad::WhenSplashHidden
    } else {
        DownloadsLoad::Immediately
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build() -> Build {
        Build::default()
    }

    #[test]
    fn network_fetch_and_performance_follow_the_build() {
        let electron = Build {
            is_electron: true,
            is_native: true,
            ..build()
        };
        assert_eq!(
            network_fetch_plan(electron),
            NetworkFetchPlan {
                check_internet: true,
                internet_checks_enabled: false,
                cors_disabled: true,
                electron_request_error: true,
            }
        );
        assert!(!network_fetch_plan(build()).cors_disabled);
        assert!(performance_tracking(Build {
            is_development: true,
            ..build()
        }));
        assert!(!performance_tracking(build()));
    }

    #[test]
    fn the_background_renderer_never_starts_the_app() {
        assert_eq!(renderer_start(true), RendererStart::BackgroundTasks);
        assert_eq!(renderer_start(false), RendererStart::StartApp);
        assert_eq!(downloads_load(true, true, build()), DownloadsLoad::None);
    }

    #[test]
    fn subscription_prefetch_is_capacitor_only() {
        let capacitor = Build {
            is_capacitor: true,
            is_native: true,
            ..build()
        };
        assert_eq!(
            subscription_prefetch(capacitor, true),
            SubscriptionPrefetch::Snapshot
        );
        assert_eq!(
            subscription_prefetch(capacitor, false),
            SubscriptionPrefetch::All
        );
        assert_eq!(
            subscription_prefetch(build(), true),
            SubscriptionPrefetch::None
        );
    }

    #[test]
    fn the_active_tab_route_preloads_when_it_is_an_in_app_path() {
        let session = SavedSession {
            active_tab_id: Some("b".to_string()),
            tabs: vec![
                ("a".to_string(), Some("/home".to_string())),
                ("b".to_string(), Some("/watch/abc".to_string())),
            ],
        };
        assert_eq!(initial_route_to_preload(Some(&session)), Some("/watch/abc"));
        // An unknown active id falls back to the first tab.
        let session = SavedSession {
            active_tab_id: Some("gone".to_string()),
            ..session.clone()
        };
        assert_eq!(initial_route_to_preload(Some(&session)), Some("/home"));
        // External or missing paths preload nothing.
        let session = SavedSession {
            active_tab_id: None,
            tabs: vec![("a".to_string(), Some("https://example.com".to_string()))],
        };
        assert_eq!(initial_route_to_preload(Some(&session)), None);
        assert_eq!(initial_route_to_preload(None), None);
        assert_eq!(
            initial_route_to_preload(Some(&SavedSession::default())),
            None
        );
    }

    #[test]
    fn library_opening_and_the_storage_screen() {
        let android = Build {
            is_android: true,
            is_capacitor: true,
            is_native: true,
            ..build()
        };
        assert!(opens_library(android));
        assert!(!checks_library_handover(android));
        assert_eq!(startup_outcome(android, true, false), StartupOutcome::Mount);
        assert_eq!(
            startup_outcome(android, false, true),
            StartupOutcome::StorageError
        );

        // Web: handover checked, another tab wins over a later failure.
        assert!(checks_library_handover(build()));
        assert_eq!(
            startup_outcome(build(), true, true),
            StartupOutcome::StorageInUseElsewhere
        );
        assert_eq!(
            startup_outcome(build(), false, true),
            StartupOutcome::StorageError
        );
        assert_eq!(
            startup_outcome(build(), false, false),
            StartupOutcome::Mount
        );

        // Native non-Android (Electron) mounts without the library path.
        let electron = Build {
            is_electron: true,
            is_native: true,
            ..build()
        };
        assert!(!opens_library(electron));
        assert_eq!(startup_outcome(electron, true, true), StartupOutcome::Mount);
    }

    #[test]
    fn metered_observation_scrollbars_and_setting_write_wait() {
        assert_eq!(
            metered_observation(Build {
                is_android: true,
                ..build()
            }),
            MeteredObservation::AfterDatastores
        );
        assert_eq!(
            metered_observation(build()),
            MeteredObservation::Immediately
        );
        assert!(native_page_scrollbar(Build {
            is_capacitor: true,
            ..build()
        }));
        assert!(!native_page_scrollbar(build()));
        assert!(keep_waiting_for_setting_writes(true, false));
        assert!(!keep_waiting_for_setting_writes(true, true));
        assert!(!keep_waiting_for_setting_writes(false, false));
        assert_eq!(SETTING_WRITES_TIMEOUT_MS, 3000);
    }

    #[test]
    fn electron_window_and_view_requests() {
        assert_eq!(
            settings_window_action(true, true, "general"),
            SettingsWindowAction::Hide
        );
        assert_eq!(
            settings_window_action(true, true, "about"),
            SettingsWindowAction::Show
        );
        assert_eq!(
            settings_window_action(true, true, "downloads"),
            SettingsWindowAction::Show
        );
        assert_eq!(
            settings_window_action(true, false, "general"),
            SettingsWindowAction::Show
        );
        assert_eq!(
            settings_window_action(false, true, "general"),
            SettingsWindowAction::Show
        );

        assert_eq!(
            change_view_tab(Some("/watch"), Some("tab2"), "tab1"),
            Some("tab2")
        );
        assert_eq!(change_view_tab(Some("/watch"), None, "tab1"), Some("tab1"));
        assert_eq!(change_view_tab(None, Some("tab2"), "tab1"), None);
        assert_eq!(change_view_tab(Some(""), None, "tab1"), None);
    }

    #[test]
    fn downloads_load_timing() {
        let capacitor = Build {
            is_capacitor: true,
            ..build()
        };
        assert_eq!(
            downloads_load(true, false, capacitor),
            DownloadsLoad::WhenSplashHidden
        );
        assert_eq!(
            downloads_load(true, false, build()),
            DownloadsLoad::Immediately
        );
        assert_eq!(downloads_load(false, false, build()), DownloadsLoad::None);
    }
}
