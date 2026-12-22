//! Port of the pure logic in
//! `src/renderer/views/Home/HomeRecommendationEntry.vue`.
//!
//! A recommendation card. Like the rows of other feeds, cards far from
//! the viewport keep only an empty shell with their measured size,
//! marked as a lazy tile so keyboard navigation scrolls to it and
//! focuses it once it mounts. Cards start rendered, as Home mounts the
//! feeds in batches or pages already.
//!
//! Caller boundary: rendering the shell and slot, the windowed-list
//! observer (`observeWindowedListItem`), the impression observer, the
//! browsing-suspension composable, reading the store getters and
//! `process.env.IS_NATIVE`, and emitting `impression` stay with the
//! caller, which passes the measured bounds and flags in. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// Default of the `impressions` prop: local recommendations learn from
/// the cards that were seen only when the caller opts in.
pub const DEFAULT_IMPRESSIONS: bool = false;
/// Class marking the empty shell of an unmounted card.
pub const SHELL_CLASS: &str = "windowedListShell";
/// Attribute carrying the video ID: `data-feed-item-key`.
pub const FEED_ITEM_KEY_ATTRIBUTE: &str = "data-feed-item-key";
/// Selector for descendants that keep the card mounted: an expanded
/// control or an open dialog.
pub const PROTECTING_DESCENDANT_SELECTOR: &str = "[aria-expanded=\"true\"], [role=\"dialog\"]";
/// Overscan from `helpers/windowedList.js`
/// (`WINDOWED_LIST_OVERSCAN_PX`), re-exported because the protection
/// check below is written against it.
pub const WINDOWED_LIST_OVERSCAN_PX: f64 = 800.0;

/// Whether windowing is active at all: `const windowed =
/// process.env.IS_NATIVE`. That is the raw environment value, so JS
/// truthiness applies: unset and the empty string are off, but any
/// other string, including `"false"`, is on.
pub fn windowed(is_native_env: Option<&str>) -> bool {
    matches!(is_native_env, Some(value) if !value.is_empty())
}

/// Whether the impression observer starts on mount:
/// `if (props.impressions)`. Its stop function is called on unmount
/// when one was started (`stopImpressions?.()`).
pub fn observes_impressions(impressions: bool) -> bool {
    impressions
}

/// The card state the template reads: `visible` (starting rendered)
/// and `shellHeight` (starting at 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryState {
    pub visible: bool,
    pub shell_height: f64,
}

impl Default for EntryState {
    fn default() -> Self {
        Self {
            visible: true,
            shell_height: 0.0,
        }
    }
}

impl EntryState {
    pub fn new() -> Self {
        Self::default()
    }

    /// The observer's `mount` callback: the card renders again. The
    /// measured shell height is kept for the next unmount.
    pub fn on_mount(&mut self) {
        self.visible = true;
    }

    /// The observer's `unmount` callback: remember the measured
    /// height, then drop to the empty shell.
    pub fn on_unmount(&mut self, height: f64) {
        self.shell_height = height;
        self.visible = false;
    }

    /// The observer's `isMounted` callback.
    pub fn is_mounted(&self) -> bool {
        self.visible
    }

    /// Whether the slot renders: `v-if="visible"`.
    pub fn renders_slot(&self) -> bool {
        self.visible
    }

    /// The shell class: `{ windowedListShell: !visible }`.
    pub fn shell_class(&self) -> Option<&'static str> {
        if self.visible {
            None
        } else {
            Some(SHELL_CLASS)
        }
    }

    /// The shell style: `!visible && shellHeight ? { blockSize:
    /// `${shellHeight}px` } : undefined`. JS truthiness applies to
    /// the height, so 0 and NaN give no style, while a negative or
    /// infinite height still formats into the template string.
    pub fn shell_block_size(&self) -> Option<String> {
        if self.visible || self.shell_height == 0.0 || self.shell_height.is_nan() {
            None
        } else {
            Some(format!("{}px", format_js_number(self.shell_height)))
        }
    }
}

/// Formats a number the way a JS template string does for the values a
/// measured height can take: integers without a decimal point, and
/// `Infinity` spelled out.
fn format_js_number(value: f64) -> String {
    if value == f64::INFINITY {
        "Infinity".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        format!("{value}")
    }
}

/// The observer's `isProtected` check. A disconnected element is
/// always protected. Otherwise the card is protected while it is
/// within the overscan band around the viewport (KeepAlive can report
/// an old intersection as Home reattaches, so this is measured
/// directly), while it contains the focused element, or while it
/// contains an expanded control or a dialog. The band comparisons are
/// strict, and NaN bounds fail them, as in the source.
pub fn is_protected(
    is_connected: bool,
    bounds_bottom: f64,
    bounds_top: f64,
    viewport_height: f64,
    contains_active_element: bool,
    has_protecting_descendant: bool,
) -> bool {
    if !is_connected {
        return true;
    }
    (bounds_bottom > -WINDOWED_LIST_OVERSCAN_PX
        && bounds_top < viewport_height + WINDOWED_LIST_OVERSCAN_PX)
        || contains_active_element
        || has_protecting_descendant
}

/// Something the component watches while windowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchSource {
    /// The shell element itself.
    ShellElement,
    /// `props.data` or `props.layout`: changes to the video or the
    /// layout rebuild the card, whose size can change.
    DataOrLayout,
    /// Title line limit, font size, app font or hide-recommendation
    /// details: these change card heights without a resize that
    /// remeasures shells.
    CardHeightSetting,
}

/// What a watch firing does to the windowed-list item. Every action
/// is optional-chained in the source (`windowItem?.…`), so with no
/// item (no shell element yet, or not windowed) nothing happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchAction {
    /// Dispose the old item and observe the new shell element, or
    /// stop entirely when there is none.
    ReplaceItem,
    Refresh,
    Remeasure,
}

/// The action for one watch firing.
pub fn watch_action(source: WatchSource) -> WatchAction {
    match source {
        WatchSource::ShellElement => WatchAction::ReplaceItem,
        WatchSource::DataOrLayout => WatchAction::Refresh,
        WatchSource::CardHeightSetting => WatchAction::Remeasure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_start_rendered_with_no_shell() {
        let state = EntryState::new();
        assert!(state.visible);
        assert!(state.is_mounted());
        assert!(state.renders_slot());
        assert_eq!(state.shell_class(), None);
        assert_eq!(state.shell_block_size(), None);
    }

    #[test]
    fn unmount_keeps_an_empty_shell_at_the_measured_height() {
        let mut state = EntryState::new();
        state.on_unmount(240.0);
        assert!(!state.visible);
        assert!(!state.renders_slot());
        assert_eq!(state.shell_class(), Some("windowedListShell"));
        assert_eq!(state.shell_block_size().as_deref(), Some("240px"));

        state.on_mount();
        assert!(state.visible);
        assert_eq!(state.shell_class(), None);
        assert_eq!(state.shell_block_size(), None);
        // The height survives remounting for the next shell.
        assert_eq!(state.shell_height, 240.0);
    }

    #[test]
    fn shell_style_follows_js_truthiness_of_the_height() {
        let mut state = EntryState::new();
        // 0 and NaN are falsy in JS: no style.
        state.on_unmount(0.0);
        assert_eq!(state.shell_block_size(), None);
        state.on_unmount(f64::NAN);
        assert_eq!(state.shell_block_size(), None);
        // Fractional, negative and infinite heights still format.
        state.on_unmount(120.5);
        assert_eq!(state.shell_block_size().as_deref(), Some("120.5px"));
        state.on_unmount(-5.0);
        assert_eq!(state.shell_block_size().as_deref(), Some("-5px"));
        state.on_unmount(f64::INFINITY);
        assert_eq!(state.shell_block_size().as_deref(), Some("Infinitypx"));
        state.on_unmount(f64::NEG_INFINITY);
        assert_eq!(state.shell_block_size().as_deref(), Some("-Infinitypx"));
    }

    #[test]
    fn windowing_follows_js_truthiness_of_the_env_value() {
        assert!(!windowed(None));
        assert!(!windowed(Some("")));
        assert!(windowed(Some("true")));
        // A non-empty string is truthy even when it spells false.
        assert!(windowed(Some("false")));
        assert!(windowed(Some("0")));
    }

    #[test]
    fn impressions_observer_only_when_opted_in() {
        assert!(!observes_impressions(DEFAULT_IMPRESSIONS));
        assert!(observes_impressions(true));
    }

    #[test]
    fn disconnected_cards_are_always_protected() {
        assert!(is_protected(
            false, -10_000.0, 10_000.0, 800.0, false, false
        ));
        assert!(is_protected(
            false,
            f64::NAN,
            f64::NAN,
            f64::NAN,
            false,
            false
        ));
    }

    #[test]
    fn protection_band_is_strict_at_the_overscan_edges() {
        // Viewport 800 tall, overscan 800: band is (-800, 1600).
        assert!(is_protected(true, 100.0, 0.0, 800.0, false, false));
        assert!(is_protected(true, -799.0, 1599.0, 800.0, false, false));
        // Exactly on an edge is outside: the comparisons are strict.
        assert!(!is_protected(true, -800.0, 0.0, 800.0, false, false));
        assert!(!is_protected(true, 100.0, 1600.0, 800.0, false, false));
        assert!(!is_protected(true, -900.0, -1000.0, 800.0, false, false));
        assert!(!is_protected(true, 2000.0, 1900.0, 800.0, false, false));
        // NaN bounds fail both comparisons.
        assert!(!is_protected(true, f64::NAN, 0.0, 800.0, false, false));
        assert!(!is_protected(true, 100.0, f64::NAN, 800.0, false, false));
    }

    #[test]
    fn focus_or_open_descendant_protects_offscreen_cards() {
        assert!(is_protected(true, -900.0, -1000.0, 800.0, true, false));
        assert!(is_protected(true, -900.0, -1000.0, 800.0, false, true));
        assert!(is_protected(true, -900.0, -1000.0, 800.0, true, true));
    }

    #[test]
    fn watches_map_to_item_actions() {
        assert_eq!(
            watch_action(WatchSource::ShellElement),
            WatchAction::ReplaceItem
        );
        assert_eq!(
            watch_action(WatchSource::DataOrLayout),
            WatchAction::Refresh
        );
        assert_eq!(
            watch_action(WatchSource::CardHeightSetting),
            WatchAction::Remeasure
        );
        assert_eq!(FEED_ITEM_KEY_ATTRIBUTE, "data-feed-item-key");
        assert_eq!(
            PROTECTING_DESCENDANT_SELECTOR,
            "[aria-expanded=\"true\"], [role=\"dialog\"]"
        );
        assert_eq!(WINDOWED_LIST_OVERSCAN_PX, 800.0);
    }
}
