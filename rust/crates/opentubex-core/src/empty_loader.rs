//! Port of `src/tvos/stubs/empty-loader.js`: the tvOS bundler loader that
//! drops stylesheets imported by shared modules, because the tvOS core has
//! no DOM.
//!
//! Caller boundary: wiring this into a bundler (the rspack rule matching
//! `.css`/`.scss` in `_scripts/rspack/tvos.config.js`) stays with the
//! caller; this module only decides the replacement module source. There
//! is no JavaScript unit test for this module; the tests below come from
//! the source branches.

/// The replacement module source the loader returns for every stylesheet.
pub const EMPTY_MODULE_SOURCE: &str = "export default {}";

/// The loader itself: whatever stylesheet source goes in, the empty
/// module comes out. The JavaScript function ignores its argument (and
/// the loader context) entirely.
pub fn empty_loader(_stylesheet_source: &str) -> &'static str {
    EMPTY_MODULE_SOURCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_any_stylesheet() {
        assert_eq!(
            empty_loader(".ft-flex-box { display: flex; }"),
            "export default {}"
        );
        assert_eq!(empty_loader(""), "export default {}");
    }
}
