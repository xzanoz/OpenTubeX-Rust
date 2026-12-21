//! Port of `src/renderer/helpers/loadTabAvatars.js`.
//! The unit tests below mirror `tests/unit/load-tab-avatars.test.mjs`.
//!
//! Fetching channel/video metadata, downloading and caching the image, the
//! store, and the fallback toast stay with the caller: it runs one attempt
//! per [`load_tab_avatar`] call through a closure and drives the shared
//! four-slot [`AvatarLoadQueue`] around overlapping loads, exactly where
//! the JavaScript semaphore sat.

pub const TAB_AVATAR_LOAD_CONCURRENCY: usize = 4;

/// A tab, reduced to the fields avatar loading reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabAvatarTab {
    pub id: String,
    pub route_path: Option<String>,
    /// `getTabAvatarUrl(tab)`; `None` when the tab has no icon yet.
    pub avatar_url: Option<String>,
}

/// The icon-less channel and watch tabs among `tabs`.
pub fn get_missing_tab_avatar_tabs(tabs: &[TabAvatarTab]) -> Vec<TabAvatarTab> {
    tabs.iter()
        .filter(|tab| {
            tab.avatar_url.is_none()
                && tab.route_path.as_deref().is_some_and(|path| {
                    path.starts_with("/channel/") || path.starts_with("/watch/")
                })
        })
        .cloned()
        .collect()
}

/// The shared load semaphore: overlapping calls share four slots through
/// metadata, image download, and caching. A finished load hands its slot
/// directly to a waiter instead of freeing it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AvatarLoadQueue {
    active: usize,
    waiters: usize,
}

impl AvatarLoadQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn waiters(&self) -> usize {
        self.waiters
    }

    /// Starts a load now (`true`) or queues it behind the occupied slots
    /// (`false`); a queued load starts when [`AvatarLoadQueue::release`]
    /// hands it a slot.
    pub fn acquire(&mut self) -> bool {
        if self.active >= TAB_AVATAR_LOAD_CONCURRENCY {
            self.waiters += 1;
            false
        } else {
            self.active += 1;
            true
        }
    }

    /// Ends a load, handing the occupied slot directly to a waiter.
    /// Returns whether a queued load starts in its place.
    pub fn release(&mut self) -> bool {
        if self.waiters > 0 {
            self.waiters -= 1;
            true
        } else {
            self.active = self.active.saturating_sub(1);
            false
        }
    }
}

/// What a tab route's avatar resolves from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvatarRoute {
    Channel(String),
    Video(String),
}

/// The channel or video a route path names, if either.
pub fn avatar_route(path: &str) -> Option<AvatarRoute> {
    for (prefix, is_channel) in [("/channel/", true), ("/watch/", false)] {
        if let Some(rest) = path.strip_prefix(prefix) {
            let id = rest.split('/').next().unwrap_or_default();
            if !id.is_empty() {
                return Some(if is_channel {
                    AvatarRoute::Channel(id.to_string())
                } else {
                    AvatarRoute::Video(id.to_string())
                });
            }
        }
    }
    None
}

/// Protocol-relative avatar URLs get `https:`; anything else passes through.
pub fn normalize_avatar_url(url: Option<String>) -> Option<String> {
    match url {
        Some(url) if url.starts_with("//") => Some(format!("https:{url}")),
        other => other,
    }
}

/// The store settings one avatar load reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvatarLoadSettings {
    /// `getBackendPreference`, e.g. `"local"` or `"invidious"`.
    pub backend_preference: String,
    pub backend_fallback: bool,
    pub show_tab_icons: bool,
    /// The tab's current route path, for the navigated-away check.
    pub current_route_path: Option<String>,
}

/// Loads one tab's avatar: the preferred backend first (with the caller's
/// preferred-API signal), then, when that produced nothing and fallback is
/// on, the other backend, unless the tab navigated away meanwhile.
/// `attempt(use_local_api, with_signal)` resolves and caches the avatar;
/// `on_fallback_toast` fires where JavaScript shows the Invidious toast.
pub fn load_tab_avatar(
    tab: &TabAvatarTab,
    settings: &AvatarLoadSettings,
    attempt: &mut dyn FnMut(bool, bool) -> Result<bool, String>,
    on_fallback_toast: &mut dyn FnMut(&str),
) -> Result<bool, String> {
    let Some(route_path) = tab.route_path.as_deref() else {
        return Ok(false);
    };
    let use_local_api = settings.backend_preference == "local";
    // A request that falls back to the other API fails at once when its
    // server is unreachable.
    let mut cached = match attempt(use_local_api, true) {
        Ok(cached) => cached,
        Err(error) => {
            if !settings.backend_fallback {
                return Err(error);
            }
            false
        }
    };

    // Main rejects the avatar of a tab that navigated away, which is no
    // backend failure.
    if !cached
        && settings.backend_fallback
        && settings.show_tab_icons
        && settings.current_route_path.as_deref() == Some(route_path)
    {
        if !use_local_api {
            on_fallback_toast(&settings.backend_preference);
        }
        cached = attempt(!use_local_api, false)?;
    }
    Ok(cached)
}

/// The `{ loaded, failed }` tally of `loadMissingTabAvatars`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AvatarLoadCounts {
    pub loaded: usize,
    pub failed: usize,
}

/// Tallies per-tab results in order; rejected loads count as failed and
/// are reported through `on_error`, as JavaScript logs them.
pub fn count_avatar_loads(
    results: &[Result<bool, String>],
    on_error: &mut dyn FnMut(&str),
) -> AvatarLoadCounts {
    let mut counts = AvatarLoadCounts::default();
    for result in results {
        match result {
            Ok(true) => counts.loaded += 1,
            Ok(false) => counts.failed += 1,
            Err(reason) => {
                counts.failed += 1;
                on_error(reason);
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, path: &str) -> TabAvatarTab {
        TabAvatarTab {
            id: id.to_string(),
            route_path: Some(path.to_string()),
            avatar_url: None,
        }
    }

    #[test]
    fn overlapping_loads_share_four_slots_through_failure() {
        for fail_first in [false, true] {
            // Two overlapping calls of three tabs each, as in the JS test:
            // the second call waits for the first call's occupied slots.
            let mut queue = AvatarLoadQueue::new();
            let mut started = 0;
            let mut maximum_active = 0;
            for _ in 0..6 {
                if queue.acquire() {
                    started += 1;
                }
                maximum_active = maximum_active.max(queue.active());
            }
            assert_eq!(
                started, 4,
                "the second call must wait for the first call's occupied slots"
            );
            assert_eq!(queue.active(), 4);

            // One download finishes (or fails): a queued request starts at once.
            assert!(queue.release());
            started += 1;
            assert_eq!(
                started, 5,
                "a queued request starts as soon as one image download finishes"
            );
            assert_eq!(queue.active(), 4);

            while queue.active() > 0 || queue.waiters() > 0 {
                if queue.release() {
                    started += 1;
                }
            }
            assert_eq!(started, 6);
            assert_eq!(maximum_active, 4);
            assert_eq!(queue.active(), 0);

            let mut errors = Vec::new();
            let first: Vec<Result<bool, String>> = if fail_first {
                vec![
                    Err("Avatar download failed".to_string()),
                    Ok(true),
                    Ok(true),
                ]
            } else {
                vec![Ok(true), Ok(true), Ok(true)]
            };
            let counts = count_avatar_loads(&first, &mut |error| errors.push(error.to_string()));
            assert_eq!(counts.loaded, if fail_first { 2 } else { 3 });
            assert_eq!(counts.failed, if fail_first { 1 } else { 0 });
            assert_eq!(errors.len(), if fail_first { 1 } else { 0 });
            let second = count_avatar_loads(&[Ok(true), Ok(true), Ok(true)], &mut |_| {});
            assert_eq!((second.loaded, second.failed), (3, 0));
        }
    }

    #[test]
    fn both_backends_resolve_watch_tabs_and_missing_tabs_are_filtered() {
        for backend in ["local", "invidious"] {
            let settings = AvatarLoadSettings {
                backend_preference: backend.to_string(),
                backend_fallback: false,
                show_tab_icons: true,
                current_route_path: Some("/watch/video-0".to_string()),
            };
            let mut attempts = Vec::new();
            let loaded = load_tab_avatar(
                &tab("tab-0", "/watch/video-0"),
                &settings,
                &mut |use_local, with_signal| {
                    attempts.push((use_local, with_signal));
                    Ok(true)
                },
                &mut |_| panic!("no fallback toast without fallback"),
            );
            assert_eq!(loaded, Ok(true));
            assert_eq!(attempts, vec![(backend == "local", true)]);
        }

        let mut with_avatar = tab("tab-1", "/watch/video-1");
        with_avatar.avatar_url = Some("https://images.test/avatar.png".to_string());
        let tabs = vec![
            tab("tab-0", "/channel/UCx"),
            with_avatar,
            tab("tab-2", "/subscriptions"),
            TabAvatarTab::default(),
        ];
        let missing = get_missing_tab_avatar_tabs(&tabs);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, "tab-0");
        assert_eq!(
            avatar_route("/channel/UCx/videos"),
            Some(AvatarRoute::Channel("UCx".to_string()))
        );
        assert_eq!(
            avatar_route("/watch/abc"),
            Some(AvatarRoute::Video("abc".to_string()))
        );
        assert_eq!(avatar_route("/watch/"), None);
        assert_eq!(
            normalize_avatar_url(Some("//images.test/a.png".to_string())),
            Some("https://images.test/a.png".to_string())
        );
        assert_eq!(normalize_avatar_url(None), None);
    }

    #[test]
    fn fallback_retries_the_other_backend_unless_the_tab_moved() {
        let settings = AvatarLoadSettings {
            backend_preference: "invidious".to_string(),
            backend_fallback: true,
            show_tab_icons: true,
            current_route_path: Some("/watch/video-0".to_string()),
        };
        let mut attempts = Vec::new();
        let mut toasts = Vec::new();
        let loaded = load_tab_avatar(
            &tab("tab-0", "/watch/video-0"),
            &settings,
            &mut |use_local, with_signal| {
                attempts.push((use_local, with_signal));
                if use_local {
                    Ok(true)
                } else {
                    Err("unreachable".to_string())
                }
            },
            &mut |backend| toasts.push(backend.to_string()),
        );
        assert_eq!(loaded, Ok(true));
        assert_eq!(attempts, vec![(false, true), (true, false)]);
        assert_eq!(toasts, vec!["invidious".to_string()]);

        // Navigated away: no fallback attempt.
        let moved = AvatarLoadSettings {
            current_route_path: Some("/watch/other".to_string()),
            ..settings
        };
        let loaded = load_tab_avatar(
            &tab("tab-0", "/watch/video-0"),
            &moved,
            &mut |_, _| Ok(false),
            &mut |_| panic!("no toast for a tab that moved"),
        );
        assert_eq!(loaded, Ok(false));
    }
}
