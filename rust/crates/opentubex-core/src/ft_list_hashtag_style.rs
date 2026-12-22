//! The stylesheet geometry of `FtListHashtag.scss`
//! (`src/renderer/components/FtListHashtag/FtListHashtag.scss`):
//! the oversized hashtag glyph that stands in for a channel
//! thumbnail in hashtag list items.
//!
//! Caller boundary: the shared list-item rules pulled in by
//! `@use '../../scss-partials/ft-list-item'`, the Vue rendering,
//! and the theme custom property (`--primary-text-color`) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirk: the color names the custom property with no fallback,
//! so an unset property leaves the glyph at the inherited color
//! rather than a default of its own.

/// Font size of the hashtag glyph (`.hashtagImage`); the icon is
/// text, so this is also the glyph's box height.
pub const HASHTAG_IMAGE_FONT_SIZE_PX: f64 = 150.0;

/// The theme custom property the glyph's color reads, with no
/// fallback in the source: `color: var(--primary-text-color)`.
pub const HASHTAG_IMAGE_COLOR_PROPERTY: &str = "--primary-text-color";

/// The glyph's color: the theme's primary text color when the
/// property is set, the inherited color when it is not (a
/// `var()` with no fallback and no value makes the declaration
/// invalid at computed-value time, and `color` then inherits).
pub fn hashtag_image_color<'a>(
    primary_text_color: Option<&'a str>,
    inherited_color: &'a str,
) -> &'a str {
    primary_text_color.unwrap_or(inherited_color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_is_150px() {
        assert_eq!(HASHTAG_IMAGE_FONT_SIZE_PX, 150.0);
    }

    #[test]
    fn glyph_takes_the_primary_text_color() {
        assert_eq!(HASHTAG_IMAGE_COLOR_PROPERTY, "--primary-text-color");
        assert_eq!(
            hashtag_image_color(Some("rgb(238, 238, 238)"), "rgb(0, 0, 0)"),
            "rgb(238, 238, 238)"
        );
    }

    #[test]
    fn unset_property_inherits_instead_of_a_fallback() {
        assert_eq!(
            hashtag_image_color(None, "rgb(33, 33, 33)"),
            "rgb(33, 33, 33)"
        );
    }
}
