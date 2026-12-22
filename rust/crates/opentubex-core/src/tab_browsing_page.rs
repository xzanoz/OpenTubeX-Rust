//! Port of `src/renderer/components/TabContent/TabBrowsingPage.vue`:
//! one tab's browsing page, which may stay mounted behind Watch or
//! for Back while another page is shown.
//!
//! Caller boundary: Vue reactivity, the router, the tab lifecycle
//! and navigation services, and the resize observer stay with the
//! caller. This module owns the decisions that keep a retained page
//! from acting on the tab: route syncing, lifecycle hook gating,
//! navigation forwarding with a held replace, and the shown-width
//! freeze while suspended. There is no JavaScript unit test for this
//! component; the tests below come from the source branches.

/// The keys this page provides to its children. `isTabActive` and
/// the tab lifecycle, presented, and suspended keys carry the
/// caller's reactive values; the route and router keys are the
/// injected route and the guarded router facade below.
pub const PROVIDE_IS_TAB_ACTIVE: &str = "isTabActive";

/// A route as the injected reactive object holds it: its `fullPath`
/// and its other fields in key order. Field values are the caller's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InjectedRoute<V> {
    pub full_path: Option<String>,
    pub fields: Vec<(String, V)>,
}

/// Sync the injected route from the tab's route. A route with the
/// same `fullPath` is left alone entirely, even if other fields
/// changed. Otherwise fields the new route no longer has are
/// deleted, then every new field is assigned: existing keys keep
/// their position, new keys append in route order, as
/// `Object.assign` does. Returns whether it synced.
pub fn sync_route<V: Clone>(
    injected: &mut InjectedRoute<V>,
    full_path: &str,
    fields: &[(String, V)],
) -> bool {
    if injected.full_path.as_deref() == Some(full_path) {
        return false;
    }
    injected
        .fields
        .retain(|(key, _)| fields.iter().any(|(new_key, _)| new_key == key));
    for (key, value) in fields {
        match injected.fields.iter_mut().find(|(known, _)| known == key) {
            Some((_, known_value)) => *known_value = value.clone(),
            None => injected.fields.push((key.clone(), value.clone())),
        }
    }
    injected.full_path = Some(full_path.to_string());
    true
}

/// A tab lifecycle hook a page can register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleHook {
    Activate,
    Deactivate,
    BeforeNavigate,
    AfterNavigate,
    PullToRefresh,
    BeforeDispose,
    BeforeReload,
}

/// What the forwarded hook does when the tab calls it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookAction {
    /// Run every registered hook, over a snapshot of the set.
    Run,
    /// A retained page must not act on the tab's navigation,
    /// presentation, or pull to refresh.
    SkipNotCurrent,
    /// Dispose already ran.
    SkipDisposed,
}

/// The forwarded lifecycle hooks' state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lifecycle {
    disposed: bool,
}

impl Lifecycle {
    pub fn new() -> Self {
        Self { disposed: false }
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// Decide one forwarded hook call. Dispose runs once;
    /// before-reload marks disposed and runs even after a dispose;
    /// the rest run only while this page is the one the tab shows,
    /// disposed or not.
    pub fn forward(&mut self, hook: LifecycleHook, current: bool) -> HookAction {
        match hook {
            LifecycleHook::BeforeDispose => {
                if self.disposed {
                    HookAction::SkipDisposed
                } else {
                    self.disposed = true;
                    HookAction::Run
                }
            }
            LifecycleHook::BeforeReload => {
                self.disposed = true;
                HookAction::Run
            }
            _ => {
                if current {
                    HookAction::Run
                } else {
                    HookAction::SkipNotCurrent
                }
            }
        }
    }

    /// Unmount cleanup: pages kept for Back, and the page Back
    /// leaves, unmount without the tab's navigation hooks, so they
    /// get the cleanup a closing tab would. The caller also
    /// disconnects the width observer and unregisters the hooks.
    pub fn unmount(&mut self) -> HookAction {
        self.forward(LifecycleHook::BeforeDispose, false)
    }
}

/// The indexes of hooks that failed in one run. A failing hook is
/// logged and does not stop the hooks after it.
pub fn failed_hook_indexes(results: &[bool]) -> Vec<usize> {
    results
        .iter()
        .enumerate()
        .filter_map(|(index, succeeded)| (!succeeded).then_some(index))
        .collect()
}

/// A router facade method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouterMethod {
    Push,
    Replace,
    Go,
    Back,
    Forward,
}

/// What one guarded router call does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouterAction {
    /// Forward to the tab's router and return its result.
    Delegate,
    /// Hold the replace until Back shows this page again, such as a
    /// channel URL it resolved; resolves at once meanwhile.
    HoldReplace,
    /// Drop the call; resolves at once.
    Drop,
}

/// The guarded router's held replace. A retained page must not
/// navigate the page the tab shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardedRouter<L> {
    pending_replace: Option<L>,
}

impl<L> GuardedRouter<L> {
    pub fn new() -> Self {
        Self {
            pending_replace: None,
        }
    }

    pub fn pending_replace(&self) -> Option<&L> {
        self.pending_replace.as_ref()
    }

    /// One router call from this page. `location` is the replace
    /// target, kept only when the call is held; a second held
    /// replace overwrites the first.
    pub fn call(
        &mut self,
        method: RouterMethod,
        current: bool,
        location: Option<L>,
    ) -> RouterAction {
        if current {
            return RouterAction::Delegate;
        }
        if method == RouterMethod::Replace {
            self.pending_replace = location;
            RouterAction::HoldReplace
        } else {
            RouterAction::Drop
        }
    }

    /// The page became current or stopped being current: a held
    /// replace is handed back to run once Back shows the page.
    /// Losing currency keeps it held.
    pub fn on_current_change(&mut self, current: bool) -> Option<L> {
        if current {
            self.pending_replace.take()
        } else {
            None
        }
    }
}

/// One resize observation of the page element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeObservation {
    /// `getBoundingClientRect().width`.
    pub rect_width: f64,
    /// Whether the computed `box-sizing` is `border-box`.
    pub border_box: bool,
    /// `borderBoxSize[0].inlineSize`.
    pub border_inline_size: f64,
    /// `contentBoxSize[0].inlineSize`.
    pub content_inline_size: f64,
}

/// The width a page was shown at, frozen while it is kept hidden
/// behind Watch so it does not lay out again at the wider width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShownWidth {
    width: f64,
}

impl ShownWidth {
    pub fn new() -> Self {
        Self { width: 0.0 }
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    /// One resize observation. While suspended nothing is recorded.
    /// The observed sizes are rounded to layout units, so the rect
    /// width is used, adjusted by the border and padding the width
    /// replaces when the box sizing is not `border-box`. Only a
    /// positive width is kept.
    pub fn observe(&mut self, suspended: bool, observation: ResizeObservation) {
        if suspended {
            return;
        }
        let mut width = observation.rect_width;
        if !observation.border_box {
            width -= observation.border_inline_size - observation.content_inline_size;
        }
        if width > 0.0 {
            self.width = width;
        }
    }

    /// The `--browsing-page-width` value to set while suspended, or
    /// `None` to remove the property: only a suspended page with a
    /// recorded width freezes.
    pub fn frozen_width(&self, suspended: bool) -> Option<String> {
        (suspended && self.width > 0.0).then(|| format!("{}px", self.width))
    }
}

/// What to do with the width observer when the page element
/// changes: unobserve the previous element, observe the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementChange<E> {
    pub unobserve: Option<E>,
    pub observe: Option<E>,
}

pub fn element_change<E>(previous: Option<E>, element: Option<E>) -> ElementChange<E> {
    ElementChange {
        unobserve: previous,
        observe: element,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, i64)]) -> Vec<(String, i64)> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), *value))
            .collect()
    }

    #[test]
    fn route_syncs_into_an_empty_injected_route() {
        let mut injected = InjectedRoute::default();
        assert!(sync_route(
            &mut injected,
            "/watch?v=1",
            &fields(&[("name", 1)])
        ));
        assert_eq!(injected.full_path.as_deref(), Some("/watch?v=1"));
        assert_eq!(injected.fields, fields(&[("name", 1)]));
    }

    #[test]
    fn same_full_path_leaves_the_route_alone() {
        let mut injected = InjectedRoute::default();
        sync_route(&mut injected, "/watch?v=1", &fields(&[("name", 1)]));
        // Even changed fields are ignored while the path matches.
        assert!(!sync_route(
            &mut injected,
            "/watch?v=1",
            &fields(&[("name", 2), ("extra", 3)])
        ));
        assert_eq!(injected.fields, fields(&[("name", 1)]));
    }

    #[test]
    fn route_sync_deletes_stale_keys_and_keeps_key_order() {
        let mut injected = InjectedRoute::default();
        sync_route(
            &mut injected,
            "/a",
            &fields(&[("name", 1), ("query", 2), ("hash", 3)]),
        );
        assert!(sync_route(
            &mut injected,
            "/b",
            &fields(&[("meta", 4), ("query", 5)])
        ));
        // `query` keeps its position with the new value; `meta`
        // appends; `name` and `hash` are gone.
        assert_eq!(injected.fields, fields(&[("query", 5), ("meta", 4)]));
        assert_eq!(injected.full_path.as_deref(), Some("/b"));
    }

    #[test]
    fn retained_page_hooks_do_not_run() {
        let mut lifecycle = Lifecycle::new();
        for hook in [
            LifecycleHook::Activate,
            LifecycleHook::Deactivate,
            LifecycleHook::BeforeNavigate,
            LifecycleHook::AfterNavigate,
            LifecycleHook::PullToRefresh,
        ] {
            assert_eq!(lifecycle.forward(hook, false), HookAction::SkipNotCurrent);
            assert_eq!(lifecycle.forward(hook, true), HookAction::Run);
        }
        assert!(!lifecycle.is_disposed());
    }

    #[test]
    fn dispose_runs_once() {
        let mut lifecycle = Lifecycle::new();
        assert_eq!(
            lifecycle.forward(LifecycleHook::BeforeDispose, false),
            HookAction::Run
        );
        assert!(lifecycle.is_disposed());
        assert_eq!(
            lifecycle.forward(LifecycleHook::BeforeDispose, true),
            HookAction::SkipDisposed
        );
        assert_eq!(lifecycle.unmount(), HookAction::SkipDisposed);
    }

    #[test]
    fn before_reload_marks_disposed_and_always_runs() {
        let mut lifecycle = Lifecycle::new();
        assert_eq!(
            lifecycle.forward(LifecycleHook::BeforeReload, false),
            HookAction::Run
        );
        assert!(lifecycle.is_disposed());
        // Even after that, a reload still runs its hooks.
        assert_eq!(
            lifecycle.forward(LifecycleHook::BeforeReload, false),
            HookAction::Run
        );
        // And dispose is now spent.
        assert_eq!(
            lifecycle.forward(LifecycleHook::BeforeDispose, false),
            HookAction::SkipDisposed
        );
    }

    #[test]
    fn current_hooks_run_even_after_dispose() {
        // The forwarded navigation hooks do not check `disposed`.
        let mut lifecycle = Lifecycle::new();
        lifecycle.forward(LifecycleHook::BeforeDispose, true);
        assert_eq!(
            lifecycle.forward(LifecycleHook::Activate, true),
            HookAction::Run
        );
    }

    #[test]
    fn unmount_disposes_a_retained_page() {
        let mut lifecycle = Lifecycle::new();
        assert_eq!(lifecycle.unmount(), HookAction::Run);
        assert!(lifecycle.is_disposed());
    }

    #[test]
    fn a_failing_hook_does_not_stop_the_rest() {
        assert_eq!(failed_hook_indexes(&[true, false, true, false]), [1, 3]);
        assert_eq!(failed_hook_indexes(&[true, true]), Vec::<usize>::new());
        assert_eq!(failed_hook_indexes(&[]), Vec::<usize>::new());
    }

    #[test]
    fn current_page_navigation_delegates() {
        let mut router = GuardedRouter::new();
        for method in [
            RouterMethod::Push,
            RouterMethod::Replace,
            RouterMethod::Go,
            RouterMethod::Back,
            RouterMethod::Forward,
        ] {
            assert_eq!(
                router.call(method, true, Some("/x")),
                RouterAction::Delegate
            );
        }
        assert_eq!(router.pending_replace(), None);
    }

    #[test]
    fn retained_page_navigation_is_dropped_except_replace() {
        let mut router = GuardedRouter::new();
        for method in [
            RouterMethod::Push,
            RouterMethod::Go,
            RouterMethod::Back,
            RouterMethod::Forward,
        ] {
            assert_eq!(router.call(method, false, Some("/x")), RouterAction::Drop);
        }
        assert_eq!(router.pending_replace(), None);
        assert_eq!(
            router.call(RouterMethod::Replace, false, Some("/channel")),
            RouterAction::HoldReplace
        );
        assert_eq!(router.pending_replace(), Some(&"/channel"));
    }

    #[test]
    fn a_second_held_replace_overwrites_the_first() {
        let mut router = GuardedRouter::new();
        router.call(RouterMethod::Replace, false, Some("/first"));
        router.call(RouterMethod::Replace, false, Some("/second"));
        assert_eq!(router.on_current_change(true), Some("/second"));
        // It runs once.
        assert_eq!(router.on_current_change(true), None);
    }

    #[test]
    fn losing_currency_keeps_the_replace_held() {
        let mut router = GuardedRouter::new();
        router.call(RouterMethod::Replace, false, Some("/channel"));
        assert_eq!(router.on_current_change(false), None);
        assert_eq!(router.pending_replace(), Some(&"/channel"));
        assert_eq!(router.on_current_change(true), Some("/channel"));
    }

    fn observation(rect_width: f64) -> ResizeObservation {
        ResizeObservation {
            rect_width,
            border_box: true,
            border_inline_size: rect_width,
            content_inline_size: rect_width,
        }
    }

    #[test]
    fn shown_width_records_the_rect_width() {
        let mut shown = ShownWidth::new();
        assert_eq!(shown.width(), 0.0);
        shown.observe(false, observation(800.5));
        assert_eq!(shown.width(), 800.5);
        shown.observe(false, observation(1024.0));
        assert_eq!(shown.width(), 1024.0);
    }

    #[test]
    fn suspended_observations_are_ignored() {
        let mut shown = ShownWidth::new();
        shown.observe(false, observation(800.0));
        shown.observe(true, observation(1200.0));
        assert_eq!(shown.width(), 800.0);
    }

    #[test]
    fn non_border_box_width_subtracts_border_and_padding() {
        let mut shown = ShownWidth::new();
        shown.observe(
            false,
            ResizeObservation {
                rect_width: 820.0,
                border_box: false,
                border_inline_size: 820.0,
                content_inline_size: 800.0,
            },
        );
        assert_eq!(shown.width(), 800.0);
    }

    #[test]
    fn non_positive_widths_are_not_kept() {
        let mut shown = ShownWidth::new();
        shown.observe(false, observation(800.0));
        shown.observe(false, observation(0.0));
        shown.observe(false, observation(-10.0));
        shown.observe(false, observation(f64::NAN));
        assert_eq!(shown.width(), 800.0);
    }

    #[test]
    fn frozen_width_only_while_suspended_with_a_recorded_width() {
        let mut shown = ShownWidth::new();
        assert_eq!(shown.frozen_width(true), None);
        shown.observe(false, observation(800.5));
        assert_eq!(shown.frozen_width(false), None);
        assert_eq!(shown.frozen_width(true).as_deref(), Some("800.5px"));
        shown.observe(false, observation(1024.0));
        assert_eq!(shown.frozen_width(true).as_deref(), Some("1024px"));
    }

    #[test]
    fn element_change_unobserves_previous_and_observes_new() {
        assert_eq!(
            element_change(Some("old"), Some("new")),
            ElementChange {
                unobserve: Some("old"),
                observe: Some("new"),
            }
        );
        assert_eq!(
            element_change(None::<&str>, Some("new")),
            ElementChange {
                unobserve: None,
                observe: Some("new"),
            }
        );
        assert_eq!(
            element_change(Some("old"), None::<&str>),
            ElementChange {
                unobserve: Some("old"),
                observe: None,
            }
        );
    }
}
