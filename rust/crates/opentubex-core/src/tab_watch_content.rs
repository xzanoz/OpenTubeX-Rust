//! Port of `src/renderer/components/TabContent/TabWatchContent.vue`.
//!
//! Caller boundary: Vue reactivity, the router and tab services, DOM
//! measurement, observers, and scrolling stay with the caller, which passes
//! measured bounds and route facts in. This module holds the presentation,
//! retention, preview-geometry, and opacity rules.

/// Keep Watch's style and layout when minimized behind browsing content;
/// WebKit and older Chromium keep `display: none` instead.
pub const CONTENT_VISIBILITY_SUPPORTS_QUERY: &str =
    "(content-visibility: hidden) and selector(:has(*)) and (not (font: -apple-system-body))";
pub const RESTORE_PREVIEW_ROOT_CLASS: &str = "appWatchRestorePreview";
pub const SUBSCRIPTIONS_PATH: &str = "/subscriptions";
/// Above this window width, returning to Watch can drop the sidebar.
pub const SIDEBAR_COVER_MIN_WIDTH: f64 = 680.0;

pub fn restore_preview_shown(has_preview_style: bool, preview_restoring: bool) -> bool {
    has_preview_style && preview_restoring
}

pub fn presented(tab_presented: bool, is_watch_route: bool, preview_active: bool) -> bool {
    tab_presented && (is_watch_route || preview_active)
}

pub fn detached(retained: bool, is_watch_route: bool) -> bool {
    retained && !is_watch_route
}

/// Back from a video in the TV layout ends it, like Android TV's own apps.
pub fn keep_playing_enabled(keep_playing_on_navigation: bool, tv_layout: bool) -> bool {
    keep_playing_on_navigation && !tv_layout
}

/// The hidden Watch root is inert only where content-visibility does not
/// hide it, and aria-hidden whenever it is not the watch route.
pub fn watch_root_inert(hides_with_content_visibility: bool, is_watch_route: bool) -> bool {
    !hides_with_content_visibility && !is_watch_route
}

pub fn watch_root_aria_hidden(is_watch_route: bool) -> &'static str {
    if is_watch_route {
        "false"
    } else {
        "true"
    }
}

pub fn watch_hidden(is_watch_route: bool, has_preview_style: bool) -> bool {
    !is_watch_route && !has_preview_style
}

/// Leaving Watch retains the player only with a player present, a
/// non-player destination, and minimize or keep-playing in effect.
pub fn retains_player(
    has_player: bool,
    destination_is_player_route: bool,
    minimized: bool,
    enabled: bool,
) -> bool {
    has_player && !destination_is_player_route && (minimized || enabled)
}

/// A detached player is dismissed when another player page replaces it.
pub fn dismisses_detached(
    detached: bool,
    destination_is_player_route: bool,
    same_component: bool,
) -> bool {
    detached && destination_is_player_route && !same_component
}

/// Minimizing goes back to the previous browsing route when there is one,
/// and to subscriptions otherwise.
pub fn minimize_goes_back(has_previous_browsing_route: bool) -> bool {
    has_previous_browsing_route
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewGeometry {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The minimize preview starts over the watch root, relative to its host,
/// and reaches the bottom of the window.
pub fn minimize_preview_geometry(
    watch_bounds: Bounds,
    host_bounds: Option<Bounds>,
    window_inner_height: f64,
) -> PreviewGeometry {
    let host_left = host_bounds.map_or(0.0, |bounds| bounds.left);
    let host_top = host_bounds.map_or(0.0, |bounds| bounds.top);
    PreviewGeometry {
        left: watch_bounds.left - host_left,
        top: watch_bounds.top - host_top,
        width: watch_bounds.width,
        height: window_inner_height - watch_bounds.top,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RestoreCover {
    pub target_left: f64,
    pub target_width: f64,
    pub cover_left: f64,
    pub cover_right: f64,
    pub cover_top: f64,
}

/// Returning to Watch removes the sidebar from the content layout, so the
/// preview takes that final width now and covers the strips the page
/// margins leave beside and above the content.
pub fn restore_cover(
    target: Bounds,
    sidebar: Option<Bounds>,
    window_inner_width: f64,
    hide_side_bar_on_watch_pages: bool,
    watch_side_nav_overlay: bool,
) -> RestoreCover {
    let mut cover = RestoreCover {
        target_left: target.left,
        target_width: target.width,
        cover_left: 0.0,
        cover_right: 0.0,
        cover_top: 0.0,
    };
    if window_inner_width > SIDEBAR_COVER_MIN_WIDTH
        && hide_side_bar_on_watch_pages
        && !watch_side_nav_overlay
    {
        if let Some(sidebar) = sidebar {
            cover.target_width += sidebar.width;
            if sidebar.left < target.left {
                cover.target_left -= sidebar.width;
            }
            cover.cover_left = (cover.target_left - sidebar.left).max(0.0);
            cover.cover_right = (sidebar.right - cover.target_left - cover.target_width).max(0.0);
            cover.cover_top = (target.top - sidebar.top).max(0.0);
        }
    }
    cover
}

/// The restore preview's origin inside its host and its viewport anchor.
pub fn restore_preview_positions(
    cover: RestoreCover,
    target_top: f64,
    host: Bounds,
    scroll_x: f64,
    scroll_y: f64,
) -> ((f64, f64), (f64, f64)) {
    let viewport = (
        scroll_x + cover.target_left - cover.cover_left,
        scroll_y + target_top - cover.cover_top,
    );
    let origin = (viewport.0 - host.left, viewport.1 - host.top);
    (origin, viewport)
}

pub fn restore_preview_size(
    cover: RestoreCover,
    window_inner_height: f64,
    target_top: f64,
    scroll_y: f64,
) -> (f64, f64) {
    (
        cover.target_width + cover.cover_left + cover.cover_right,
        window_inner_height - target_top - scroll_y + cover.cover_top,
    )
}

/// While minimizing, the preview follows the scroll offset from where the
/// gesture started.
pub fn preview_scroll_position(
    origin: (f64, f64),
    scroll: (f64, f64),
    preview_scroll: (f64, f64),
) -> (f64, f64) {
    (
        origin.0 + scroll.0 - preview_scroll.0,
        origin.1 + scroll.1 - preview_scroll.1,
    )
}

/// While restoring, the preview is re-anchored to its viewport position.
pub fn preview_restore_position(
    current: (f64, f64),
    viewport: (f64, f64),
    bounds: (f64, f64),
) -> (f64, f64) {
    (
        current.0 + viewport.0 - bounds.0,
        current.1 + viewport.1 - bounds.1,
    )
}

fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

/// Minimize progress opacities: plain fade while minimizing; while
/// restoring, the background covers first and the content fades in only
/// once it is opaque, so the two pages never show through each other.
pub fn preview_opacities(restoring: bool, progress: f64) -> (f64, Option<f64>) {
    if !restoring {
        return (1.0 - progress, None);
    }
    let reveal = 1.0 - progress;
    (
        clamp01((reveal - 0.08) / 0.22),
        Some(clamp01((reveal - 0.3) / 0.7)),
    )
}

/// Our own dock marks minimized before navigating; all other navigation
/// invalidates the pending commit.
pub fn interrupts_preview(preview_active: bool, preview_restoring: bool, minimized: bool) -> bool {
    preview_active && !preview_restoring && !minimized
}

/// Clearing the preview restores the watch scroll only for the same route
/// in a presented tab outside a restore.
pub fn clear_restores_watch_scroll(
    preview_active: bool,
    preview_restoring: bool,
    same_full_path: bool,
    tab_presented: bool,
) -> bool {
    preview_active && !preview_restoring && same_full_path && tab_presented
}

/// A minimize commit lands only when nothing interrupted it and the route
/// is still the previewed one.
pub fn minimize_commit_applies(
    commit: bool,
    disposed: bool,
    preview_interrupted: bool,
    preview_active: bool,
    is_watch_route: bool,
    same_full_path: bool,
) -> bool {
    commit
        && !disposed
        && !preview_interrupted
        && preview_active
        && is_watch_route
        && same_full_path
}

/// The title a returning detached player opens with: none while the entry
/// title is pending, and none when it is just the route itself.
pub fn return_title<'a>(
    entry_title_pending: bool,
    watch_title: &'a str,
    route_full_path: &str,
) -> Option<&'a str> {
    if entry_title_pending || watch_title == route_full_path {
        None
    } else {
        Some(watch_title)
    }
}

/// A detached player moves on to the next video in place only for watch
/// paths; `replace` to the same path updates the page entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetachedNavigation {
    DelegateToRouter,
    MoveInPlace { updates_page: bool },
}

pub fn detached_navigation(
    detached: bool,
    disposed: bool,
    route_path: &str,
    is_replace: bool,
    current_path: &str,
) -> DetachedNavigation {
    if !detached || disposed || !route_path.starts_with("/watch/") {
        DetachedNavigation::DelegateToRouter
    } else {
        DetachedNavigation::MoveInPlace {
            updates_page: is_replace && route_path == current_path,
        }
    }
}

/// Play in Background dismisses a detached player of another page, and a
/// route to the same video only resumes it.
pub fn background_reuses_detached(detached: bool, disposed: bool, same_video_id: bool) -> bool {
    detached && !disposed && same_video_id
}

/// The audio-only session ends on the watch page or without a route.
pub fn audio_only_session_ends(is_watch_route: bool, has_route: bool) -> bool {
    is_watch_route || !has_route
}

/// Turning keep-playing off cleans up a detached player.
pub fn enabled_off_cleans_up(enabled: bool, detached: bool) -> bool {
    !enabled && detached
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(left: f64, top: f64, width: f64) -> Bounds {
        Bounds {
            left,
            top,
            right: left + width,
            width,
        }
    }

    #[test]
    fn presentation_rules() {
        assert!(restore_preview_shown(true, true));
        assert!(!restore_preview_shown(true, false));
        assert!(presented(true, false, true));
        assert!(!presented(false, true, true));
        assert!(detached(true, false));
        assert!(!detached(true, true));
        assert!(keep_playing_enabled(true, false));
        assert!(!keep_playing_enabled(true, true));
        assert!(watch_root_inert(false, false));
        assert!(!watch_root_inert(true, false));
        assert_eq!(watch_root_aria_hidden(false), "true");
        assert!(watch_hidden(false, false));
        assert!(!watch_hidden(false, true));
    }

    #[test]
    fn retention_rules() {
        assert!(retains_player(true, false, false, true));
        assert!(retains_player(true, false, true, false));
        assert!(!retains_player(true, true, true, true));
        assert!(!retains_player(false, false, true, true));
        assert!(dismisses_detached(true, true, false));
        assert!(!dismisses_detached(true, true, true));
        assert!(minimize_goes_back(true));
        assert!(!minimize_goes_back(false));
    }

    #[test]
    fn minimize_geometry_is_host_relative() {
        let geometry = minimize_preview_geometry(
            bounds(120.0, 40.0, 800.0),
            Some(bounds(100.0, 10.0, 900.0)),
            700.0,
        );
        assert_eq!(
            geometry,
            PreviewGeometry {
                left: 20.0,
                top: 30.0,
                width: 800.0,
                height: 660.0
            }
        );
        let geometry = minimize_preview_geometry(bounds(5.0, 6.0, 100.0), None, 200.0);
        assert_eq!(geometry.left, 5.0);
        assert_eq!(geometry.top, 6.0);
    }

    #[test]
    fn restore_cover_absorbs_the_sidebar() {
        let cover = restore_cover(
            bounds(300.0, 20.0, 700.0),
            Some(bounds(0.0, 0.0, 240.0)),
            1280.0,
            true,
            false,
        );
        assert_eq!(cover.target_left, 60.0);
        assert_eq!(cover.target_width, 940.0);
        assert_eq!(cover.cover_left, 60.0);
        assert_eq!(cover.cover_right, 0.0);
        assert_eq!(cover.cover_top, 20.0);
        // Narrow windows and the overlay layout keep the plain target.
        let plain = restore_cover(
            bounds(300.0, 20.0, 700.0),
            Some(bounds(0.0, 0.0, 240.0)),
            680.0,
            true,
            false,
        );
        assert_eq!(plain.target_left, 300.0);
        assert_eq!(plain.cover_left, 0.0);
        let (origin, viewport) =
            restore_preview_positions(cover, 20.0, bounds(10.0, 5.0, 1000.0), 0.0, 100.0);
        assert_eq!(viewport, (0.0, 100.0));
        assert_eq!(origin, (-10.0, 95.0));
        assert_eq!(
            restore_preview_size(cover, 800.0, 20.0, 100.0),
            (1000.0, 700.0)
        );
    }

    #[test]
    fn preview_positions_follow_scroll_and_anchor() {
        assert_eq!(
            preview_scroll_position((10.0, 20.0), (0.0, 150.0), (0.0, 100.0)),
            (10.0, 70.0)
        );
        assert_eq!(
            preview_restore_position((10.0, 20.0), (0.0, 100.0), (-5.0, 90.0)),
            (15.0, 30.0)
        );
    }

    #[test]
    fn opacities_fade_in_stages() {
        assert_eq!(preview_opacities(false, 0.25), (0.75, None));
        assert_eq!(preview_opacities(true, 1.0), (0.0, Some(0.0)));
        assert_eq!(preview_opacities(true, 0.0), (1.0, Some(1.0)));
        let (root, child) = preview_opacities(true, 0.5);
        assert_eq!(root, 1.0);
        assert!((child.unwrap() - 0.2 / 0.7).abs() < 1e-12);
    }

    #[test]
    fn commit_and_interrupt_rules() {
        assert!(interrupts_preview(true, false, false));
        assert!(!interrupts_preview(true, false, true));
        assert!(clear_restores_watch_scroll(true, false, true, true));
        assert!(!clear_restores_watch_scroll(true, true, true, true));
        assert!(minimize_commit_applies(
            true, false, false, true, true, true
        ));
        assert!(!minimize_commit_applies(
            true, false, true, true, true, true
        ));
        assert!(!minimize_commit_applies(
            false, false, false, true, true, true
        ));
    }

    #[test]
    fn return_and_detached_navigation() {
        assert_eq!(return_title(false, "Video", "/watch/abc"), Some("Video"));
        assert_eq!(return_title(true, "Video", "/watch/abc"), None);
        assert_eq!(return_title(false, "/watch/abc", "/watch/abc"), None);
        assert_eq!(
            detached_navigation(true, false, "/watch/def", true, "/watch/def"),
            DetachedNavigation::MoveInPlace { updates_page: true }
        );
        assert_eq!(
            detached_navigation(true, false, "/watch/def", false, "/watch/abc"),
            DetachedNavigation::MoveInPlace {
                updates_page: false
            }
        );
        assert_eq!(
            detached_navigation(true, false, "/channel/x", false, "/watch/abc"),
            DetachedNavigation::DelegateToRouter
        );
        assert!(background_reuses_detached(true, false, true));
        assert!(audio_only_session_ends(true, true));
        assert!(audio_only_session_ends(false, false));
        assert!(enabled_off_cleans_up(false, true));
    }
}
