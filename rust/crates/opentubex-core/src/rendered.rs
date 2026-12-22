//! Port of `src/renderer/helpers/rendered.js`: whether an element is
//! rendered, when engines hide pages that aren't shown with
//! `content-visibility: hidden`, which keeps their style and layout.
//!
//! Caller boundary: the DOM stays with the caller. It evaluates
//! `CSS.supports` once for [`hides_with_content_visibility`], answers
//! the `closest` checks, and runs only the probe
//! [`visibility_probe`] directs it to — in a hidden page it must not
//! call `checkVisibility()`, which would update the hidden page's
//! styles (and crashes Chromium 156, see the source). The tests below
//! mirror `tests/unit/rendered.test.mjs` where the decision is this
//! module's; the windowed-list case there exercises the caller.

/// The `@supports` condition the hiding styles use, which
/// `HIDES_WITH_CONTENT_VISIBILITY` evaluates:
/// `CSS.supports('(content-visibility: hidden) and selector(:has(*))
/// and (not (font: -apple-system-body))')`.
pub const CONTENT_VISIBILITY_SUPPORTS_QUERY: &str =
    "(content-visibility: hidden) and selector(:has(*)) and (not (font: -apple-system-body))";

/// The containers that hide whole pages, such as background tabs, in
/// source order. Keep in sync with TabContent, TabWatchContent, Watch
/// and TwitchChat, as the source notes.
pub const HIDDEN_PAGE_SELECTORS: &[&str] = &[
    ".backgroundTab",
    ".retainedPage:not(.retainedPagePreview)",
    ".tabContent:not(.hasWatchPreview) > .browsingBehindWatch:not(.browsingSettling)",
    ".watchHidden",
    ".watchViewLoadingHidden",
    ".chatViewConcealed",
];

/// [`HIDDEN_PAGE_SELECTORS`] as the one selector list `closest` takes.
pub const HIDDEN_PAGE_SELECTOR: &str = ".backgroundTab, \
    .retainedPage:not(.retainedPagePreview), \
    .tabContent:not(.hasWatchPreview) > .browsingBehindWatch:not(.browsingSettling), \
    .watchHidden, .watchViewLoadingHidden, .chatViewConcealed";

/// The warm swipe neighbor engines without content-visibility hiding
/// keep rendered, and engines with it hide.
pub const PAGE_SWIPE_WARM_SELECTOR: &str = ".pageSwipeWarm";

/// `HIDES_WITH_CONTENT_VISIBILITY`: the `CSS.supports` answer, or
/// false when `CSS` or `supports` is missing (`None` here).
pub fn hides_with_content_visibility(css_supports: Option<bool>) -> bool {
    css_supports.unwrap_or(false)
}

/// `isInHiddenPage`: whether an element is in a page one of the
/// containers above hides. The caller answers both `closest` checks;
/// a warm swipe neighbor counts only when the engine hides with
/// content-visibility.
pub fn is_in_hidden_page(
    hides_with_content_visibility: bool,
    in_hidden_page_container: bool,
    in_page_swipe_warm: bool,
) -> bool {
    in_hidden_page_container || (hides_with_content_visibility && in_page_swipe_warm)
}

/// How the caller settles whether an element is rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityProbe {
    /// In a hidden page under content-visibility hiding: not
    /// rendered, and the caller must not ask for its styles.
    HiddenPage,
    /// Ask `element.checkVisibility(options)`.
    CheckVisibility,
    /// No `checkVisibility` on this engine: rendered when
    /// `element.getClientRects().length > 0`, since such engines hide
    /// background tabs with `display: none`, leaving no boxes.
    ClientRects,
}

/// The probe for an element: hidden-page elements are settled without
/// touching styles, the rest by `checkVisibility` when the engine
/// has it, else by client rects.
pub fn visibility_probe(
    hides_with_content_visibility: bool,
    in_hidden_page_container: bool,
    in_page_swipe_warm: bool,
    has_check_visibility: bool,
) -> VisibilityProbe {
    if hides_with_content_visibility
        && is_in_hidden_page(
            hides_with_content_visibility,
            in_hidden_page_container,
            in_page_swipe_warm,
        )
    {
        VisibilityProbe::HiddenPage
    } else if has_check_visibility {
        VisibilityProbe::CheckVisibility
    } else {
        VisibilityProbe::ClientRects
    }
}

/// `isRendered` from the probe the caller ran: the
/// `checkVisibility(options)` answer for
/// [`VisibilityProbe::CheckVisibility`], the client rect count for
/// [`VisibilityProbe::ClientRects`], and false for a hidden page
/// whatever the caller passes.
pub fn resolve_rendered(
    probe: VisibilityProbe,
    check_visibility: Option<bool>,
    client_rect_count: usize,
) -> bool {
    match probe {
        VisibilityProbe::HiddenPage => false,
        VisibilityProbe::CheckVisibility => check_visibility.unwrap_or(false),
        VisibilityProbe::ClientRects => client_rect_count > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_tab_elements_are_not_rendered_without_asking_styles() {
        // Mirrors tests/unit/rendered.test.mjs: CSS.supports is true,
        // the element is in a background tab, and checkVisibility
        // would throw if reached. Options make no difference.
        let hides = hides_with_content_visibility(Some(true));
        let probe = visibility_probe(hides, true, false, true);
        assert_eq!(probe, VisibilityProbe::HiddenPage);
        assert!(!resolve_rendered(probe, None, 0));
    }

    #[test]
    fn missing_css_supports_means_no_content_visibility_hiding() {
        assert!(!hides_with_content_visibility(None));
        assert!(!hides_with_content_visibility(Some(false)));
        assert!(hides_with_content_visibility(Some(true)));
    }

    #[test]
    fn warm_swipe_neighbors_hide_only_with_content_visibility() {
        assert!(is_in_hidden_page(true, false, true));
        assert!(!is_in_hidden_page(false, false, true));
        assert!(is_in_hidden_page(false, true, false));
        assert!(!is_in_hidden_page(true, false, false));
        // Without the hiding, a warm neighbor is probed normally.
        assert_eq!(
            visibility_probe(false, false, true, true),
            VisibilityProbe::CheckVisibility
        );
        assert_eq!(
            visibility_probe(true, false, true, true),
            VisibilityProbe::HiddenPage
        );
    }

    #[test]
    fn visible_elements_use_check_visibility_or_client_rects() {
        // A hidden-page container without content-visibility hiding is
        // display: none, so the normal probes settle it.
        assert_eq!(
            visibility_probe(false, true, false, true),
            VisibilityProbe::CheckVisibility
        );
        assert!(resolve_rendered(
            VisibilityProbe::CheckVisibility,
            Some(true),
            0
        ));
        assert!(!resolve_rendered(
            VisibilityProbe::CheckVisibility,
            Some(false),
            1
        ));
        assert_eq!(
            visibility_probe(true, false, false, false),
            VisibilityProbe::ClientRects
        );
        assert!(resolve_rendered(VisibilityProbe::ClientRects, None, 1));
        assert!(!resolve_rendered(VisibilityProbe::ClientRects, None, 0));
    }

    #[test]
    fn selectors_match_the_source() {
        assert_eq!(HIDDEN_PAGE_SELECTORS.len(), 6);
        assert_eq!(HIDDEN_PAGE_SELECTORS[0], ".backgroundTab");
        assert!(HIDDEN_PAGE_SELECTOR.starts_with(".backgroundTab, "));
        assert!(HIDDEN_PAGE_SELECTOR.ends_with(".chatViewConcealed"));
        assert_eq!(PAGE_SWIPE_WARM_SELECTOR, ".pageSwipeWarm");
        assert!(CONTENT_VISIBILITY_SUPPORTS_QUERY.contains("content-visibility: hidden"));
    }
}
