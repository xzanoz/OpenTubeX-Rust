//! The stylesheet geometry of `BufferSettings.css`
//! (`src/renderer/components/Settings/Playback/BufferSettings.css`):
//! the centered description paragraph in the playback buffer
//! settings.
//!
//! Caller boundary: Vue rendering, the description text, and the
//! theme custom property `--secondary-text-color` stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its single rule. Preserved quirk:
//! the color references the theme token with no fallback, so when
//! the theme leaves it unset the paragraph inherits its color
//! instead of taking a stylesheet default.

/// Theme token the description color comes from:
/// `color: var(--secondary-text-color)`, with no fallback.
pub const BUFFER_DESCRIPTION_COLOR_TOKEN: &str = "--secondary-text-color";
/// The description's text alignment: `text-align: center`.
pub const BUFFER_DESCRIPTION_TEXT_ALIGN: &str = "center";

/// The description's color: the theme token's value when the
/// theme sets it, `None` (inherit) when it does not, since the
/// `var()` carries no fallback.
pub fn buffer_description_color(secondary_text_color: Option<&str>) -> Option<&str> {
    secondary_text_color
}

/// The inline offset of a centered line of text inside its
/// container: half the leftover space on each side. A line wider
/// than its container overflows equally on both sides, so the
/// offset goes negative.
pub fn buffer_description_line_start_px(container_inline_px: f64, line_inline_px: f64) -> f64 {
    (container_inline_px - line_inline_px) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_is_the_theme_token_or_inherited() {
        assert_eq!(BUFFER_DESCRIPTION_COLOR_TOKEN, "--secondary-text-color");
        assert_eq!(buffer_description_color(Some("#606060")), Some("#606060"));
        assert_eq!(buffer_description_color(None), None);
    }

    #[test]
    fn centered_line_splits_the_leftover_space() {
        assert_eq!(BUFFER_DESCRIPTION_TEXT_ALIGN, "center");
        assert_eq!(buffer_description_line_start_px(400.0, 200.0), 100.0);
        assert_eq!(buffer_description_line_start_px(400.0, 400.0), 0.0);
        // Wider than the container: overflow on both sides.
        assert_eq!(buffer_description_line_start_px(400.0, 500.0), -50.0);
    }
}
