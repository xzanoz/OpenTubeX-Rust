//! Port of the pure decisions in `src/renderer/tabs/TabContext.js`.
//!
//! Caller boundary: Vue injection, the store, the tab navigation service,
//! avatar caching and storage stay with the caller. It resolves routes to
//! full paths, reads tab titles and settings, parses the external-media
//! URL, and performs the title/avatar writes this module selects. The
//! route-to-avatar-path mapping (`getTabAvatarPath`) also stays with the
//! caller, which passes its result in. No JavaScript unit test covers this
//! file, so the tests below follow the source branches.

/// The injection keys' symbol descriptions, in source order.
pub const TAB_ID_KEY: &str = "logical-tab-id";
pub const TAB_PRESENTED_KEY: &str = "logical-tab-presented";
pub const TAB_LIFECYCLE_KEY: &str = "logical-tab-lifecycle";
pub const TAB_FOREGROUND_KEY: &str = "logical-tab-foreground";
pub const BROWSING_SUSPENDED_KEY: &str = "browsing-suspended";
pub const WATCH_NAVIGATION_KEY: &str = "watch-navigation";
pub const PLAY_IN_BACKGROUND_KEY: &str = "play-in-background";

/// Whether a page belongs to an incognito tab. A closing tab leaves the
/// store before its pages save on unmount, so the answer latches: once
/// incognito, always incognito.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncognitoLatch {
    incognito: bool,
}

impl IncognitoLatch {
    pub fn new() -> Self {
        IncognitoLatch::default()
    }

    /// Folds in the store's current answer and returns the latched one.
    pub fn update(&mut self, store_says_incognito: bool) -> bool {
        self.incognito = self.incognito || store_says_incognito;
        self.incognito
    }
}

/// Whether the tab already has a title worth keeping over a placeholder:
/// its content title, else its title, when that is set and is not just
/// the route's full path. Empty strings count as unset, as in the source.
pub fn has_known_title(
    content_title: Option<&str>,
    title: Option<&str>,
    route_full_path: Option<&str>,
) -> bool {
    let title = [content_title, title]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty());
    match title {
        Some(title) => Some(title) != route_full_path,
        None => false,
    }
}

/// Whether a browsing page tracks its own route for title publishing:
/// browsing pages stay mounted behind Watch, but a page with watch
/// navigation, no tab, or no route does not.
pub fn tracks_browsing_route(
    has_watch_navigation: bool,
    tab_id: Option<&str>,
    has_route: bool,
) -> bool {
    !has_watch_navigation && tab_id.is_some_and(|id| !id.is_empty()) && has_route
}

/// Where a submitted title goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleAction {
    /// A placeholder that must not replace a known title.
    DropPlaceholder,
    /// The page is not the tab's current browsing route; the title is
    /// remembered for when it becomes current again.
    RememberOnly,
    /// The page unmounted before publishing.
    DropUnmounted,
    /// The detached watch navigation takes the title.
    WatchNavigation { title: String, placeholder: bool },
    /// The named tab takes the title (native builds).
    Tab {
        tab_id: String,
        title: String,
        placeholder: bool,
    },
    /// The app title takes it.
    AppTitle { title: String, placeholder: bool },
}

/// The inputs `publishTitle` reads besides the title itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct PublishContext<'a> {
    /// Watch navigation is present and detached.
    pub watch_detached: bool,
    /// Native build (`process.env.IS_NATIVE`).
    pub is_native: bool,
    pub tab_id: Option<&'a str>,
    pub active_tab_id: Option<&'a str>,
}

/// A page's title publisher: its mount state, the browsing route it
/// tracks (if any), and the last title it submitted for that route.
#[derive(Clone, Debug)]
pub struct TabTitle {
    mounted: bool,
    browsing_route_key: Option<String>,
    remembered: Option<(String, bool, String)>,
}

impl TabTitle {
    /// `browsing_route_key` is the resolved full path of the page's own
    /// route when [`tracks_browsing_route`] holds, else `None`.
    pub fn new(browsing_route_key: Option<String>) -> Self {
        TabTitle {
            mounted: true,
            browsing_route_key,
            remembered: None,
        }
    }

    pub fn unmount(&mut self) {
        self.mounted = false;
    }

    /// Submits a title. `placeholder` marks a stand-in shown while the
    /// page loads. `is_current_browsing_route` is the caller's comparison
    /// of the tab's route with this page's, read only when tracking.
    pub fn submit(
        &mut self,
        title: &str,
        placeholder: bool,
        known_title: bool,
        is_current_browsing_route: bool,
        context: PublishContext<'_>,
    ) -> TitleAction {
        if placeholder && known_title {
            return TitleAction::DropPlaceholder;
        }
        if let Some(route_key) = &self.browsing_route_key {
            self.remembered = Some((title.to_string(), placeholder, route_key.clone()));
            if !is_current_browsing_route {
                return TitleAction::RememberOnly;
            }
        }
        self.publish(title, placeholder, context)
    }

    /// The browsing route became current or stopped being current. On
    /// becoming current, the remembered title for this route republishes.
    pub fn browsing_route_changed(
        &mut self,
        current: bool,
        context: PublishContext<'_>,
    ) -> Option<TitleAction> {
        if !current {
            return None;
        }
        let (title, placeholder, full_path) = self.remembered.clone()?;
        if Some(&full_path) != self.browsing_route_key.as_ref() {
            return None;
        }
        Some(self.publish(&title, placeholder, context))
    }

    fn publish(&self, title: &str, placeholder: bool, context: PublishContext<'_>) -> TitleAction {
        if !self.mounted {
            return TitleAction::DropUnmounted;
        }
        if context.watch_detached {
            return TitleAction::WatchNavigation {
                title: title.to_string(),
                placeholder,
            };
        }
        let target = if context.is_native {
            context.tab_id.or(context.active_tab_id)
        } else {
            None
        };
        match target {
            Some(tab_id) => TitleAction::Tab {
                tab_id: tab_id.to_string(),
                title: title.to_string(),
                placeholder,
            },
            None => TitleAction::AppTitle {
                title: title.to_string(),
                placeholder,
            },
        }
    }
}

/// The avatar cache key for a route. External media keys on the full
/// route (path, query and hash) so each site keeps its own avatar; other
/// routes use the caller's `getTabAvatarPath` result. The caller parses
/// the URL and passes the serialized query (empty when it has no
/// parameters) and the hash (with its `#`, empty when absent).
pub fn avatar_route_key(
    route_path: Option<&str>,
    external_pathname: &str,
    external_query: &str,
    external_hash: &str,
    plain_avatar_path: Option<&str>,
) -> Option<String> {
    if route_path != Some("/external-media") {
        return plain_avatar_path.map(str::to_string);
    }
    let query = if external_query.is_empty() {
        String::new()
    } else {
        format!("?{external_query}")
    };
    Some(format!("{external_pathname}{query}{external_hash}"))
}

/// Whether an avatar URL may be cached for the tab at all, before the
/// route key and URL checks: mounted, not detached watch navigation,
/// Electron, a tab to cache for, and tab icons shown.
pub fn avatar_caching_allowed(
    mounted: bool,
    watch_detached: bool,
    is_electron: bool,
    tab_id: Option<&str>,
    show_tab_icons: bool,
) -> bool {
    mounted
        && !watch_detached
        && is_electron
        && tab_id.is_some_and(|id| !id.is_empty())
        && show_tab_icons
}

/// Whether a specific avatar may be cached: a route key exists and the
/// URL is a non-empty string.
pub fn avatar_cacheable(route_key: Option<&str>, avatar_url: Option<&str>) -> bool {
    route_key.is_some() && avatar_url.is_some_and(|url| !url.is_empty())
}

/// Whether a finished avatar cache still belongs to the tab's route, so
/// the legacy avatar may be removed: still mounted, still attached, and
/// the tab's route key unchanged.
pub fn avatar_still_current(
    mounted: bool,
    watch_detached: bool,
    current_route_key: Option<&str>,
    route_key: &str,
) -> bool {
    mounted && !watch_detached && current_route_key == Some(route_key)
}

/// Whether lifecycle hooks register: only with both a tab and a
/// lifecycle registry; otherwise the caller gets a no-op unregister.
pub fn lifecycle_registers(tab_id: Option<&str>, has_lifecycle: bool) -> bool {
    tab_id.is_some_and(|id| !id.is_empty()) && has_lifecycle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incognito_latches() {
        let mut latch = IncognitoLatch::new();
        assert!(!latch.update(false));
        assert!(latch.update(true));
        // The tab left the store; the answer stays.
        assert!(latch.update(false));
    }

    #[test]
    fn known_title_rules() {
        assert!(has_known_title(Some("Video"), None, Some("/watch?v=1")));
        assert!(has_known_title(
            Some(""),
            Some("Channel"),
            Some("/channel/x")
        ));
        assert!(has_known_title(None, Some("Channel"), None));
        assert!(!has_known_title(None, None, Some("/watch")));
        assert!(!has_known_title(Some(""), Some(""), Some("/watch")));
        // A title that is just the route does not count.
        assert!(!has_known_title(
            Some("/watch?v=1"),
            None,
            Some("/watch?v=1")
        ));
        // The content title wins over the plain one for the comparison.
        assert!(!has_known_title(
            Some("/watch?v=1"),
            Some("Video"),
            Some("/watch?v=1")
        ));
    }

    #[test]
    fn browsing_route_tracking_gate() {
        assert!(tracks_browsing_route(false, Some("tab1"), true));
        assert!(!tracks_browsing_route(true, Some("tab1"), true));
        assert!(!tracks_browsing_route(false, None, true));
        assert!(!tracks_browsing_route(false, Some(""), true));
        assert!(!tracks_browsing_route(false, Some("tab1"), false));
    }

    fn context() -> PublishContext<'static> {
        PublishContext {
            tab_id: Some("tab1"),
            active_tab_id: Some("active"),
            ..PublishContext::default()
        }
    }

    #[test]
    fn placeholder_yields_to_a_known_title() {
        let mut publisher = TabTitle::new(None);
        assert_eq!(
            publisher.submit("Loading", true, true, false, context()),
            TitleAction::DropPlaceholder
        );
        assert_eq!(
            publisher.submit("Loading", true, false, false, context()),
            TitleAction::AppTitle {
                title: "Loading".to_string(),
                placeholder: true
            }
        );
        assert!(matches!(
            publisher.submit("Real", false, true, false, context()),
            TitleAction::AppTitle { .. }
        ));
    }

    #[test]
    fn publish_targets_in_source_order() {
        let mut publisher = TabTitle::new(None);
        let detached = PublishContext {
            watch_detached: true,
            is_native: true,
            ..context()
        };
        assert!(matches!(
            publisher.submit("T", false, false, false, detached),
            TitleAction::WatchNavigation { .. }
        ));
        let native = PublishContext {
            is_native: true,
            ..context()
        };
        assert_eq!(
            publisher.submit("T", false, false, false, native),
            TitleAction::Tab {
                tab_id: "tab1".to_string(),
                title: "T".to_string(),
                placeholder: false
            }
        );
        // Native without a tab falls back to the active tab.
        let native_no_tab = PublishContext {
            is_native: true,
            tab_id: None,
            ..context()
        };
        assert!(matches!(
            publisher.submit("T", false, false, false, native_no_tab),
            TitleAction::Tab { ref tab_id, .. } if tab_id == "active"
        ));
        // Non-native always takes the app title.
        assert!(matches!(
            publisher.submit("T", false, false, false, context()),
            TitleAction::AppTitle { .. }
        ));
        publisher.unmount();
        assert_eq!(
            publisher.submit("T", false, false, false, context()),
            TitleAction::DropUnmounted
        );
    }

    #[test]
    fn browsing_title_waits_for_its_route() {
        let mut publisher = TabTitle::new(Some("/subscriptions".to_string()));
        assert_eq!(
            publisher.submit("Subs", false, false, false, context()),
            TitleAction::RememberOnly
        );
        assert_eq!(publisher.browsing_route_changed(false, context()), None);
        assert_eq!(
            publisher.browsing_route_changed(true, context()),
            Some(TitleAction::AppTitle {
                title: "Subs".to_string(),
                placeholder: false
            })
        );
        // A current-route submit publishes right away and re-remembers.
        assert!(matches!(
            publisher.submit("Subs 2", false, false, true, context()),
            TitleAction::AppTitle { .. }
        ));
    }

    #[test]
    fn avatar_route_keys() {
        assert_eq!(
            avatar_route_key(Some("/watch"), "", "", "", Some("watch")),
            Some("watch".to_string())
        );
        assert_eq!(avatar_route_key(None, "", "", "", None), None);
        assert_eq!(
            avatar_route_key(
                Some("/external-media"),
                "/external-media",
                "url=https%3A%2F%2Fexample.com",
                "#part",
                Some("ignored")
            ),
            Some("/external-media?url=https%3A%2F%2Fexample.com#part".to_string())
        );
        assert_eq!(
            avatar_route_key(Some("/external-media"), "/external-media", "", "", None),
            Some("/external-media".to_string())
        );
    }

    #[test]
    fn avatar_gates() {
        assert!(avatar_caching_allowed(true, false, true, Some("t"), true));
        assert!(!avatar_caching_allowed(false, false, true, Some("t"), true));
        assert!(!avatar_caching_allowed(true, true, true, Some("t"), true));
        assert!(!avatar_caching_allowed(true, false, false, Some("t"), true));
        assert!(!avatar_caching_allowed(true, false, true, None, true));
        assert!(!avatar_caching_allowed(true, false, true, Some("t"), false));
        assert!(avatar_cacheable(
            Some("watch"),
            Some("https://example.com/a.png")
        ));
        assert!(!avatar_cacheable(None, Some("https://example.com/a.png")));
        assert!(!avatar_cacheable(Some("watch"), Some("")));
        assert!(!avatar_cacheable(Some("watch"), None));
        assert!(avatar_still_current(true, false, Some("watch"), "watch"));
        assert!(!avatar_still_current(true, false, Some("home"), "watch"));
        assert!(!avatar_still_current(false, false, Some("watch"), "watch"));
        assert!(!avatar_still_current(true, true, Some("watch"), "watch"));
    }

    #[test]
    fn lifecycle_gate() {
        assert!(lifecycle_registers(Some("t"), true));
        assert!(!lifecycle_registers(None, true));
        assert!(!lifecycle_registers(Some(""), true));
        assert!(!lifecycle_registers(Some("t"), false));
    }
}
