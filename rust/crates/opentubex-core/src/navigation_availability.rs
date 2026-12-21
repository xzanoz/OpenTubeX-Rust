//! Which navigation destinations can be opened in the current app state,
//! ported from `src/navigationAvailability.js`.
//! The unit tests below mirror `tests/unit/navigation-availability.test.mjs`.

/// The app state the availability checks read. `backend_preference` is the
/// `backendPreference` setting (`"local"`, `"invidious"`, or `"yattee"`);
/// any other value behaves as in the JavaScript original, where it matches
/// neither `"local"` nor the Invidious-compatible backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationAvailabilityOptions<'a> {
    pub supports_local_api: bool,
    pub backend_preference: &'a str,
    pub backend_fallback: bool,
    pub show_watch_stats: bool,
    /// Pages of other platforms play through yt-dlp.
    pub supports_yt_dlp: bool,
    pub enable_twitch_page: bool,
    pub enable_timestamp_notes: bool,
}

/// Invidious and Yattee servers share the Invidious-compatible API.
/// (The `usesInvidiousApi` helper from `src/apiBackends.js`.)
fn uses_invidious_api(backend: &str) -> bool {
    backend == "invidious" || backend == "yattee"
}

pub fn is_trending_available(options: NavigationAvailabilityOptions) -> bool {
    options.supports_local_api
        && (options.backend_fallback || options.backend_preference == "local")
}

pub fn is_most_popular_available(options: NavigationAvailabilityOptions) -> bool {
    options.backend_fallback || uses_invidious_api(options.backend_preference)
}

/// Removes navigation destinations that cannot be opened in the current app
/// state while preserving the configured order. Unknown ids pass through,
/// as in the JavaScript original.
pub fn filter_available_navigation_items<'a>(
    items: &[&'a str],
    options: NavigationAvailabilityOptions,
) -> Vec<&'a str> {
    items
        .iter()
        .copied()
        .filter(|id| match *id {
            "trending" => is_trending_available(options),
            "popular" => is_most_popular_available(options),
            "stats" => options.show_watch_stats,
            "twitch" => options.supports_yt_dlp && options.enable_twitch_page,
            "notes" => options.enable_timestamp_notes,
            _ => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(backend_preference: &str) -> NavigationAvailabilityOptions<'_> {
        NavigationAvailabilityOptions {
            supports_local_api: true,
            backend_preference,
            backend_fallback: false,
            show_watch_stats: false,
            supports_yt_dlp: false,
            enable_twitch_page: false,
            enable_timestamp_notes: false,
        }
    }

    #[test]
    fn exposes_only_navigation_supported_by_the_selected_provider() {
        let local_only = options("local");
        assert!(is_trending_available(local_only));
        assert!(!is_most_popular_available(local_only));

        let invidious_only = options("invidious");
        assert!(!is_trending_available(invidious_only));
        assert!(is_most_popular_available(invidious_only));
    }

    #[test]
    fn filters_unavailable_navigation_items_without_changing_their_order() {
        let options = NavigationAvailabilityOptions {
            enable_twitch_page: true,
            ..options("local")
        };
        assert_eq!(
            filter_available_navigation_items(
                &["history", "stats", "popular", "twitch", "notes", "home", "trending"],
                options
            ),
            ["history", "home", "trending"]
        );
    }

    #[test]
    fn shows_the_twitch_page_only_where_yt_dlp_plays_it_and_the_user_has_it_on() {
        // The JavaScript test omits `enableTimestampNotes` (undefined, hence
        // falsy); here it is the explicit `false` from `options`.
        let options = NavigationAvailabilityOptions {
            show_watch_stats: true,
            supports_yt_dlp: true,
            enable_twitch_page: true,
            ..options("local")
        };
        assert_eq!(
            filter_available_navigation_items(&["home", "twitch"], options),
            ["home", "twitch"]
        );
        assert_eq!(
            filter_available_navigation_items(
                &["home", "twitch"],
                NavigationAvailabilityOptions {
                    enable_twitch_page: false,
                    ..options
                }
            ),
            ["home"]
        );
    }
}
