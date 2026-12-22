//! Observer wiring of `LightsOffOverlay.vue`
//! (`src/renderer/components/FtShakaVideoPlayer/LightsOffOverlay.vue`):
//! `observePlayer`, the mount/watch/unmount lifecycle, and the listener
//! sets they register. The hole geometry and animation tracking
//! decisions are already ported in `lights_off_overlay`; that module
//! leaves the observers with the caller, and neither it nor
//! `lights_off_overlay_style` names `observePlayer`, `transitionrun`,
//! or the `autoUpdate` options, so this wiring was not yet ported.
//!
//! Caller boundary: Vue, the DOM, `ResizeObserver`/`MutationObserver`,
//! `@floating-ui/dom`'s `autoUpdate`, and `requestAnimationFrame` stay
//! with the caller, which performs each step these plans name in order.
//! Elements are opaque IDs; the caller supplies the player-to-root
//! ancestor chain and the chrome bars it queried. There is no direct
//! JavaScript unit test for this component, so the tests below follow
//! the branches of the source.

/// The chrome bars observed alongside the player and its ancestors, as
/// the selector the caller queries with (also in `lights_off_overlay`).
pub const CHROME_SELECTOR: &str = ".topNav, .tabBar, .sideNav";

/// The attributes whose changes can move or clip the player, or hide
/// the navigation without a transition.
pub const OBSERVED_ATTRIBUTES: [&str; 2] = ["class", "style"];

/// The `autoUpdate` options: only layout shifts are tracked, as size
/// and scroll changes already reach the resize and mutation observers
/// and the window scroll listener. Content added or removed elsewhere
/// can move the player without changing its size, and the layout-shift
/// tracking notices that move, so unrelated updates such as live chat
/// rows do not measure it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutShiftOptions {
    pub ancestor_scroll: bool,
    pub ancestor_resize: bool,
    pub element_resize: bool,
    pub layout_shift: bool,
}

pub const LAYOUT_SHIFT_OPTIONS: LayoutShiftOptions = LayoutShiftOptions {
    ancestor_scroll: false,
    ancestor_resize: false,
    element_resize: false,
    layout_shift: true,
};

/// One `observePlayer` run, as the steps the caller performs in order.
/// The previous observers are always torn down first, even when the
/// new player is `None`, because the player can mount after the
/// overlay and this runs again whenever it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservePlan {
    /// Disconnect the previous resize observer, if one exists.
    pub disconnect_resize: bool,
    /// Disconnect the previous mutation observer, if one exists.
    pub disconnect_mutation: bool,
    /// Stop the previous layout-shift tracking, if one was started.
    pub stop_layout_shift: bool,
    /// Elements both new observers watch: the player and each ancestor
    /// up to the root, then every chrome bar. Empty ancestors when
    /// there is no player; the chrome bars are still observed.
    pub observed: Vec<u64>,
    /// Start layout-shift tracking for this player, with
    /// [`LAYOUT_SHIFT_OPTIONS`]; only when a player exists.
    pub track_layout_shift_for: Option<u64>,
    /// `scheduleUpdate` runs at the end either way.
    pub schedule_update: bool,
}

pub fn observe_plan(
    had_resize_observer: bool,
    had_mutation_observer: bool,
    had_layout_shift_tracking: bool,
    player_chain: &[u64],
    chrome_bars: &[u64],
) -> ObservePlan {
    let mut observed = player_chain.to_vec();
    observed.extend_from_slice(chrome_bars);
    ObservePlan {
        disconnect_resize: had_resize_observer,
        disconnect_mutation: had_mutation_observer,
        stop_layout_shift: had_layout_shift_tracking,
        observed,
        track_layout_shift_for: player_chain.first().copied(),
        schedule_update: true,
    }
}

/// A window/document listener the lifecycle registers. Scroll is
/// captured, so scrolling any ancestor schedules an update; the
/// animation events are captured too, so transitions and animations
/// starting anywhere are tracked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listener {
    pub target: &'static str,
    pub event: &'static str,
    pub capture: bool,
    pub handler: &'static str,
}

/// The listeners `onMounted` adds, in registration order. Mounting
/// also marks the overlay mounted (so `scheduleUpdate` may run) and
/// observes the current player before these are added.
pub const MOUNT_LISTENERS: [Listener; 4] = [
    Listener {
        target: "window",
        event: "scroll",
        capture: true,
        handler: "scheduleUpdate",
    },
    Listener {
        target: "window",
        event: "resize",
        capture: false,
        handler: "scheduleUpdate",
    },
    Listener {
        target: "document",
        event: "transitionrun",
        capture: true,
        handler: "trackAnimation",
    },
    Listener {
        target: "document",
        event: "animationstart",
        capture: true,
        handler: "trackAnimation",
    },
];

/// The player watcher re-observes only once mounted; a player that
/// changes before mount is picked up by the mount itself.
pub fn watch_reobserves(mounted: bool) -> bool {
    mounted
}

/// The `onBeforeUnmount` teardown, in source order: unmount first so
/// no update is scheduled, cancel the pending frame, disconnect both
/// observers, stop layout-shift tracking, forget the tracked
/// animations, then remove exactly the mount listeners. The observer
/// disconnects and the tracking stop are optional-chained in the
/// source, so they run only when those exist; the rest always run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnmountPlan {
    pub mark_unmounted: bool,
    pub cancel_animation_frame: bool,
    pub disconnect_resize: bool,
    pub disconnect_mutation: bool,
    pub stop_layout_shift: bool,
    pub clear_animations: bool,
    pub remove_listeners: [Listener; 4],
}

pub fn unmount_plan(
    had_resize_observer: bool,
    had_mutation_observer: bool,
    had_layout_shift_tracking: bool,
) -> UnmountPlan {
    UnmountPlan {
        mark_unmounted: true,
        cancel_animation_frame: true,
        disconnect_resize: had_resize_observer,
        disconnect_mutation: had_mutation_observer,
        stop_layout_shift: had_layout_shift_tracking,
        clear_animations: true,
        remove_listeners: MOUNT_LISTENERS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observing_watches_the_chain_then_the_chrome() {
        let plan = observe_plan(true, true, true, &[1, 2, 3], &[7, 8]);
        assert!(plan.disconnect_resize);
        assert!(plan.disconnect_mutation);
        assert!(plan.stop_layout_shift);
        assert_eq!(plan.observed, vec![1, 2, 3, 7, 8]);
        assert_eq!(plan.track_layout_shift_for, Some(1));
        assert!(plan.schedule_update);
    }

    #[test]
    fn without_a_player_only_the_chrome_is_observed() {
        let plan = observe_plan(false, false, false, &[], &[7]);
        assert!(!plan.disconnect_resize);
        assert!(!plan.disconnect_mutation);
        assert!(!plan.stop_layout_shift);
        assert_eq!(plan.observed, vec![7]);
        assert_eq!(plan.track_layout_shift_for, None);
        assert!(plan.schedule_update);
    }

    #[test]
    fn layout_shift_tracking_ignores_scroll_and_resize() {
        assert_eq!(
            LAYOUT_SHIFT_OPTIONS,
            LayoutShiftOptions {
                ancestor_scroll: false,
                ancestor_resize: false,
                element_resize: false,
                layout_shift: true,
            }
        );
        assert_eq!(OBSERVED_ATTRIBUTES, ["class", "style"]);
    }

    #[test]
    fn mount_listeners_capture_scroll_and_animation_events() {
        let events: Vec<(&str, bool)> = MOUNT_LISTENERS
            .iter()
            .map(|listener| (listener.event, listener.capture))
            .collect();
        assert_eq!(
            events,
            vec![
                ("scroll", true),
                ("resize", false),
                ("transitionrun", true),
                ("animationstart", true),
            ]
        );
        assert_eq!(MOUNT_LISTENERS[0].handler, "scheduleUpdate");
        assert_eq!(MOUNT_LISTENERS[3].handler, "trackAnimation");
    }

    #[test]
    fn the_watcher_waits_for_mount() {
        assert!(!watch_reobserves(false));
        assert!(watch_reobserves(true));
    }

    #[test]
    fn unmount_removes_exactly_the_mount_listeners() {
        let plan = unmount_plan(true, false, true);
        assert!(plan.mark_unmounted);
        assert!(plan.cancel_animation_frame);
        assert!(plan.disconnect_resize);
        assert!(!plan.disconnect_mutation);
        assert!(plan.stop_layout_shift);
        assert!(plan.clear_animations);
        assert_eq!(plan.remove_listeners, MOUNT_LISTENERS);
    }
}
