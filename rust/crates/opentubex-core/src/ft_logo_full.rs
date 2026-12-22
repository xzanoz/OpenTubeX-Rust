//! Port of `src/renderer/components/FtLogoFull/FtLogoFull.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the `<svg>` and its path data stays with
//! the caller, as do the scoped styles in `FtLogoFull.css` (the
//! `--logo-*-color` variables behind the path classes). This module
//! keeps the `iconOnly` prop and every decision it drives. There is no
//! JS unit test for this component; the tests below follow the source.

/// The `iconOnly` prop default: the full logo, mark plus name.
pub const DEFAULT_ICON_ONLY: bool = false;

/// The `version` attribute of the `<svg>`.
pub const SVG_VERSION: &str = "1.1";

/// The `xmlns` attribute of the `<svg>`.
pub const SVG_XMLNS: &str = "http://www.w3.org/2000/svg";

/// Transform of the group holding the mark's paths.
pub const MARK_TRANSFORM: &str = "translate(0,11.882) scale(0.298)";

/// Transform of the group holding the name's path.
pub const WORDMARK_TRANSFORM: &str =
    "translate(236.235,73) scale(0.262) translate(-12.012,-78.809)";

/// Class of the mark's five paths.
pub const PRIMARY_COLOR_CLASS: &str = "primary-color";

/// Class of the name's single path.
pub const SECONDARY_COLOR_CLASS: &str = "secondary-color";

/// How many paths draw the mark.
pub const MARK_PATH_COUNT: usize = 5;

/// How many paths draw the name.
pub const WORDMARK_PATH_COUNT: usize = 1;

/// The `viewBox`: cropped to the mark when `icon_only`, wide enough for
/// the name otherwise.
pub fn view_box(icon_only: bool) -> &'static str {
    if icon_only {
        "0 43.9 197 132"
    } else {
        "0 43.9 673.262 132"
    }
}

/// Whether the name group renders (`v-if="!iconOnly"`).
pub fn shows_wordmark(icon_only: bool) -> bool {
    !icon_only
}

/// The path classes in paint order: the mark first, then the name when
/// it is shown.
pub fn path_classes(icon_only: bool) -> Vec<&'static str> {
    let mut classes = vec![PRIMARY_COLOR_CLASS; MARK_PATH_COUNT];
    if shows_wordmark(icon_only) {
        classes.extend(vec![SECONDARY_COLOR_CLASS; WORDMARK_PATH_COUNT]);
    }
    classes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shows_the_full_logo() {
        assert_eq!(view_box(DEFAULT_ICON_ONLY), "0 43.9 673.262 132");
        assert!(shows_wordmark(DEFAULT_ICON_ONLY));
    }

    #[test]
    fn icon_only_crops_the_view_box_to_the_mark() {
        assert_eq!(view_box(true), "0 43.9 197 132");
        assert!(!shows_wordmark(true));
        // Both crops share the same vertical band.
        assert!(view_box(true).starts_with("0 43.9 "));
        assert!(view_box(false).ends_with(" 132"));
    }

    #[test]
    fn path_classes_follow_the_wordmark() {
        assert_eq!(
            path_classes(false),
            vec![
                "primary-color",
                "primary-color",
                "primary-color",
                "primary-color",
                "primary-color",
                "secondary-color",
            ]
        );
        assert_eq!(path_classes(true).len(), MARK_PATH_COUNT);
        assert!(path_classes(true)
            .iter()
            .all(|class| *class == PRIMARY_COLOR_CLASS));
    }

    #[test]
    fn svg_attributes_and_transforms_match_the_source() {
        assert_eq!(SVG_VERSION, "1.1");
        assert_eq!(SVG_XMLNS, "http://www.w3.org/2000/svg");
        assert_eq!(MARK_TRANSFORM, "translate(0,11.882) scale(0.298)");
        assert_eq!(
            WORDMARK_TRANSFORM,
            "translate(236.235,73) scale(0.262) translate(-12.012,-78.809)"
        );
    }
}
