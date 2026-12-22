//! The element that covers the window in fullscreen, ported from
//! `src/renderer/helpers/fullscreenLayer.js`.
//!
//! Android's rotation fullscreen shows the watch layout as a popover in
//! the top layer instead of making it the fullscreen element; the player
//! sets the attribute only while that popover covers the window. The DOM
//! and its listeners stay with the caller: it reads
//! `document.fullscreenElement`, queries [`ROTATION_FULLSCREEN_SELECTOR`],
//! listens for `fullscreenchange` and for `toggle` while it captures
//! (popovers fire toggle without bubbling), and asks here which element
//! overlays must render inside and which events mean it may have changed.

/// The rotation-fullscreen popover, when it covers the window.
pub const ROTATION_FULLSCREEN_SELECTOR: &str = ".videoLayout[popover]";

/// What a `toggle` event's target must match to count as the rotation
/// fullscreen changing.
pub const VIDEO_LAYOUT_SELECTOR: &str = ".videoLayout";

/// A fullscreen dock: docks keep a dark glass in every theme, so menus
/// and sheets they open take the same colors.
pub const FULLSCREEN_DOCK_SELECTOR: &str = ".fullscreenDockTheme";

/// The element that covers the window in fullscreen, which overlays must
/// render inside to show above it: the fullscreen element, or failing
/// that the rotation-fullscreen popover.
pub fn fullscreen_layer<E>(
    fullscreen_element: Option<E>,
    rotation_popover: Option<E>,
) -> Option<E> {
    fullscreen_element.or(rotation_popover)
}

/// An event that may mean the fullscreen layer changed, as the caller
/// classifies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenLayerEvent {
    /// A `fullscreenchange` event.
    FullscreenChange,
    /// A `toggle` event: whether its target is an element, and whether
    /// that element matches [`VIDEO_LAYOUT_SELECTOR`].
    Toggle {
        target_is_element: bool,
        target_matches_video_layout: bool,
    },
}

/// Whether an event calls the layer-change callback.
pub fn is_fullscreen_layer_change(event: FullscreenLayerEvent) -> bool {
    match event {
        FullscreenLayerEvent::FullscreenChange => true,
        FullscreenLayerEvent::Toggle {
            target_is_element,
            target_matches_video_layout,
        } => target_is_element && target_matches_video_layout,
    }
}

/// Whether a fullscreen dock contains an element: the element is an
/// element at all, and its `closest` for [`FULLSCREEN_DOCK_SELECTOR`]
/// found a dock.
pub fn is_in_fullscreen_dock(is_element: bool, has_dock_ancestor: bool) -> bool {
    is_element && has_dock_ancestor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fullscreen_element_wins_over_the_rotation_popover() {
        assert_eq!(
            fullscreen_layer(Some("video"), Some("layout")),
            Some("video")
        );
        assert_eq!(fullscreen_layer(None, Some("layout")), Some("layout"));
        assert_eq!(fullscreen_layer(Some("video"), None), Some("video"));
        assert_eq!(fullscreen_layer::<&str>(None, None), None);
    }

    #[test]
    fn fullscreenchange_always_counts() {
        assert!(is_fullscreen_layer_change(
            FullscreenLayerEvent::FullscreenChange
        ));
    }

    #[test]
    fn only_the_video_layouts_toggle_counts() {
        assert!(is_fullscreen_layer_change(FullscreenLayerEvent::Toggle {
            target_is_element: true,
            target_matches_video_layout: true,
        }));
        assert!(!is_fullscreen_layer_change(FullscreenLayerEvent::Toggle {
            target_is_element: true,
            target_matches_video_layout: false,
        }));
        assert!(!is_fullscreen_layer_change(FullscreenLayerEvent::Toggle {
            target_is_element: false,
            target_matches_video_layout: true,
        }));
    }

    #[test]
    fn only_elements_inside_a_dock_are_in_a_dock() {
        assert!(is_in_fullscreen_dock(true, true));
        assert!(!is_in_fullscreen_dock(true, false));
        assert!(!is_in_fullscreen_dock(false, true));
        assert!(!is_in_fullscreen_dock(false, false));
    }
}
