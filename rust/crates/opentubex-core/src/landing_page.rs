//! Landing page resolution, ported from `src/constants.js`.
//! The unit tests below mirror `tests/unit/landing-page.test.mjs`.

pub const DEFAULT_LANDING_PAGE: &str = "home";
pub const LEGACY_DEFAULT_LANDING_PAGE: &str = "subscriptions";

/// The `availablePages` argument of the JavaScript original, which accepts
/// a boolean, an array of page names, or `null` (the default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvailablePages<'a> {
    /// `null`, or any non-boolean non-array value: no restriction.
    Unrestricted,
    /// Legacy boolean form: `true` means Home is hidden.
    HomeHidden(bool),
    /// The visible navigation pages, in order.
    Pages(&'a [&'a str]),
}

/// Resolve the configured landing page against the pages actually
/// available, falling back the same way the JavaScript original does.
pub fn resolve_landing_page<'a>(
    landing_page: &'a str,
    available_pages: AvailablePages<'a>,
) -> &'a str {
    match available_pages {
        AvailablePages::HomeHidden(true) if landing_page == DEFAULT_LANDING_PAGE => {
            LEGACY_DEFAULT_LANDING_PAGE
        }
        AvailablePages::Pages(pages) if !pages.contains(&landing_page) => pages
            .first()
            .copied()
            .unwrap_or(LEGACY_DEFAULT_LANDING_PAGE),
        _ => landing_page,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_subscriptions_when_home_is_hidden() {
        assert_eq!(
            resolve_landing_page(DEFAULT_LANDING_PAGE, AvailablePages::HomeHidden(true)),
            LEGACY_DEFAULT_LANDING_PAGE
        );
    }

    #[test]
    fn falls_back_to_the_first_visible_navigation_page() {
        assert_eq!(
            resolve_landing_page("home", AvailablePages::Pages(&["history", "subscriptions"])),
            "history"
        );
    }

    #[test]
    fn keeps_a_usable_fallback_when_navigation_is_empty() {
        assert_eq!(
            resolve_landing_page("home", AvailablePages::Pages(&[])),
            LEGACY_DEFAULT_LANDING_PAGE
        );
    }
}
