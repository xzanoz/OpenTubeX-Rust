//! The stylesheet geometry of `FtChannelAvatar.css`
//! (`src/renderer/components/FtChannelAvatar/FtChannelAvatar.css`),
//! the square channel avatar with its image and icon fallback.
//!
//! Caller boundary: Vue rendering, the avatar image, and the
//! `--tertiary-text-color` theme token stay with the caller.
//! Callers size the avatar through `--ft-channel-avatar-size`,
//! which this file only reads, so it cannot lose to load order.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirk: the fallback's
//! font size equals the avatar size, so a fallback glyph fills
//! the circle, and the deep glyph is pinned to 100% at scale 1.

/// Avatar size fallback when `--ft-channel-avatar-size` is unset:
/// `var(--ft-channel-avatar-size, 24px)`.
pub const DEFAULT_SIZE_PX: f64 = 24.0;

/// The avatar size: the caller's `--ft-channel-avatar-size` when
/// set, the 24px fallback otherwise. Block size, inline size, and
/// the `flex: 0 0` basis all take this one value, so the avatar
/// stays square and never grows or shrinks in a flex row.
pub fn size_px(ft_channel_avatar_size_px: Option<f64>) -> f64 {
    ft_channel_avatar_size_px.unwrap_or(DEFAULT_SIZE_PX)
}

/// Corner radius of the image and the fallback:
/// `border-radius: 50%` of the square box. The image is
/// `object-fit: cover`, centered by `place-items: center`.
pub fn radius_px(ft_channel_avatar_size_px: Option<f64>) -> f64 {
    size_px(ft_channel_avatar_size_px) / 2.0
}

/// The fallback's font size, equal to the avatar size.
pub fn fallback_font_size_px(ft_channel_avatar_size_px: Option<f64>) -> f64 {
    size_px(ft_channel_avatar_size_px)
}

/// The deep fallback glyph's size: `block-size: 100%` and
/// `inline-size: 100%` of the fallback, at `scale: 1`.
pub fn fallback_glyph_px(ft_channel_avatar_size_px: Option<f64>) -> f64 {
    size_px(ft_channel_avatar_size_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_falls_back_without_the_caller_property() {
        assert_eq!(size_px(None), 24.0);
        assert_eq!(size_px(Some(40.0)), 40.0);
    }

    #[test]
    fn avatar_is_a_circle_at_its_box_size() {
        assert_eq!(radius_px(None), 12.0);
        assert_eq!(radius_px(Some(40.0)), 20.0);
    }

    #[test]
    fn fallback_glyph_fills_the_circle() {
        assert_eq!(fallback_font_size_px(None), 24.0);
        assert_eq!(fallback_font_size_px(Some(36.0)), 36.0);
        assert_eq!(fallback_glyph_px(None), 24.0);
        assert_eq!(fallback_glyph_px(Some(36.0)), 36.0);
    }
}
