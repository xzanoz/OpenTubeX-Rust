//! The stylesheet geometry of `FtCreatePlaylistPrompt.css`
//! (`src/renderer/components/FtCreatePlaylistPrompt/FtCreatePlaylistPrompt.css`):
//! how wide the playlist-name input in the create-playlist prompt
//! gets.
//!
//! Caller boundary: the prompt's Vue rendering, focus handling,
//! and the input component's own styling stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules.

/// The widest the input gets on a wide viewport:
/// `inline-size: min(600px, calc(100vi - 100px))`.
pub const PLAYLIST_NAME_INPUT_MAX_INLINE_PX: f64 = 600.0;
/// Inline space the wide-viewport rule leaves around the input:
/// the `100px` subtracted from `100vi`.
pub const PLAYLIST_NAME_INPUT_VIEWPORT_INSET_PX: f64 = 100.0;
/// At or below this viewport width the input fills its container
/// instead: `@media only screen and (width <= 680px)`.
pub const PLAYLIST_NAME_INPUT_FULL_WIDTH_MAX_VIEWPORT_PX: f64 = 680.0;

/// The input's inline size for a viewport and container width.
/// Wide viewports take the smaller of 600px and the viewport
/// minus 100px; narrow ones (`width <= 680px`) take the whole
/// container. Either way `max-inline-size: 100%` caps the result
/// at the container.
pub fn playlist_name_input_inline_px(viewport_inline_px: f64, container_inline_px: f64) -> f64 {
    let inline_px = if viewport_inline_px <= PLAYLIST_NAME_INPUT_FULL_WIDTH_MAX_VIEWPORT_PX {
        container_inline_px
    } else {
        PLAYLIST_NAME_INPUT_MAX_INLINE_PX
            .min(viewport_inline_px - PLAYLIST_NAME_INPUT_VIEWPORT_INSET_PX)
    };
    inline_px.min(container_inline_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_viewport_caps_at_600px() {
        assert_eq!(playlist_name_input_inline_px(1280.0, 1280.0), 600.0);
        assert_eq!(playlist_name_input_inline_px(700.0, 700.0), 600.0);
    }

    #[test]
    fn just_above_the_breakpoint_the_viewport_inset_binds() {
        // 681px viewport: min(600px, 581px); 699px: min(600px, 599px).
        assert_eq!(playlist_name_input_inline_px(681.0, 681.0), 581.0);
        assert_eq!(playlist_name_input_inline_px(699.0, 699.0), 599.0);
    }

    #[test]
    fn at_and_below_the_breakpoint_the_input_fills_its_container() {
        assert_eq!(playlist_name_input_inline_px(680.0, 680.0), 680.0);
        assert_eq!(playlist_name_input_inline_px(680.0, 320.0), 320.0);
        assert_eq!(playlist_name_input_inline_px(360.0, 328.0), 328.0);
    }

    #[test]
    fn max_inline_size_caps_a_narrow_container_on_wide_viewports() {
        assert_eq!(playlist_name_input_inline_px(1280.0, 480.0), 480.0);
        assert_eq!(playlist_name_input_inline_px(690.0, 500.0), 500.0);
    }
}
