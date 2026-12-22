//! Port of
//! `src/renderer/components/FtListPlatformCategory/FtListPlatformCategory.vue`
//! (pure logic), with `getPlatformCategoryRoute` from
//! `src/platforms/routes.js` inlined.
//!
//! Caller boundary: rendering the card, the router links, the retry
//! image, i18n pluralization of the watching count, `formatViewCount`,
//! and reading the `getHideVideoViews` / `getShortenViewCounts` store
//! getters stay with the caller. There is no JS unit test for this
//! component; the tests below follow the source branches.

/// The root element's classes, in template order.
pub const ROOT_CLASSES: [&str; 4] = ["ft-list-video", "ft-list-item", "grid", "platformCategory"];

/// The thumbnail's fallback icon (box art is usually a game cover).
pub const FALLBACK_ICON: [&str; 2] = ["fas", "gamepad"];

/// Box art is portrait, unlike video thumbnails: the stylesheet gives the
/// thumbnail image this aspect ratio (width, height).
pub const THUMBNAIL_ASPECT_RATIO: (u32, u32) = (3, 4);

/// The route both the thumbnail and title links point at:
/// `{ path: '/external-category', query: { platform, id } }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryRoute {
    pub path: &'static str,
    pub platform: String,
    pub id: String,
}

/// `getPlatformCategoryRoute(platform, id)`; both values pass through
/// untouched, including empty strings.
pub fn category_route(platform: &str, id: &str) -> CategoryRoute {
    CategoryRoute {
        path: "/external-category",
        platform: platform.to_string(),
        id: id.to_string(),
    }
}

/// The `viewerText` decision: the watching line is hidden when the
/// category has no viewer count (`count == null`) or the user hides view
/// counts. A count of zero is not null, so it still shows. The caller
/// formats the count and translates `Global.Counts.Watching Count` with
/// the raw count for pluralization.
pub fn shows_viewer_text(viewer_count: Option<i64>, hide_video_views: bool) -> bool {
    viewer_count.is_some() && !hide_video_views
}

/// The i18n key of the watching line.
pub const WATCHING_COUNT_KEY: &str = "Global.Counts.Watching Count";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_carries_platform_and_id() {
        let route = category_route("twitch", "509658");
        assert_eq!(route.path, "/external-category");
        assert_eq!(route.platform, "twitch");
        assert_eq!(route.id, "509658");
    }

    #[test]
    fn route_passes_empty_values_through() {
        let route = category_route("", "");
        assert_eq!(route.path, "/external-category");
        assert_eq!(route.platform, "");
        assert_eq!(route.id, "");
    }

    #[test]
    fn viewer_text_needs_a_count_and_visible_views() {
        assert!(shows_viewer_text(Some(1200), false));
        assert!(!shows_viewer_text(Some(1200), true));
        assert!(!shows_viewer_text(None, false));
        assert!(!shows_viewer_text(None, true));
        // 0 == null is false in JavaScript, so zero viewers still shows.
        assert!(shows_viewer_text(Some(0), false));
    }

    #[test]
    fn template_constants() {
        assert_eq!(
            std::hint::black_box(ROOT_CLASSES),
            ["ft-list-video", "ft-list-item", "grid", "platformCategory"]
        );
        assert_eq!(std::hint::black_box(FALLBACK_ICON), ["fas", "gamepad"]);
        assert_eq!(std::hint::black_box(THUMBNAIL_ASPECT_RATIO), (3, 4));
        assert_eq!(
            std::hint::black_box(WATCHING_COUNT_KEY),
            "Global.Counts.Watching Count"
        );
    }
}
