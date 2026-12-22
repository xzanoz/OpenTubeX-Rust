//! The stylesheet geometry of `TwitchChatComposer.css`
//! (`src/renderer/views/ExternalMedia/TwitchChatComposer.css`),
//! the Twitch chat message composer.
//!
//! Caller boundary: Vue rendering, the editor content and
//! emote nodes, sending, and the theme custom properties
//! (`--form-control-height`, `--shape-corner-extra-large`,
//! `--shape-corner-medium`, `--search-bar-color`,
//! `--input-border-color`, `--primary-color`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--side-nav-hover-color` and friends, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the box grows for
//! four extra lines then scrolls, the emote name stays in the
//! text at zero font size so copying keeps it without taking
//! space, and the send button is half opaque until enabled.

/// Composer line height, also the emote image height.
pub const LINE_HEIGHT_PX: f64 = 24.0;
/// Extra lines the box grows by before scrolling.
pub const GROWTH_LINES: f64 = 4.0;
/// Editor inline padding, start and end. The end is small
/// because the send button sits there.
pub const EDITOR_PADDING_INLINE_START_PX: f64 = 16.0;
pub const EDITOR_PADDING_INLINE_END_PX: f64 = 3.0;
/// Editor and placeholder font size.
pub const FONT_PX: f64 = 16.0;
/// Resting inset ring width, and the focused ring width.
pub const RING_PX: f64 = 1.0;
pub const FOCUS_RING_PX: f64 = 2.0;
/// Forced-colors focus outline width and its negative offset.
pub const FORCED_COLORS_OUTLINE_PX: f64 = 3.0;
pub const FORCED_COLORS_OUTLINE_OFFSET_PX: f64 = -3.0;
/// Primary-text share mixed into the hover background.
pub const HOVER_MIX: f64 = 0.08;
/// Opacity of the editor and placeholder while disabled.
pub const DISABLED_OPACITY: f64 = 0.38;
/// Send button size, square and round.
pub const SEND_SIZE_PX: f64 = 36.0;
/// Send button end margin.
pub const SEND_MARGIN_INLINE_END_PX: f64 = 3.0;
/// Send button opacity before it is enabled.
pub const SEND_DISABLED_OPACITY: f64 = 0.5;

/// Scroller maximum block size: the form control height plus
/// four lines of growth.
pub fn scroller_max_block_px(form_control_height_px: f64) -> f64 {
    form_control_height_px + GROWTH_LINES * LINE_HEIGHT_PX
}

/// Editor block padding: half the slack between the form
/// control height and one line, so one line centers.
pub fn editor_padding_block_px(form_control_height_px: f64) -> f64 {
    (form_control_height_px - LINE_HEIGHT_PX) / 2.0
}

/// Inset ring width: thicker and primary colored while the
/// editor is focused.
pub fn ring_px(editor_focused: bool) -> f64 {
    if editor_focused {
        FOCUS_RING_PX
    } else {
        RING_PX
    }
}

/// Primary-text share in the composer background: only on
/// hover while not disabled. Focus does not change it.
pub fn background_hover_mix(hover: bool, disabled: bool) -> Option<f64> {
    if hover && !disabled {
        Some(HOVER_MIX)
    } else {
        None
    }
}

/// Editor and placeholder opacity while disabled.
pub fn editor_opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

/// Send button opacity and cursor by state. The enabled class
/// and the disabled attribute are separate in the stylesheet:
/// opacity follows the class, the cursor follows both.
pub fn send_opacity(enabled_class: bool) -> f64 {
    if enabled_class {
        1.0
    } else {
        SEND_DISABLED_OPACITY
    }
}

pub fn send_cursor(enabled_class: bool, disabled_attr: bool) -> Option<&'static str> {
    if disabled_attr {
        Some("not-allowed")
    } else if enabled_class {
        Some("pointer")
    } else {
        None
    }
}

/// Send button radius token: round, medium corner while
/// pressed and enabled.
pub fn send_radius_token(enabled_class: bool, active: bool) -> &'static str {
    if enabled_class && active {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_grows_four_lines_then_scrolls() {
        assert_eq!(scroller_max_block_px(48.0), 144.0);
        assert_eq!(editor_padding_block_px(48.0), 12.0);
        assert_eq!(editor_padding_block_px(24.0), 0.0);
    }

    #[test]
    fn focus_thickens_the_ring() {
        assert_eq!(ring_px(false), 1.0);
        assert_eq!(ring_px(true), 2.0);
    }

    #[test]
    fn hover_mix_needs_an_enabled_composer() {
        assert_eq!(background_hover_mix(true, false), Some(0.08));
        assert_eq!(background_hover_mix(true, true), None);
        assert_eq!(background_hover_mix(false, false), None);
    }

    #[test]
    fn disabled_editor_dims() {
        assert_eq!(editor_opacity(true), 0.38);
        assert_eq!(editor_opacity(false), 1.0);
    }

    #[test]
    fn send_opacity_and_cursor_track_separate_states() {
        assert_eq!(send_opacity(true), 1.0);
        assert_eq!(send_opacity(false), 0.5);
        assert_eq!(send_cursor(true, false), Some("pointer"));
        assert_eq!(send_cursor(false, false), None);
        assert_eq!(send_cursor(true, true), Some("not-allowed"));
        assert_eq!(send_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(send_radius_token(false, true), "50%");
    }
}
