//! Port of the pure logic of `src/renderer/helpers/capacitorPullToRefresh.js`:
//! whether a touch target may start a native pull-to-refresh, the
//! context captured for a gesture, and when a refresh is blocked, runs,
//! or keeps waiting. Tests mirror
//! `tests/unit/capacitor-pull-to-refresh.test.mjs` where it covers
//! these decisions.
//!
//! Caller boundary: the DOM, the store, the Capacitor plugin and the
//! timers stay with the caller. It reports the target's ancestors and
//! computed styles, the tab and store flags, and performs the reload /
//! feed refresh and the 150 ms wait loop this module decides on.

/// Targets that own their gestures: drag handles, controls, dialogs,
/// menus and players. The caller tests `target.closest(...)` with this.
pub const EXCLUDED_TARGETS: &str = "[data-playlist-drag-item] .grabBar, [data-playlist-drag-item] .videoIndexArea, button, input, textarea, select, [contenteditable]:not([contenteditable=\"false\"]), [role=\"slider\"], [role=\"dialog\"], dialog[open], [role=\"menu\"], video, audio, .shaka-video-container";
/// Routes where pull-to-refresh never starts.
pub const EXCLUDED_ROUTES: [&str; 1] = ["stats"];
/// A refresh waits through the tab loader's settling period and then
/// for loading to complete, at most this long.
pub const REFRESH_WAIT_DEADLINE_MS: f64 = 55_000.0;
pub const REFRESH_WAIT_POLL_MS: u64 = 150;

/// One ancestor of the touch target, from the target up to (but not
/// including) `document.body`, as the caller reads it from the DOM.
#[derive(Clone, Copy, Default)]
pub struct PullAncestor<'a> {
    pub overflow_x: &'a str,
    pub overflow_y: &'a str,
    pub scroll_height: f64,
    pub client_height: f64,
    pub scroll_width: f64,
    pub client_width: f64,
}

fn scrollable_overflow(overflow: &str) -> bool {
    // `/(auto|scroll)/` on `${overflowX} ${overflowY}`.
    overflow.contains("auto") || overflow.contains("scroll")
}

/// Whether a pull starting on this target may refresh. `target_present`
/// is `Boolean(target)`, `root_contains_target` is
/// `root?.contains(target)`, `root_inert` is `root.closest('[inert]')`
/// being found, and `target_excluded` is the target matching
/// [`EXCLUDED_TARGETS`] through `closest`.
pub fn can_pull_to_refresh_target(
    target_present: bool,
    root_contains_target: bool,
    root_inert: bool,
    page_scroll_y: f64,
    target_excluded: bool,
    ancestors: &[PullAncestor<'_>],
) -> bool {
    if !target_present
        || !root_contains_target
        || root_inert
        || page_scroll_y > 1.0
        || target_excluded
    {
        return false;
    }
    // Nested scrollers own their gestures even when they happen to be
    // at the top. Ancestors beyond the tab root count too, in case a
    // page acquires a wrapper.
    for ancestor in ancestors {
        if (scrollable_overflow(ancestor.overflow_x) || scrollable_overflow(ancestor.overflow_y))
            && (ancestor.scroll_height > ancestor.client_height + 1.0
                || ancestor.scroll_width > ancestor.client_width + 1.0)
        {
            return false;
        }
    }
    true
}

/// The context a gesture captures, handed back when it refreshes.
#[derive(Clone, Debug, PartialEq)]
pub struct PullToRefreshContext {
    pub tab_id: String,
    pub full_path: String,
    pub refresh_key: i64,
    /// Where the tab root starts, as a fraction of the window height.
    pub offset: f64,
    pub color: String,
    pub background_color: String,
}

/// The tab a context is checked against.
#[derive(Clone, Copy)]
pub struct PullTab<'a> {
    pub id: &'a str,
    pub full_path: &'a str,
    pub refresh_key: i64,
}

pub fn is_pull_to_refresh_context_current(
    context: &PullToRefreshContext,
    tab: Option<PullTab<'_>>,
) -> bool {
    match tab {
        Some(tab) => {
            context.tab_id == tab.id
                && context.full_path == tab.full_path
                && context.refresh_key == tab.refresh_key
        }
        None => false,
    }
}

/// What blocks a gesture or a refresh outright.
#[derive(Clone, Copy, Default)]
pub struct PullBlocked {
    pub disposed: bool,
    pub document_hidden: bool,
    pub fullscreen: bool,
    pub pull_to_refresh_enabled: bool,
    pub any_prompt_open: bool,
    pub settings_window_open: bool,
    pub side_nav_open: bool,
}

impl PullBlocked {
    pub fn is_blocked(&self) -> bool {
        self.disposed
            || self.document_hidden
            || self.fullscreen
            || !self.pull_to_refresh_enabled
            || self.any_prompt_open
            || self.settings_window_open
            || self.side_nav_open
    }
}

/// The tab facts the gesture probe reads.
#[derive(Clone, Copy)]
pub struct PullProbeTab<'a> {
    pub id: &'a str,
    pub route_name: Option<&'a str>,
    pub full_path: &'a str,
    pub refresh_key: i64,
    pub is_loading: bool,
}

/// Decides the native gesture probe (`window.__opentubexPullToRefresh`):
/// the context to refresh with, or `None` to leave the gesture alone.
/// `shorts_player_active` is the tab root containing
/// `.videoLayout.shortsPlayerActive .ftVideoPlayer`;
/// `can_pull` is [`can_pull_to_refresh_target`] for the touched point;
/// `root_top`/`inner_height` place the indicator, and the colors are
/// the resolved `--primary-color` (`None` falls back to black) and the
/// trimmed `--card-bg-color`.
#[allow(clippy::too_many_arguments)]
pub fn pull_to_refresh_probe(
    blocked: &PullBlocked,
    refreshing: bool,
    tab: Option<PullProbeTab<'_>>,
    shorts_player_active: bool,
    can_pull: bool,
    root_top: f64,
    inner_height: f64,
    primary_color: Option<&str>,
    card_background_color: &str,
) -> Option<PullToRefreshContext> {
    let tab = tab?;
    if blocked.is_blocked()
        || refreshing
        || tab.is_loading
        || tab
            .route_name
            .is_some_and(|name| EXCLUDED_ROUTES.contains(&name))
    {
        return None;
    }
    if tab.full_path.starts_with("/watch/") && shorts_player_active {
        return None;
    }
    if !can_pull {
        return None;
    }
    Some(PullToRefreshContext {
        tab_id: tab.id.to_string(),
        full_path: tab.full_path.to_string(),
        refresh_key: tab.refresh_key,
        offset: root_top.max(0.0) / inner_height,
        color: primary_color.unwrap_or("#000000").to_string(),
        background_color: card_background_color.trim().to_string(),
    })
}

/// The point a normalized gesture position touches, in CSS pixels.
pub fn pull_touch_point(x: f64, y: f64, inner_width: f64, inner_height: f64) -> (f64, f64) {
    (x * inner_width, y * inner_height)
}

/// Whether a subscription-feed refresh keeps the spinner running: only
/// on the pages that show the feed, so an unrelated background refresh
/// does not hold another page's spinner.
pub fn subscription_feed_refreshing(route_name: Option<&str>, refresh_in_progress: bool) -> bool {
    matches!(route_name, Some("default") | Some("subscriptions")) && refresh_in_progress
}

/// The refresh state: one refresh at a time, duplicates ignored.
#[derive(Default)]
pub struct PullToRefresh {
    refreshing: bool,
}

impl PullToRefresh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_refreshing(&self) -> bool {
        self.refreshing
    }

    /// A refresh event arrived. `true` when the caller must run it
    /// (and then call [`Self::finish`], whatever happens); a duplicate
    /// event while one runs is ignored, without finishing.
    pub fn begin_refresh(&mut self) -> bool {
        if self.refreshing {
            return false;
        }
        self.refreshing = true;
        true
    }

    /// Whether the begun refresh may proceed: not blocked, and still
    /// the tab and route the gesture started on. When it may not, the
    /// caller still finishes the native gesture.
    pub fn refresh_may_proceed(
        &self,
        blocked: &PullBlocked,
        context: &PullToRefreshContext,
        current_tab: Option<PullTab<'_>>,
    ) -> bool {
        !blocked.is_blocked() && is_pull_to_refresh_context_current(context, current_tab)
    }

    pub fn finish(&mut self) {
        self.refreshing = false;
    }
}

/// One check of the wait after a refresh starts.
#[derive(Clone, Copy, Default)]
pub struct RefreshWait {
    pub blocked: bool,
    /// The current tab is no longer the refreshed one (id or route).
    pub tab_changed: bool,
    pub tab_loading: bool,
    /// A loading indicator outside a retained page is showing.
    pub loading_indicator: bool,
    pub subscription_feed_refreshing: bool,
}

/// Whether the wait loop keeps waiting at `now` for a refresh that
/// started waiting at `started_at` (both `Date.now()` milliseconds).
/// The loop always waits once before its first check; the caller
/// sleeps [`REFRESH_WAIT_POLL_MS`] between checks.
pub fn refresh_keeps_waiting(wait: &RefreshWait, started_at: f64, now: f64) -> bool {
    if wait.blocked || wait.tab_changed {
        return false;
    }
    now < started_at + REFRESH_WAIT_DEADLINE_MS
        && (wait.tab_loading || wait.loading_indicator || wait.subscription_feed_refreshing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled() -> PullBlocked {
        PullBlocked {
            pull_to_refresh_enabled: true,
            ..PullBlocked::default()
        }
    }

    fn tab<'a>(route_name: Option<&'a str>, full_path: &'a str) -> PullProbeTab<'a> {
        PullProbeTab {
            id: "a",
            route_name,
            full_path,
            refresh_key: 0,
            is_loading: false,
        }
    }

    #[test]
    fn accepts_page_content_at_the_top() {
        // Mirrors the JS target test, including fractional scroll offsets.
        assert!(can_pull_to_refresh_target(
            true,
            true,
            false,
            0.4,
            false,
            &[]
        ));
        assert!(can_pull_to_refresh_target(
            true,
            true,
            false,
            1.0,
            false,
            &[]
        ));
        assert!(!can_pull_to_refresh_target(
            true,
            true,
            false,
            20.0,
            false,
            &[]
        ));
        assert!(!can_pull_to_refresh_target(
            true,
            false,
            false,
            0.0,
            false,
            &[]
        ));
        assert!(!can_pull_to_refresh_target(
            false,
            false,
            false,
            0.0,
            false,
            &[]
        ));
    }

    #[test]
    fn leaves_controls_inert_content_and_nested_scrolling_alone() {
        assert!(!can_pull_to_refresh_target(
            true,
            true,
            false,
            0.0,
            true,
            &[]
        ));
        assert!(!can_pull_to_refresh_target(
            true,
            true,
            true,
            0.0,
            false,
            &[]
        ));
        for ancestor in [
            PullAncestor {
                overflow_x: "auto",
                overflow_y: "visible",
                scroll_width: 500.0,
                client_width: 100.0,
                ..PullAncestor::default()
            },
            PullAncestor {
                overflow_x: "visible",
                overflow_y: "scroll",
                scroll_height: 500.0,
                client_height: 100.0,
                ..PullAncestor::default()
            },
        ] {
            assert!(!can_pull_to_refresh_target(
                true,
                true,
                false,
                0.0,
                false,
                &[ancestor]
            ));
        }
        // A scrollable ancestor with nothing to scroll does not block,
        // and neither does one within the 1px tolerance.
        let fits = PullAncestor {
            overflow_y: "auto",
            scroll_height: 101.0,
            client_height: 100.0,
            scroll_width: 100.0,
            client_width: 100.0,
            ..PullAncestor::default()
        };
        assert!(can_pull_to_refresh_target(
            true,
            true,
            false,
            0.0,
            false,
            &[fits]
        ));
    }

    #[test]
    fn probe_captures_the_tab_and_blocks() {
        let probe = |blocked: &PullBlocked, tab: Option<PullProbeTab<'_>>, shorts: bool| {
            pull_to_refresh_probe(
                blocked,
                false,
                tab,
                shorts,
                true,
                80.0,
                800.0,
                Some("#ffffff"),
                " #ffffff ",
            )
        };
        let context = probe(
            &enabled(),
            Some(tab(Some("subscriptions"), "/subscriptions")),
            false,
        )
        .unwrap();
        assert_eq!(context.tab_id, "a");
        assert_eq!(context.offset, 0.1);
        assert_eq!(context.background_color, "#ffffff");

        for blocked in [
            PullBlocked {
                any_prompt_open: true,
                ..enabled()
            },
            PullBlocked {
                settings_window_open: true,
                ..enabled()
            },
            PullBlocked {
                side_nav_open: true,
                ..enabled()
            },
            PullBlocked {
                fullscreen: true,
                ..enabled()
            },
            PullBlocked {
                document_hidden: true,
                ..enabled()
            },
            PullBlocked::default(), // preference off
        ] {
            assert_eq!(
                probe(
                    &blocked,
                    Some(tab(Some("subscriptions"), "/subscriptions")),
                    false
                ),
                None
            );
        }
        let mut loading = tab(Some("subscriptions"), "/subscriptions");
        loading.is_loading = true;
        assert_eq!(probe(&enabled(), Some(loading), false), None);
        assert_eq!(
            probe(&enabled(), Some(tab(Some("stats"), "/stats")), false),
            None
        );
        assert_eq!(probe(&enabled(), None, false), None);

        // Only an active Shorts player on a watch page blocks; the
        // error poster without a mounted player stays refreshable.
        assert!(probe(
            &enabled(),
            Some(tab(None, "/watch/short?short=true")),
            false
        )
        .is_some());
        assert_eq!(
            probe(&enabled(), Some(tab(None, "/watch/short")), true),
            None
        );
        assert!(probe(&enabled(), Some(tab(None, "/subscriptions")), true).is_some());

        // A root above the viewport clamps the offset; no primary color
        // falls back to black.
        let context = pull_to_refresh_probe(
            &enabled(),
            false,
            Some(tab(None, "/home")),
            false,
            true,
            -40.0,
            800.0,
            None,
            "",
        )
        .unwrap();
        assert_eq!(context.offset, 0.0);
        assert_eq!(context.color, "#000000");
        assert_eq!(pull_touch_point(0.5, 0.25, 400.0, 800.0), (200.0, 200.0));
    }

    #[test]
    fn refresh_gate_and_duplicates() {
        let context = PullToRefreshContext {
            tab_id: "a".to_string(),
            full_path: "/subscriptions".to_string(),
            refresh_key: 0,
            offset: 0.1,
            color: "#ffffff".to_string(),
            background_color: "#ffffff".to_string(),
        };
        let current = PullTab {
            id: "a",
            full_path: "/subscriptions",
            refresh_key: 0,
        };
        assert!(is_pull_to_refresh_context_current(&context, Some(current)));
        assert!(!is_pull_to_refresh_context_current(
            &context,
            Some(PullTab { id: "b", ..current })
        ));
        assert!(!is_pull_to_refresh_context_current(
            &context,
            Some(PullTab {
                full_path: "/history",
                ..current
            })
        ));
        assert!(!is_pull_to_refresh_context_current(&context, None));

        let mut refresh = PullToRefresh::new();
        assert!(refresh.begin_refresh());
        // A duplicate event is ignored.
        assert!(!refresh.begin_refresh());
        assert!(refresh.refresh_may_proceed(&enabled(), &context, Some(current)));
        // Opting out rejects the pending refresh.
        assert!(!refresh.refresh_may_proceed(&PullBlocked::default(), &context, Some(current)));
        refresh.finish();
        assert!(!refresh.is_refreshing());
        assert!(refresh.begin_refresh());
    }

    #[test]
    fn wait_loop_conditions() {
        assert!(subscription_feed_refreshing(Some("subscriptions"), true));
        assert!(subscription_feed_refreshing(Some("default"), true));
        // An unrelated background refresh does not hold another page.
        assert!(!subscription_feed_refreshing(Some("home"), true));
        assert!(!subscription_feed_refreshing(Some("subscriptions"), false));
        assert!(!subscription_feed_refreshing(None, true));

        let loading = RefreshWait {
            tab_loading: true,
            ..RefreshWait::default()
        };
        assert!(refresh_keeps_waiting(&loading, 0.0, 150.0));
        assert!(!refresh_keeps_waiting(
            &loading,
            0.0,
            REFRESH_WAIT_DEADLINE_MS
        ));
        assert!(!refresh_keeps_waiting(
            &RefreshWait {
                blocked: true,
                ..loading
            },
            0.0,
            150.0
        ));
        assert!(!refresh_keeps_waiting(
            &RefreshWait {
                tab_changed: true,
                ..loading
            },
            0.0,
            150.0
        ));
        assert!(!refresh_keeps_waiting(&RefreshWait::default(), 0.0, 150.0));
        assert!(refresh_keeps_waiting(
            &RefreshWait {
                subscription_feed_refreshing: true,
                ..RefreshWait::default()
            },
            0.0,
            150.0
        ));
    }
}
