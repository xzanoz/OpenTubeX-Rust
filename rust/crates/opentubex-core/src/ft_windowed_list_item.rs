//! Port of `src/renderer/components/FtWindowedListItem/FtWindowedListItem.vue`
//! (pure logic).
//!
//! Caller boundary: the DOM element, `observeNestedWindowedListItem`
//! from `helpers/windowedList` (including its `mountIfNear`), measuring
//! the row, and rendering the slot stay with the caller; it feeds the
//! observer callbacks and prop changes in. There is no JS unit test for
//! this component; the tests below follow the source branches.

/// The default root tag (`tag` prop default).
pub const DEFAULT_TAG: &str = "div";

/// The class a hidden row's shell carries.
pub const SHELL_CLASS: &str = "windowedListShell";

/// The inline style of a hidden row's shell: `boxSizing: 'border-box'`
/// plus a `blockSize` only when a height was measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellStyle {
    pub box_sizing: &'static str,
    pub block_size: Option<String>,
}

/// The template's `:style`: nothing while visible; while hidden, the
/// shell keeps its measured border-box height. A `shellHeight` of `0`
/// (never measured) or `NaN` is falsy in JavaScript and leaves the size
/// to the stylesheet estimate; any other value, negative included, is
/// interpolated as `` `${shellHeight}px` ``.
pub fn shell_style(visible: bool, shell_height: f64) -> Option<ShellStyle> {
    if visible {
        return None;
    }
    let block_size = if shell_height == 0.0 || shell_height.is_nan() {
        None
    } else if shell_height.is_infinite() {
        Some(if shell_height > 0.0 {
            "Infinitypx".to_string()
        } else {
            "-Infinitypx".to_string()
        })
    } else {
        Some(format!("{shell_height}px"))
    };
    Some(ShellStyle {
        box_sizing: "border-box",
        block_size,
    })
}

/// What the element watcher asks the caller to do when the row element
/// appears, changes, or goes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementAction {
    /// Dispose the previous observer (`windowItem?.dispose()`), when
    /// there was one.
    pub dispose_previous: bool,
    /// Start observing the new element.
    pub observe: bool,
}

/// The component's windowing state. On non-native builds (`windowed`
/// false, from `process.env.IS_NATIVE`) no observer or watchers are
/// registered and the row is simply always visible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowedListItem {
    windowed: bool,
    pub visible: bool,
    pub shell_height: f64,
    mount_when_thawed: bool,
    observer_present: bool,
}

impl WindowedListItem {
    /// `visible` starts as `!windowed || initiallyVisible ||
    /// keepMounted`, so rows meant to show first do not flash empty;
    /// `shellHeight` starts at `0`.
    pub fn new(windowed: bool, initially_visible: bool, keep_mounted: bool) -> Self {
        Self {
            windowed,
            visible: !windowed || initially_visible || keep_mounted,
            shell_height: 0.0,
            mount_when_thawed: false,
            observer_present: false,
        }
    }

    /// The element watcher's body: dispose the old observer, then
    /// observe the new element if there is one. Never runs when not
    /// windowed.
    pub fn on_element_change(&mut self, has_element: bool) -> ElementAction {
        if !self.windowed {
            return ElementAction {
                dispose_previous: false,
                observe: false,
            };
        }
        let dispose_previous = self.observer_present;
        self.observer_present = has_element;
        ElementAction {
            dispose_previous,
            observe: has_element,
        }
    }

    /// The observer's `mount` callback: while frozen the mount is
    /// deferred until thaw, otherwise the row mounts now.
    pub fn on_mount_request(&mut self, frozen: bool) {
        if !self.windowed {
            return;
        }
        if frozen {
            self.mount_when_thawed = true;
        } else {
            self.visible = true;
        }
    }

    /// The observer's `unmount` callback: remember the measured height
    /// and collapse to the shell. The callback itself does not check
    /// `frozen`; protection is the observer's side of the contract.
    pub fn on_unmount(&mut self, height: f64) {
        if !self.windowed {
            return;
        }
        self.shell_height = height;
        self.visible = false;
    }

    /// The observer's `isMounted` callback.
    pub fn is_mounted(&self) -> bool {
        self.visible
    }

    /// The observer's `isProtected` callback: kept-mounted or frozen
    /// rows, the row holding focus, and rows with an expanded control
    /// or open dialog are never unmounted. The caller evaluates the two
    /// DOM checks.
    pub fn is_protected(
        &self,
        keep_mounted: bool,
        frozen: bool,
        contains_active_element: bool,
        has_expanded_or_dialog: bool,
    ) -> bool {
        keep_mounted || frozen || contains_active_element || has_expanded_or_dialog
    }

    /// The `keepMounted` watcher: turning it on mounts the row at once;
    /// turning it off changes nothing by itself.
    pub fn on_keep_mounted_change(&mut self, keep_mounted: bool) {
        if self.windowed && keep_mounted {
            self.visible = true;
        }
    }

    /// The `frozen` watcher. Returns whether the caller should invoke
    /// the observer's `mountIfNear`: only on thaw with a deferred mount
    /// pending. The pending flag is cleared either way, even when no
    /// observer exists to call.
    pub fn on_frozen_change(&mut self, frozen: bool) -> bool {
        if !self.windowed || frozen || !self.mount_when_thawed {
            return false;
        }
        self.mount_when_thawed = false;
        self.observer_present
    }

    /// `onBeforeUnmount`: dispose the observer if there is one.
    pub fn on_before_unmount(&mut self) -> bool {
        let dispose = self.observer_present;
        self.observer_present = false;
        dispose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_visibility() {
        // Not windowed: always visible, whatever the props say.
        assert!(WindowedListItem::new(false, false, false).visible);
        // Windowed rows start hidden unless told otherwise.
        assert!(!WindowedListItem::new(true, false, false).visible);
        assert!(WindowedListItem::new(true, true, false).visible);
        assert!(WindowedListItem::new(true, false, true).visible);
        assert_eq!(WindowedListItem::new(true, false, false).shell_height, 0.0);
    }

    #[test]
    fn mount_and_unmount_cycle() {
        let mut item = WindowedListItem::new(true, false, false);
        item.on_mount_request(false);
        assert!(item.visible);
        assert!(item.is_mounted());
        item.on_unmount(72.5);
        assert!(!item.visible);
        assert_eq!(item.shell_height, 72.5);
        // Remounting keeps the last measured height for the next shell.
        item.on_mount_request(false);
        assert!(item.visible);
        assert_eq!(item.shell_height, 72.5);
    }

    #[test]
    fn frozen_mounts_are_deferred_until_thaw() {
        let mut item = WindowedListItem::new(true, false, false);
        item.on_element_change(true);
        item.on_mount_request(true);
        assert!(!item.visible);
        // Still frozen: no mountIfNear, and the request stays pending.
        assert!(!item.on_frozen_change(true));
        assert!(item.on_frozen_change(false));
        // The pending flag was consumed by the thaw.
        assert!(!item.on_frozen_change(false));
    }

    #[test]
    fn thaw_without_an_observer_still_clears_the_pending_mount() {
        let mut item = WindowedListItem::new(true, false, false);
        item.on_mount_request(true);
        // No element was ever observed, so mountIfNear has no target...
        assert!(!item.on_frozen_change(false));
        // ...but the flag is gone, so a later thaw does nothing either.
        item.on_element_change(true);
        assert!(!item.on_frozen_change(false));
    }

    #[test]
    fn thaw_without_a_pending_mount_does_nothing() {
        let mut item = WindowedListItem::new(true, true, false);
        item.on_element_change(true);
        assert!(!item.on_frozen_change(false));
        assert!(item.visible);
    }

    #[test]
    fn keep_mounted_mounts_immediately() {
        let mut item = WindowedListItem::new(true, false, false);
        item.on_keep_mounted_change(false);
        assert!(!item.visible);
        item.on_keep_mounted_change(true);
        assert!(item.visible);
        // Turning it back off does not unmount by itself.
        item.on_keep_mounted_change(false);
        assert!(item.visible);
    }

    #[test]
    fn protection_covers_each_reason() {
        let item = WindowedListItem::new(true, false, false);
        assert!(!item.is_protected(false, false, false, false));
        assert!(item.is_protected(true, false, false, false));
        assert!(item.is_protected(false, true, false, false));
        assert!(item.is_protected(false, false, true, false));
        assert!(item.is_protected(false, false, false, true));
    }

    #[test]
    fn element_changes_dispose_the_previous_observer() {
        let mut item = WindowedListItem::new(true, false, false);
        assert_eq!(
            item.on_element_change(true),
            ElementAction {
                dispose_previous: false,
                observe: true
            }
        );
        assert_eq!(
            item.on_element_change(true),
            ElementAction {
                dispose_previous: true,
                observe: true
            }
        );
        assert_eq!(
            item.on_element_change(false),
            ElementAction {
                dispose_previous: true,
                observe: false
            }
        );
        assert_eq!(
            item.on_element_change(false),
            ElementAction {
                dispose_previous: false,
                observe: false
            }
        );
    }

    #[test]
    fn before_unmount_disposes_once() {
        let mut item = WindowedListItem::new(true, false, false);
        assert!(!item.on_before_unmount());
        item.on_element_change(true);
        assert!(item.on_before_unmount());
        assert!(!item.on_before_unmount());
    }

    #[test]
    fn non_windowed_rows_ignore_the_windowing_callbacks() {
        let mut item = WindowedListItem::new(false, false, false);
        item.on_unmount(50.0);
        assert!(item.visible);
        assert_eq!(item.shell_height, 0.0);
        assert_eq!(
            item.on_element_change(true),
            ElementAction {
                dispose_previous: false,
                observe: false
            }
        );
        item.on_mount_request(true);
        assert!(!item.on_frozen_change(false));
    }

    #[test]
    fn shell_style_only_while_hidden() {
        assert_eq!(shell_style(true, 72.0), None);
        assert_eq!(
            shell_style(false, 72.0),
            Some(ShellStyle {
                box_sizing: "border-box",
                block_size: Some("72px".to_string())
            })
        );
        assert_eq!(
            shell_style(false, 72.5).and_then(|style| style.block_size),
            Some("72.5px".to_string())
        );
    }

    #[test]
    fn shell_style_falsy_heights_leave_the_size_unset() {
        for height in [0.0, -0.0, f64::NAN] {
            let style = shell_style(false, height).expect("hidden shell");
            assert_eq!(style.box_sizing, "border-box");
            assert_eq!(style.block_size, None);
        }
        // Negative and infinite heights are truthy and interpolate as-is.
        assert_eq!(
            shell_style(false, -5.0).and_then(|style| style.block_size),
            Some("-5px".to_string())
        );
        assert_eq!(
            shell_style(false, f64::INFINITY).and_then(|style| style.block_size),
            Some("Infinitypx".to_string())
        );
        assert_eq!(
            shell_style(false, f64::NEG_INFINITY).and_then(|style| style.block_size),
            Some("-Infinitypx".to_string())
        );
    }

    #[test]
    fn template_constants() {
        assert_eq!(std::hint::black_box(DEFAULT_TAG), "div");
        assert_eq!(std::hint::black_box(SHELL_CLASS), "windowedListShell");
    }
}
