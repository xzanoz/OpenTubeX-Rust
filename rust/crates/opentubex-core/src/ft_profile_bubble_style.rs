//! The stylesheet geometry of `FtProfileBubble.css`
//! (`src/renderer/components/FtProfileBubble/FtProfileBubble.css`).
//!
//! Caller boundary: Vue rendering, the profile data, hover/active
//! state, and theme tokens stay with the caller. No JavaScript unit
//! test covers this stylesheet, so the tests follow its rules.

/// `.bubblePadding` inline size in px.
pub const BUBBLE_PADDING_INLINE_PX: f64 = 100.0;
/// `.bubblePadding` block size in px.
pub const BUBBLE_PADDING_BLOCK_PX: f64 = 115.0;
/// `.bubblePadding` block padding: start/end in px.
pub const BUBBLE_PADDING_BLOCK_START_PX: f64 = 10.0;
/// `.bubblePadding` block padding end in px.
pub const BUBBLE_PADDING_BLOCK_END_PX: f64 = 30.0;
/// `.bubblePadding` inline padding on each side in px.
pub const BUBBLE_PADDING_INLINE_PX_EACH: f64 = 10.0;
/// Hover background: `--side-nav-hover-color` mixed at this percent.
pub const BUBBLE_HOVER_MIX_PERCENT: f64 = 30.0;
/// `.bubble` diameter in px (square, `border-radius: 50%`).
pub const BUBBLE_DIAMETER_PX: f64 = 70.0;
/// `.bubble` block margins: start/end in px.
pub const BUBBLE_MARGIN_BLOCK_START_PX: f64 = 20.0;
/// `.bubble` block margin end in px.
pub const BUBBLE_MARGIN_BLOCK_END_PX: f64 = 5.0;
/// `.bubble` fallback glyph font size in px, half the diameter.
pub const BUBBLE_FONT_SIZE_PX: f64 = 35.0;
/// `.separateProfileIcon` inline-start margin in px.
pub const SEPARATE_ICON_MARGIN_INLINE_START_PX: f64 = 4.0;
/// `.separateProfileIcon` font size in em.
pub const SEPARATE_ICON_FONT_EM: f64 = 0.85;
/// `.profileName` font size in px.
pub const PROFILE_NAME_FONT_PX: f64 = 14.0;
/// `.profileName` line height in em.
pub const PROFILE_NAME_LINE_HEIGHT_EM: f64 = 1.5;
/// `.profileNameText` line clamp.
pub const PROFILE_NAME_LINE_CLAMP: u32 = 2;

/// Inline offset of the centered `.bubble` (`margin-inline: auto`)
/// inside the padded content box.
pub fn bubble_inline_start_px() -> f64 {
    BUBBLE_PADDING_INLINE_PX_EACH + (BUBBLE_PADDING_INLINE_PX - BUBBLE_DIAMETER_PX) / 2.0
}

/// Block extent of bubble plus its margins inside the padding box.
pub fn bubble_block_extent_px() -> f64 {
    BUBBLE_MARGIN_BLOCK_START_PX + BUBBLE_DIAMETER_PX + BUBBLE_MARGIN_BLOCK_END_PX
}

/// Clamped profile-name block size: at most the clamped lines.
pub fn profile_name_block_px(lines: u32) -> f64 {
    f64::from(lines.min(PROFILE_NAME_LINE_CLAMP))
        * PROFILE_NAME_FONT_PX
        * PROFILE_NAME_LINE_HEIGHT_EM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_centers_in_the_padded_box() {
        assert_eq!(bubble_inline_start_px(), 25.0);
        assert_eq!(bubble_block_extent_px(), 95.0);
        assert_eq!(BUBBLE_FONT_SIZE_PX * 2.0, BUBBLE_DIAMETER_PX);
    }

    #[test]
    fn profile_name_clamps_to_two_lines() {
        assert_eq!(profile_name_block_px(0), 0.0);
        assert_eq!(profile_name_block_px(1), 21.0);
        assert_eq!(profile_name_block_px(5), 42.0);
    }
}
