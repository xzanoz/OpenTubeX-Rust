//! Port of the pure presentation, mounting, settling, and loader logic of
//! `src/renderer/components/TabContent/TabContent.vue`.
//!
//! Caller boundary: the caller owns Vue, the DOM, observers, timers, the
//! tab navigation and lifecycle services, and route resolution. It
//! supplies tab snapshots and measured geometry, and applies the mount,
//! settle, reveal, and loader decisions returned here.

pub const TAB_LOADER_SELECTOR: &str = "[data-tab-loading-indicator]";
pub const TAB_LOADER_LOADING_SOURCE: &str = "loader";
pub const TAB_LOADER_SETTLE_DELAY_MS: u64 = 100;
/// Android keeps the page a tab leaves mounted, so Back can show it behind
/// the predictive back gesture and return to it without reloading.
pub const RETAINED_PAGE_LIMIT: usize = 1;
/// Engines that hide unshown content with `content-visibility: hidden`.
/// Matches the `@supports` conditions of the component styles.
pub const CONTENT_VISIBILITY_SUPPORTS_QUERY: &str =
    "(content-visibility: hidden) and selector(:has(*)) and (not (font: -apple-system-body))";
pub const HIDDEN_SETTLE_IDLE_TIMEOUT_MS: u64 = 1000;
pub const HIDDEN_SETTLE_FALLBACK_DELAY_MS: u64 = 100;
pub const PREWARM_IDLE_TIMEOUT_MS: u64 = 500;
pub const PREWARM_FALLBACK_DELAY_MS: u64 = 100;
pub const FALLBACK_ROUTE_FULL_PATH: &str = "/";
pub const FALLBACK_BROWSING_ROUTE: &str = "/subscriptions";

/// How a tab is presented relative to the swipe and prewarm state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presentation {
    pub is_presented: bool,
    pub is_swipe_from: bool,
    pub is_swipe_target: bool,
    pub is_prewarmed: bool,
    pub is_background: bool,
}

pub fn presentation(
    presented_tab_id: Option<&str>,
    tab_id: &str,
    swipe_from_id: Option<&str>,
    swipe_target_id: Option<&str>,
    prewarm: bool,
) -> Presentation {
    let is_presented = presented_tab_id == Some(tab_id);
    let is_swipe_from = swipe_from_id == Some(tab_id);
    let is_swipe_target = swipe_target_id == Some(tab_id);
    let is_prewarmed = prewarm && !is_presented && !is_swipe_from && !is_swipe_target;
    Presentation {
        is_presented,
        is_swipe_from,
        is_swipe_target,
        is_prewarmed,
        is_background: !is_presented && !is_swipe_from && !is_swipe_target && !is_prewarmed,
    }
}

fn format_px(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Clips a swiping tab to the part the viewport shows, so its layer does
/// not raster rows far outside it.
pub fn swipe_viewport_clip(scroll_top: f64, container_top: f64, viewport_height: f64) -> String {
    let top = (scroll_top - container_top).max(0.0);
    format!(
        "inset({}px 0px calc(100% - {}px) 0px)",
        format_px(top),
        format_px(top + viewport_height)
    )
}

/// The swipe style for a tab: the outgoing tab clips to its own scroll
/// position; the incoming tab offsets to its saved position because the
/// document keeps the outgoing tab's.
#[derive(Debug, Clone, PartialEq)]
pub enum PageSwipeStyle {
    None,
    Clip { clip_path: String },
    OffsetClip { top_px: f64, clip_path: String },
}

pub fn page_swipe_style(
    presentation: Presentation,
    swipe_scroll_top: f64,
    container_top: f64,
    viewport_height: f64,
    initialized: bool,
    saved_scroll_top: Option<f64>,
) -> PageSwipeStyle {
    if presentation.is_swipe_from {
        return PageSwipeStyle::Clip {
            clip_path: swipe_viewport_clip(swipe_scroll_top, container_top, viewport_height),
        };
    }
    if presentation.is_swipe_target && !presentation.is_presented {
        let saved_top = if initialized {
            saved_scroll_top.unwrap_or(0.0)
        } else {
            0.0
        };
        return PageSwipeStyle::OffsetClip {
            top_px: swipe_scroll_top - saved_top,
            clip_path: swipe_viewport_clip(saved_top, container_top, viewport_height),
        };
    }
    PageSwipeStyle::None
}

pub fn should_mount(mount_deferred: bool, load_state: Option<&str>) -> bool {
    !mount_deferred && load_state != Some("unloaded") && load_state != Some("unloading")
}

pub fn route_full_path(full_path: Option<&str>) -> &str {
    full_path
        .filter(|path| !path.is_empty())
        .unwrap_or(FALLBACK_ROUTE_FULL_PATH)
}

pub fn is_browsing_presented(is_presented: bool, is_watch_route: bool) -> bool {
    is_presented && !is_watch_route
}

/// The history entry of the browsing page, which stays mounted behind the
/// player. The caller resolves the returned route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowsingEntry<'a> {
    Current { index: i64 },
    Previous { index: i64, route: &'a str },
    Fallback { index: i64, route: &'static str },
}

pub fn browsing_entry(
    history_index: i64,
    is_player_route: bool,
    previous_browsing_route: Option<&str>,
) -> BrowsingEntry<'_> {
    if !is_player_route {
        BrowsingEntry::Current {
            index: history_index,
        }
    } else if let Some(previous) = previous_browsing_route {
        BrowsingEntry::Previous {
            index: history_index - 1,
            route: previous,
        }
    } else {
        BrowsingEntry::Fallback {
            index: -1,
            route: FALLBACK_BROWSING_ROUTE,
        }
    }
}

/// How many pages a retaining platform keeps: an unmounted tab keeps
/// nothing, so mounting it loads only its current page.
pub fn retained_page_limit(browsing_initialized: bool) -> usize {
    if browsing_initialized {
        RETAINED_PAGE_LIMIT
    } else {
        0
    }
}

/// Other platforms reuse one page, which follows the route; it is replaced
/// only when the target full path changes.
pub fn single_page_replaced(current_full_path: Option<&str>, target_full_path: &str) -> bool {
    current_full_path != Some(target_full_path)
}

/// Hidden content settles only where `content-visibility` hides it.
pub fn hidden_content_settles(hides_with_content_visibility: bool) -> bool {
    hides_with_content_visibility
}

/// Whether a prewarmed neighbor should schedule a settle: it is dirty, or
/// the viewport width changed since it last settled.
pub fn schedule_prewarm_settle(
    hides_with_content_visibility: bool,
    is_prewarmed: bool,
    prewarm_dirty: bool,
    last_settled_viewport_width: f64,
    viewport_width: f64,
) -> bool {
    hides_with_content_visibility
        && is_prewarmed
        && (prewarm_dirty || last_settled_viewport_width != viewport_width)
}

/// State after a presentation change: background tabs go dirty, presented
/// or just-presented tabs count as laid out at the current width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrewarmState {
    pub dirty: bool,
    pub last_settled_viewport_width: f64,
    pub stop_settling: bool,
}

pub fn prewarm_state_after_presentation(
    dirty: bool,
    last_settled_viewport_width: f64,
    viewport_width: f64,
    presented: bool,
    was_presented: bool,
    prewarmed: bool,
    background: bool,
) -> PrewarmState {
    let (dirty, width) = if background {
        (true, last_settled_viewport_width)
    } else if presented || was_presented {
        (false, viewport_width)
    } else {
        (dirty, last_settled_viewport_width)
    };
    PrewarmState {
        dirty,
        last_settled_viewport_width: width,
        stop_settling: !prewarmed,
    }
}

pub fn is_behind_watch(is_watch_route: bool, watch_previewing: bool) -> bool {
    is_watch_route && !watch_previewing
}

/// Whether hidden content is observed for changes.
pub fn observes_hidden_content(
    hides_with_content_visibility: bool,
    is_prewarmed: bool,
    is_behind_watch: bool,
) -> bool {
    hides_with_content_visibility && (is_prewarmed || is_behind_watch)
}

/// Prewarmed tabs settle on any change, including Watch's; the page behind
/// Watch settles only on its own changes or a resize (`records` is `None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenSettlePlan {
    pub settle_prewarm: bool,
    pub settle_behind_watch: bool,
}

pub fn hidden_settle_plan(
    is_prewarmed: bool,
    is_behind_watch: bool,
    records_present: bool,
    any_record_changes_page_behind_watch: bool,
) -> HiddenSettlePlan {
    HiddenSettlePlan {
        settle_prewarm: is_prewarmed,
        settle_behind_watch: is_behind_watch
            && (!records_present || any_record_changes_page_behind_watch),
    }
}

/// Focus must leave settling content, which renders transparently.
pub fn blur_focused_element(
    hides_with_content_visibility: bool,
    is_prewarmed: bool,
    is_behind_watch: bool,
    focused_inside_tab: bool,
    focused_inside_watch_preview: bool,
    focused_inside_browsing_behind_watch: bool,
) -> bool {
    (hides_with_content_visibility
        && is_behind_watch
        && focused_inside_tab
        && !focused_inside_watch_preview)
        || is_prewarmed
        || (is_behind_watch && focused_inside_browsing_behind_watch)
}

/// Background tabs, settled neighbors, retained pages, and the page behind
/// Watch keep their layout, so their rows report no resize when shown.
pub fn browsing_rendered(
    is_background: bool,
    is_prewarmed: bool,
    prewarm_settling: bool,
    is_behind_watch: bool,
    behind_watch_settling: bool,
) -> bool {
    !is_background
        && (!is_prewarmed || prewarm_settling)
        && (!is_behind_watch || behind_watch_settling)
}

/// Background Watch tabs only preload the video; their browsing page mounts
/// on first presentation. Mobile swipe prewarming prepares both views.
pub fn browsing_initialized(
    mounted: bool,
    is_capacitor: bool,
    presented: bool,
    watch_route: bool,
    current: bool,
) -> bool {
    if !mounted {
        false
    } else if is_capacitor || presented || !watch_route {
        true
    } else {
        current
    }
}

/// Unmounting keeps only the current page, so remounting loads no retained
/// ones.
pub fn pages_kept_on_unmount(page_count: usize) -> usize {
    page_count.min(1)
}

pub fn watch_content_mounted(
    mounted: bool,
    watch_route: bool,
    startup_splash_hidden: bool,
    initialized: bool,
    current: bool,
) -> bool {
    if !mounted {
        false
    } else if watch_route || (startup_splash_hidden && initialized) {
        true
    } else {
        current
    }
}

/// The tab foreground flag provided to descendants.
pub fn tab_foreground(is_background: bool) -> bool {
    !is_background
}

/// Whether a mutation record can change the tab's loading state. Pages
/// such as live chat add nodes continuously; only loading indicators count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoaderNode {
    pub is_element: bool,
    pub has_loader_attribute: bool,
    pub has_element_child: bool,
    pub contains_loader: bool,
}

pub fn record_affects_loader(
    record_type: &str,
    added_nodes: &[LoaderNode],
    removed_nodes: &[LoaderNode],
) -> bool {
    if record_type == "attributes" {
        return true;
    }
    added_nodes.iter().chain(removed_nodes).any(|node| {
        node.is_element
            && (node.has_loader_attribute || (node.has_element_child && node.contains_loader))
    })
}

/// Watch tabs keep a browsing page mounted beneath the video, so their
/// loader is looked up inside the watch preview host.
pub fn loader_scope_selector(is_watch_route: bool) -> &'static str {
    if is_watch_route {
        ".watchPreviewHost"
    } else {
        ":scope > .routerView:not(.retainedPage)"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderUpdate {
    /// A loader is present: cancel any settle and report loading.
    Loading,
    /// No loader: start the quiet period before clearing, unless one is
    /// already running.
    StartSettle,
    KeepSettling,
}

pub fn loader_update(has_current_page_loader: bool, settle_pending: bool) -> LoaderUpdate {
    if has_current_page_loader {
        LoaderUpdate::Loading
    } else if settle_pending {
        LoaderUpdate::KeepSettling
    } else {
        LoaderUpdate::StartSettle
    }
}

/// After the quiet period the loading source follows the loader's presence.
pub fn loader_settled_state(has_current_page_loader: bool) -> bool {
    has_current_page_loader
}

/// The retained page Back reveals, when the previous page is the history
/// entry before the current one at the same route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AndroidBackReveal {
    pub retained: bool,
    pub top: f64,
}

pub fn android_back_reveal(
    current_page_index: Option<i64>,
    previous_page_index: Option<i64>,
    history_index: i64,
    previous_route_full_path: Option<&str>,
    expected_previous_full_path: Option<&str>,
    window_scroll_y: f64,
    retained_scroll_top: Option<f64>,
) -> AndroidBackReveal {
    let retained = current_page_index == Some(history_index)
        && previous_page_index == Some(history_index - 1)
        && previous_route_full_path == expected_previous_full_path
        && previous_route_full_path.is_some();
    let scroll_top = if retained {
        retained_scroll_top.unwrap_or(0.0)
    } else {
        0.0
    };
    AndroidBackReveal {
        retained,
        top: window_scroll_y - scroll_top,
    }
}

/// Whether Back slides the current browsing page (covered reveal) or the
/// whole tab.
pub fn android_back_slides_page(is_watch_route: bool, has_page_element: bool) -> bool {
    !is_watch_route && has_page_element
}

/// The covered area starts at the page top, clamped into the viewport.
pub fn android_back_cover_top(element_top: f64) -> f64 {
    element_top.max(0.0)
}

/// The cover behind the sliding tab reaches at least the viewport bottom.
pub fn android_back_cover_min_height(inner_height: f64, element_top: f64) -> f64 {
    (inner_height - element_top).max(0.0)
}

/// A render error counts as a mount failure only while the current mount
/// revision has not yet been acknowledged as mounted.
pub fn render_error_is_mount_failure(mount_revision: u64, acknowledged_revision: u64) -> bool {
    mount_revision > acknowledged_revision
}

/// Mount readiness is acknowledged once per increasing revision.
pub fn acknowledge_mount(mount_revision: u64, acknowledged_revision: u64) -> bool {
    mount_revision > acknowledged_revision
}

/// Mount readiness can race the initial active-tab watcher: request
/// presentation again when this tab is active but not presented.
pub fn request_presentation_after_mount(
    active_tab_id: Option<&str>,
    presented_tab_id: Option<&str>,
    tab_id: &str,
) -> bool {
    active_tab_id == Some(tab_id) && presented_tab_id != Some(tab_id)
}

/// Picture-in-Picture exits once per disposal, and only when its element
/// is inside this tab.
pub fn exit_picture_in_picture(
    already_requested: bool,
    has_picture_in_picture_element: bool,
    element_inside_tab: bool,
) -> bool {
    !already_requested && has_picture_in_picture_element && element_inside_tab
}

/// `beforeDispose` is notified once per mounted instance.
pub fn notify_before_dispose(already_notified: bool) -> bool {
    !already_notified
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_classification() {
        let presented = presentation(Some("a"), "a", None, None, true);
        assert!(presented.is_presented);
        assert!(!presented.is_prewarmed);
        let prewarmed = presentation(Some("a"), "b", None, None, true);
        assert!(prewarmed.is_prewarmed);
        assert!(!prewarmed.is_background);
        let background = presentation(Some("a"), "b", None, None, false);
        assert!(background.is_background);
        let target = presentation(Some("a"), "b", Some("a"), Some("b"), true);
        assert!(target.is_swipe_target);
        assert!(!target.is_background);
        assert!(tab_foreground(false));
    }

    #[test]
    fn swipe_styles() {
        assert_eq!(
            swipe_viewport_clip(100.0, 40.0, 800.0),
            "inset(60px 0px calc(100% - 860px) 0px)"
        );
        assert_eq!(
            swipe_viewport_clip(10.0, 40.0, 800.0),
            "inset(0px 0px calc(100% - 800px) 0px)"
        );
        let from = presentation(Some("b"), "a", Some("a"), Some("b"), false);
        assert!(matches!(
            page_swipe_style(from, 100.0, 0.0, 800.0, true, Some(20.0)),
            PageSwipeStyle::Clip { .. }
        ));
        let target = presentation(Some("a"), "b", Some("a"), Some("b"), false);
        assert_eq!(
            page_swipe_style(target, 100.0, 0.0, 800.0, true, Some(30.0)),
            PageSwipeStyle::OffsetClip {
                top_px: 70.0,
                clip_path: "inset(30px 0px calc(100% - 830px) 0px)".to_string()
            }
        );
        assert_eq!(
            page_swipe_style(target, 100.0, 0.0, 800.0, false, Some(30.0)),
            PageSwipeStyle::OffsetClip {
                top_px: 100.0,
                clip_path: "inset(0px 0px calc(100% - 800px) 0px)".to_string()
            }
        );
    }

    #[test]
    fn mounting_and_browsing_entry() {
        assert!(should_mount(false, Some("loaded")));
        assert!(!should_mount(true, Some("loaded")));
        assert!(!should_mount(false, Some("unloaded")));
        assert!(!should_mount(false, Some("unloading")));
        assert_eq!(route_full_path(None), "/");
        assert_eq!(route_full_path(Some("")), "/");
        assert_eq!(route_full_path(Some("/watch/x")), "/watch/x");
        assert!(is_browsing_presented(true, false));
        assert_eq!(
            browsing_entry(3, false, None),
            BrowsingEntry::Current { index: 3 }
        );
        assert_eq!(
            browsing_entry(3, true, Some("/home")),
            BrowsingEntry::Previous {
                index: 2,
                route: "/home"
            }
        );
        assert_eq!(
            browsing_entry(0, true, None),
            BrowsingEntry::Fallback {
                index: -1,
                route: "/subscriptions"
            }
        );
        assert_eq!(retained_page_limit(true), 1);
        assert_eq!(retained_page_limit(false), 0);
        assert!(single_page_replaced(Some("/a"), "/b"));
        assert!(!single_page_replaced(Some("/a"), "/a"));
    }

    #[test]
    fn settling_rules() {
        assert!(hidden_content_settles(true));
        assert!(schedule_prewarm_settle(true, true, true, 800.0, 800.0));
        assert!(schedule_prewarm_settle(true, true, false, 700.0, 800.0));
        assert!(!schedule_prewarm_settle(true, true, false, 800.0, 800.0));
        assert!(!schedule_prewarm_settle(false, true, true, 0.0, 800.0));
        let background =
            prewarm_state_after_presentation(false, 700.0, 800.0, false, false, false, true);
        assert!(background.dirty);
        assert!(background.stop_settling);
        let presented =
            prewarm_state_after_presentation(true, 700.0, 800.0, true, false, false, false);
        assert!(!presented.dirty);
        assert_eq!(presented.last_settled_viewport_width, 800.0);
        assert!(is_behind_watch(true, false));
        assert!(observes_hidden_content(true, false, true));
        assert_eq!(
            hidden_settle_plan(true, true, true, false),
            HiddenSettlePlan {
                settle_prewarm: true,
                settle_behind_watch: false
            }
        );
        assert!(hidden_settle_plan(false, true, false, false).settle_behind_watch);
        assert!(blur_focused_element(true, false, true, true, false, false));
        assert!(!blur_focused_element(true, false, true, true, true, false));
        assert!(blur_focused_element(
            false, true, false, false, false, false
        ));
    }

    #[test]
    fn rendered_and_initialized() {
        assert!(browsing_rendered(false, false, false, false, false));
        assert!(!browsing_rendered(true, false, false, false, false));
        assert!(!browsing_rendered(false, true, false, false, false));
        assert!(browsing_rendered(false, true, true, false, false));
        assert!(!browsing_rendered(false, false, false, true, false));
        assert!(browsing_rendered(false, false, false, true, true));
        assert!(!browsing_initialized(false, true, true, false, true));
        assert!(browsing_initialized(true, false, true, true, false));
        assert!(!browsing_initialized(true, false, false, true, false));
        assert!(browsing_initialized(true, true, false, true, false));
        assert_eq!(pages_kept_on_unmount(3), 1);
        assert_eq!(pages_kept_on_unmount(0), 0);
        assert!(watch_content_mounted(true, true, false, false, false));
        assert!(watch_content_mounted(true, false, true, true, false));
        assert!(!watch_content_mounted(false, true, true, true, true));
    }

    #[test]
    fn loader_rules() {
        let plain = LoaderNode {
            is_element: true,
            has_loader_attribute: false,
            has_element_child: false,
            contains_loader: false,
        };
        let loader = LoaderNode {
            has_loader_attribute: true,
            ..plain
        };
        let wrapper = LoaderNode {
            has_element_child: true,
            contains_loader: true,
            ..plain
        };
        assert!(record_affects_loader("attributes", &[], &[]));
        assert!(record_affects_loader("childList", &[loader], &[]));
        assert!(record_affects_loader("childList", &[], &[wrapper]));
        assert!(!record_affects_loader("childList", &[plain], &[]));
        assert_eq!(loader_scope_selector(true), ".watchPreviewHost");
        assert_eq!(loader_update(true, true), LoaderUpdate::Loading);
        assert_eq!(loader_update(false, false), LoaderUpdate::StartSettle);
        assert_eq!(loader_update(false, true), LoaderUpdate::KeepSettling);
        assert!(loader_settled_state(true));
        assert!(!loader_settled_state(false));
    }

    #[test]
    fn android_back_and_lifecycle() {
        let retained = android_back_reveal(
            Some(2),
            Some(1),
            2,
            Some("/home"),
            Some("/home"),
            500.0,
            Some(120.0),
        );
        assert!(retained.retained);
        assert_eq!(retained.top, 380.0);
        let fresh = android_back_reveal(Some(2), None, 2, None, Some("/home"), 500.0, None);
        assert!(!fresh.retained);
        assert_eq!(fresh.top, 500.0);
        assert!(android_back_slides_page(false, true));
        assert!(!android_back_slides_page(true, true));
        assert_eq!(android_back_cover_top(-10.0), 0.0);
        assert_eq!(android_back_cover_min_height(800.0, 900.0), 0.0);
        assert_eq!(android_back_cover_min_height(800.0, 100.0), 700.0);
        assert!(render_error_is_mount_failure(2, 1));
        assert!(!render_error_is_mount_failure(1, 1));
        assert!(acknowledge_mount(2, 1));
        assert!(request_presentation_after_mount(Some("a"), Some("b"), "a"));
        assert!(!request_presentation_after_mount(Some("a"), Some("a"), "a"));
        assert!(exit_picture_in_picture(false, true, true));
        assert!(!exit_picture_in_picture(true, true, true));
        assert!(notify_before_dispose(false));
        assert!(!notify_before_dispose(true));
    }
}
