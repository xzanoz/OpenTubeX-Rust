//! The stylesheet geometry of `accountSettings.css`
//! (`src/renderer/components/Settings/Accounts/accountSettings.css`),
//! the profile picker of the services the app signs in to: the
//! centered profile list, its options, avatars, and name/handle
//! column.
//!
//! Caller boundary: Vue rendering, the account data, selection
//! state, and the theme custom properties (`--shape-corner-medium`,
//! `--secondary-text-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the list's maximum inline
//! size is written `calc(480px + 40px)` because the section pads it
//! by 20px on each side, so the options themselves cap at 480px,
//! and the avatar's font size equals its box size so a fallback
//! glyph fills the circle.

/// Gap between profile options in the list.
pub const PROFILE_LIST_GAP_PX: f64 = 4.0;
/// Block margin around the list, in rem (`margin-block: 1rem`).
pub const PROFILE_LIST_MARGIN_BLOCK_REM: f64 = 1.0;
/// The section's inline padding on each side, which the list's
/// maximum inline size adds back.
pub const SECTION_PADDING_INLINE_PX: f64 = 20.0;
/// The widest the options themselves get, so a selected channel's
/// check stays close to its name.
pub const PROFILE_OPTION_MAX_INLINE_PX: f64 = 480.0;

/// Gap between an option's avatar, names, and check.
pub const OPTION_GAP_PX: f64 = 12.0;
/// Option padding, block and inline. The option is border-box at
/// `inline-size: 100%` with no border.
pub const OPTION_PADDING_BLOCK_PX: f64 = 8.0;
pub const OPTION_PADDING_INLINE_PX: f64 = 12.0;
/// Option corner radius fallback when `--shape-corner-medium` is
/// unset: `var(--shape-corner-medium, 12px)`.
pub const OPTION_RADIUS_FALLBACK_PX: f64 = 12.0;

/// Avatar box size, square, `flex: none`, `object-fit: cover`.
pub const AVATAR_PX: f64 = 40.0;
/// The profile name's font weight; the handle takes the secondary
/// text color at the inherited weight.
pub const NAME_FONT_WEIGHT: u32 = 600;

/// The list's maximum inline size: `calc(480px + 40px)`, the option
/// cap plus the section's padding on both sides.
pub fn profile_list_max_inline_px() -> f64 {
    PROFILE_OPTION_MAX_INLINE_PX + 2.0 * SECTION_PADDING_INLINE_PX
}

/// The list's inline size inside a container: it fills the
/// container up to its maximum.
pub fn profile_list_inline_px(container_inline_px: f64) -> f64 {
    profile_list_max_inline_px().min(container_inline_px)
}

/// The option's content inline size at a given option width:
/// border-box, so both inline paddings come off the width.
pub fn option_content_inline_px(option_inline_px: f64) -> f64 {
    option_inline_px - 2.0 * OPTION_PADDING_INLINE_PX
}

/// The inline size left for the name/handle column: the content
/// minus the fixed avatar and one gap. The column is `flex: 1`
/// with `min-inline-size: 0`, so it shrinks below its content and
/// both lines wrap anywhere instead of pushing the check out.
pub fn names_inline_px(option_inline_px: f64) -> f64 {
    option_content_inline_px(option_inline_px) - AVATAR_PX - OPTION_GAP_PX
}

/// The avatar's corner radius: `border-radius: 50%` of its box.
pub fn avatar_radius_px() -> f64 {
    AVATAR_PX / 2.0
}

/// The option's corner radius: `--shape-corner-medium` when the
/// theme sets it, the 12px fallback otherwise.
pub fn option_radius_px(shape_corner_medium_px: Option<f64>) -> f64 {
    shape_corner_medium_px.unwrap_or(OPTION_RADIUS_FALLBACK_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_caps_at_option_width_plus_section_padding() {
        assert_eq!(profile_list_max_inline_px(), 520.0);
        assert_eq!(profile_list_inline_px(900.0), 520.0);
        assert_eq!(profile_list_inline_px(360.0), 360.0);
    }

    #[test]
    fn option_content_loses_both_inline_paddings() {
        assert_eq!(option_content_inline_px(480.0), 456.0);
        assert_eq!(option_content_inline_px(320.0), 296.0);
    }

    #[test]
    fn names_column_takes_what_avatar_and_gap_leave() {
        assert_eq!(names_inline_px(480.0), 404.0);
        assert_eq!(names_inline_px(320.0), 244.0);
    }

    #[test]
    fn avatar_is_a_circle_at_its_box_size() {
        assert_eq!(avatar_radius_px(), 20.0);
    }

    #[test]
    fn option_radius_falls_back_without_the_theme_token() {
        assert_eq!(option_radius_px(None), 12.0);
        assert_eq!(option_radius_px(Some(16.0)), 16.0);
    }
}
