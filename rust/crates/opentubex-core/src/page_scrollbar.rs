//! Port of `src/renderer/helpers/pageScrollbar.js`: which page
//! scrollbar a platform gets, when the native one hides, and
//! where it starts.
//!
//! Caller boundary: the DOM stays with the caller. It creates the
//! overlay scrollbar on the body or removes
//! [`OVERLAY_SCROLLBARS_INITIALIZE_ATTRIBUTE`] from the document
//! element, reads the classes and fullscreen state below from the
//! document, observes them with a `MutationObserver` and
//! `fullscreenchange`, and disconnects on cleanup. For the start
//! offset it appends the probe element, observes it with a
//! `ResizeObserver` and the visual viewport, and removes it on
//! cleanup. No JS unit test covers this module directly, so the
//! tests below follow the branches of the source.

/// The attribute the native-scrollbar path removes from the
/// document element.
pub const OVERLAY_SCROLLBARS_INITIALIZE_ATTRIBUTE: &str = "data-overlayscrollbars-initialize";

/// The probe element's class, which resolves
/// `--page-scrollbar-block-start`.
pub const PAGE_SCROLLBAR_START_PROBE_CLASS: &str = "pageScrollbarStartProbe";

/// What `initializePageScrollbar` decides: Capacitor uses
/// Android's native page scrollbar, while desktop and web draw
/// the themed overlay scrollbar. Nested scroll containers are
/// handled separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageScrollbar {
    /// Remove the initialize attribute and create nothing; the
    /// source returns `null`.
    Native,
    /// Create the overlay scrollbar on the body and return it.
    Overlay,
}

pub fn initialize_page_scrollbar(use_native_page_scrollbar: bool) -> PageScrollbar {
    if use_native_page_scrollbar {
        PageScrollbar::Native
    } else {
        PageScrollbar::Overlay
    }
}

/// The document state `observePageScrollbarVisibility` reads:
/// fullscreen, and the classes on the document element and body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageScrollbarVisibilityInputs {
    /// `document.fullscreenElement !== null`.
    pub fullscreen: bool,
    /// `appTvLayout` on the document element: the TV layout's
    /// pages scroll along with the remote's focus.
    pub tv_layout: bool,
    /// `playerFullWindow` on the body.
    pub player_full_window: bool,
    /// `appSettingsMaximized` on the document element: maximized
    /// settings draw their own nested scrollbar.
    pub settings_maximized: bool,
    /// `appScrollLocked` on the document element: a sheet or
    /// dialog locks the page, whose root still scrolls when its
    /// content shrinks.
    pub scroll_locked: bool,
}

/// Whether Android's native page scrollbar, which CSS cannot
/// hide, stays hidden for this document state.
pub fn page_scrollbar_hidden(inputs: PageScrollbarVisibilityInputs) -> bool {
    inputs.fullscreen
        || inputs.tv_layout
        || inputs.player_full_window
        || inputs.settings_maximized
        || inputs.scroll_locked
}

/// `observePageScrollbarVisibility`'s change tracking: the
/// caller feeds each observed state in and applies the returned
/// visibility when it is `Some`, as the source only calls
/// `setHidden` on a change. The first update always reports.
#[derive(Debug, Clone, Copy, Default)]
pub struct PageScrollbarVisibility {
    previous_hidden: Option<bool>,
}

impl PageScrollbarVisibility {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, inputs: PageScrollbarVisibilityInputs) -> Option<bool> {
        let hidden = page_scrollbar_hidden(inputs);
        if self.previous_hidden == Some(hidden) {
            return None;
        }
        self.previous_hidden = Some(hidden);
        Some(hidden)
    }
}

/// `observePageScrollbarStart`'s report: where the page scrollbar
/// starts, below the header and a pinned Watch page player, in
/// CSS pixels from the top of the page. The probe resolves
/// `--page-scrollbar-block-start`, so its height already follows
/// every change to it; the caller reports each observed height.
pub fn page_scrollbar_block_start(probe_height: f64) -> f64 {
    probe_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_platforms_skip_the_overlay_scrollbar() {
        assert_eq!(initialize_page_scrollbar(true), PageScrollbar::Native);
        assert_eq!(initialize_page_scrollbar(false), PageScrollbar::Overlay);
    }

    #[test]
    fn scrollbar_hides_for_each_document_state() {
        let visible = PageScrollbarVisibilityInputs::default();
        assert!(!page_scrollbar_hidden(visible));
        for inputs in [
            PageScrollbarVisibilityInputs {
                fullscreen: true,
                ..visible
            },
            PageScrollbarVisibilityInputs {
                tv_layout: true,
                ..visible
            },
            PageScrollbarVisibilityInputs {
                player_full_window: true,
                ..visible
            },
            PageScrollbarVisibilityInputs {
                settings_maximized: true,
                ..visible
            },
            PageScrollbarVisibilityInputs {
                scroll_locked: true,
                ..visible
            },
        ] {
            assert!(page_scrollbar_hidden(inputs), "{inputs:?}");
        }
    }

    #[test]
    fn visibility_reports_only_changes() {
        let visible = PageScrollbarVisibilityInputs::default();
        let hidden = PageScrollbarVisibilityInputs {
            scroll_locked: true,
            ..visible
        };
        let mut visibility = PageScrollbarVisibility::new();
        // The initial update always reports.
        assert_eq!(visibility.update(visible), Some(false));
        assert_eq!(visibility.update(visible), None);
        assert_eq!(visibility.update(hidden), Some(true));
        assert_eq!(visibility.update(hidden), None);
        assert_eq!(visibility.update(visible), Some(false));
    }

    #[test]
    fn block_start_is_the_probe_height() {
        assert_eq!(page_scrollbar_block_start(56.0), 56.0);
        assert_eq!(page_scrollbar_block_start(0.0), 0.0);
    }
}
