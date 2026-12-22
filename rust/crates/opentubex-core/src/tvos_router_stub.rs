//! The inert router of the tvOS build
//! (`src/tvos/stubs/router.js`), which shared helpers import to
//! navigate; the tvOS app navigates natively, so the core never
//! routes.
//!
//! Caller boundary: the router object shape the helpers import,
//! and native tvOS navigation, stay with the caller. There is no
//! JavaScript unit test for this stub, so the tests below follow
//! its rules. Preserved quirk: `resolve` spreads the target
//! object after computing `href`, so an `href` on the target
//! itself wins over the one derived from its `path`.

/// The path of the one current route the stub reports.
pub const CURRENT_PATH: &str = "/";

/// A navigation target as `resolve` receives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteTarget<'a> {
    /// A string target is its own href.
    Path(&'a str),
    /// An object target: `href` is derived from `path`, then the
    /// object is spread over the result.
    Object {
        path: Option<&'a str>,
        href: Option<&'a str>,
    },
    /// Anything else (null, undefined) resolves to the root.
    Missing,
}

/// The `href` a resolved target carries.
pub fn resolve_href(target: RouteTarget) -> &str {
    match target {
        RouteTarget::Path(path) => path,
        // The spread comes last, so the target's own href wins.
        RouteTarget::Object {
            href: Some(href), ..
        } => href,
        RouteTarget::Object {
            path: Some(path), ..
        } => path,
        RouteTarget::Object { .. } | RouteTarget::Missing => CURRENT_PATH,
    }
}

/// The stub knows no routes, whatever the name.
pub fn has_route(_name: &str) -> bool {
    false
}

/// How many routes the stub lists: none, for the router and for
/// the exported `routes` alike.
pub fn route_count() -> usize {
    0
}

/// Resolving a route component yields nothing to render.
pub fn resolve_route_component() -> Option<()> {
    None
}

/// Whether a navigation call (`push`, `replace`, `back`,
/// `forward`, `go`, the preload helpers) does anything: it does
/// not, and the async ones still resolve.
pub fn navigation_has_effect() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_targets_are_their_own_href() {
        assert_eq!(resolve_href(RouteTarget::Path("/watch")), "/watch");
    }

    #[test]
    fn object_targets_derive_href_from_path() {
        let target = RouteTarget::Object {
            path: Some("/settings"),
            href: None,
        };
        assert_eq!(resolve_href(target), "/settings");
    }

    #[test]
    fn a_targets_own_href_wins_over_its_path() {
        let target = RouteTarget::Object {
            path: Some("/settings"),
            href: Some("/custom"),
        };
        assert_eq!(resolve_href(target), "/custom");
    }

    #[test]
    fn empty_and_missing_targets_resolve_to_the_root() {
        let empty = RouteTarget::Object {
            path: None,
            href: None,
        };
        assert_eq!(resolve_href(empty), "/");
        assert_eq!(resolve_href(RouteTarget::Missing), "/");
    }

    #[test]
    fn the_stub_has_no_routes_or_navigation() {
        assert!(!has_route("watch"));
        assert_eq!(route_count(), 0);
        assert_eq!(resolve_route_component(), None);
        assert!(!navigation_has_effect());
    }
}
