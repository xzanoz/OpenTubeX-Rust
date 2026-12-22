//! The stylesheet geometry of `FtStatusMessage.css`
//! (`src/renderer/components/FtStatusMessage/FtStatusMessage.css`),
//! the empty, error, and unsupported-content message with its
//! cookie-shaped icon container.
//!
//! Caller boundary: Vue rendering, the message text and actions,
//! and the theme custom properties (`--destructive-color`,
//! `--error-text-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--card-bg-color`,
//! `--shape-cookie-9`, `--shape-corner-large`, `--ui-density`,
//! the `--motion-*` tokens, and the optional
//! `--status-message-card-fill` override) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: only the
//! text rises on entry while the message fades (rising whole
//! would flash a surrounding scroller's scrollbar), the card
//! form replaces the card's own padding, and a long message
//! drops to body size even inside the compact and small
//! variants, because its rule comes last at equal specificity.

/// Which size the message is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusVariant {
    Normal,
    Compact,
    Small,
}

/// Which tone colors the shape container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Error,
    Neutral,
}

/// Shape container size (`--status-message-shape-size`) and
/// block padding (`--status-message-padding-block`) by variant:
/// 96px/40px normal, 48px compact (12px padding all round),
/// 64px/28px small. At widths of 680px or less a non-compact
/// message takes 64px/20px.
pub const SHAPE_PX: f64 = 96.0;
pub const COMPACT_SHAPE_PX: f64 = 48.0;
pub const SMALL_SHAPE_PX: f64 = 64.0;
pub const PADDING_BLOCK_PX: f64 = 40.0;
pub const COMPACT_PADDING_PX: f64 = 12.0;
pub const SMALL_PADDING_BLOCK_PX: f64 = 28.0;
pub const NARROW_SHAPE_PX: f64 = 64.0;
pub const NARROW_PADDING_BLOCK_PX: f64 = 20.0;
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Inline padding of the plain (non-card, non-compact) message.
pub const PADDING_INLINE_PX: f64 = 16.0;
/// Gap between shape, body, and actions: 20px normal, 16px
/// compact and small, 12px narrow.
pub const GAP_PX: f64 = 20.0;
pub const COMPACT_GAP_PX: f64 = 16.0;
pub const SMALL_GAP_PX: f64 = 16.0;
pub const NARROW_GAP_PX: f64 = 12.0;
/// Share of the tone color mixed into the card background for
/// the shape container: the destructive color at 18% for
/// errors, the primary text color at 10% for neutral states.
/// Compact messages paint the whole row at 50% of that
/// container color.
pub const ERROR_CONTAINER_MIX: f64 = 0.18;
pub const NEUTRAL_CONTAINER_MIX: f64 = 0.10;
pub const COMPACT_BACKGROUND_CONTAINER_SHARE: f64 = 0.50;
/// Card form maximum inline size: `min(720px,
/// var(--status-message-card-fill, 100% - 16px *
/// var(--ui-density)))`.
pub const CARD_MAX_INLINE_PX: f64 = 720.0;
pub const CARD_FILL_INSET_PX: f64 = 16.0;
/// Icon size inside the shape, as a share of it:
/// `calc(var(--status-message-shape-size) * 0.42)`.
pub const ICON_SHARE: f64 = 0.42;
/// Body column: 8px gap, at most 56ch wide (unbounded compact,
/// where the text flexes from a 24ch basis instead).
pub const BODY_GAP_PX: f64 = 8.0;
pub const BODY_MAX_INLINE_CH: f64 = 56.0;
pub const COMPACT_TEXT_BASIS_CH: f64 = 24.0;
/// Message text: 1.25rem/1.4 medium at -0.01em, 1.125rem small
/// or narrow, 1rem compact, and 1rem/1.5 regular for a long
/// message in any variant.
pub const TEXT_FONT_REM: f64 = 1.25;
pub const SMALL_TEXT_FONT_REM: f64 = 1.125;
pub const COMPACT_TEXT_FONT_REM: f64 = 1.0;
pub const LONG_TEXT_FONT_REM: f64 = 1.0;
pub const TEXT_LINE_HEIGHT: f64 = 1.4;
pub const LONG_TEXT_LINE_HEIGHT: f64 = 1.5;
pub const TEXT_FONT_WEIGHT: u32 = 500;
pub const LONG_TEXT_FONT_WEIGHT: u32 = 400;
pub const TEXT_LETTER_SPACING_EM: f64 = -0.01;
/// Actions row: 8px gap, 12px above (none compact, where it
/// sits beside the text).
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const ACTIONS_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Entrance: the text rises 12px and the shape scales from 0.4
/// turning -60 degrees, both backwards-filled; `skipsEntrance`
/// turns all of it off.
pub const RISE_PX: f64 = 12.0;
pub const SHAPE_ENTER_SCALE: f64 = 0.4;
pub const SHAPE_ENTER_ROTATE_DEG: f64 = -60.0;

fn narrow(variant: StatusVariant, width_px: f64) -> bool {
    variant != StatusVariant::Compact && width_px <= NARROW_MAX_WIDTH_PX
}

/// The shape container size for a variant at a viewport width.
/// The narrow rule outranks small (both 64px) and never touches
/// compact.
pub fn shape_px(variant: StatusVariant, width_px: f64) -> f64 {
    match variant {
        StatusVariant::Compact => COMPACT_SHAPE_PX,
        StatusVariant::Small => SMALL_SHAPE_PX,
        StatusVariant::Normal if narrow(variant, width_px) => NARROW_SHAPE_PX,
        StatusVariant::Normal => SHAPE_PX,
    }
}

/// The message's block padding. Compact pads 12px all round;
/// small keeps its 28px even narrow, where only the normal
/// variant's padding drops to 20px.
pub fn padding_block_px(variant: StatusVariant, width_px: f64) -> f64 {
    match variant {
        StatusVariant::Compact => COMPACT_PADDING_PX,
        StatusVariant::Small => SMALL_PADDING_BLOCK_PX,
        StatusVariant::Normal if narrow(variant, width_px) => NARROW_PADDING_BLOCK_PX,
        StatusVariant::Normal => PADDING_BLOCK_PX,
    }
}

/// The gap between shape and body.
pub fn gap_px(variant: StatusVariant, width_px: f64) -> f64 {
    if narrow(variant, width_px) {
        NARROW_GAP_PX
    } else {
        match variant {
            StatusVariant::Compact => COMPACT_GAP_PX,
            StatusVariant::Small => SMALL_GAP_PX,
            StatusVariant::Normal => GAP_PX,
        }
    }
}

/// The message text size in rem. A long message is body size in
/// every variant; compact stays 1rem even narrow, where the
/// plain text rule would otherwise shrink it.
pub fn text_font_rem(variant: StatusVariant, width_px: f64, long_message: bool) -> f64 {
    if long_message {
        LONG_TEXT_FONT_REM
    } else {
        match variant {
            StatusVariant::Compact => COMPACT_TEXT_FONT_REM,
            StatusVariant::Small => SMALL_TEXT_FONT_REM,
            StatusVariant::Normal if narrow(variant, width_px) => SMALL_TEXT_FONT_REM,
            StatusVariant::Normal => TEXT_FONT_REM,
        }
    }
}

/// Share of the tone color in the shape container.
pub fn container_mix(tone: StatusTone) -> f64 {
    match tone {
        StatusTone::Error => ERROR_CONTAINER_MIX,
        StatusTone::Neutral => NEUTRAL_CONTAINER_MIX,
    }
}

/// The card form's inline size: full width up to 720px and up
/// to the fill, which defaults to the width minus 16px times
/// the UI density.
pub fn card_inline_px(width_px: f64, ui_density: f64, fill_px: Option<f64>) -> f64 {
    let fill = fill_px.unwrap_or(width_px - CARD_FILL_INSET_PX * ui_density);
    width_px.min(CARD_MAX_INLINE_PX).min(fill)
}

/// The icon font size inside a shape of the given size.
pub fn icon_font_px(shape_px: f64) -> f64 {
    shape_px * ICON_SHARE
}

/// The whole message's block size from its parts: block padding
/// twice, the shape, the gap, and the body block size. Compact
/// lays shape and body in a row, so it takes the taller of the
/// two inside its 12px padding instead.
pub fn message_block_px(variant: StatusVariant, width_px: f64, body_block_px: f64) -> f64 {
    if variant == StatusVariant::Compact {
        2.0 * COMPACT_PADDING_PX + shape_px(variant, width_px).max(body_block_px)
    } else {
        2.0 * padding_block_px(variant, width_px)
            + shape_px(variant, width_px)
            + gap_px(variant, width_px)
            + body_block_px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_padding_and_gap_by_variant_and_width() {
        assert_eq!(shape_px(StatusVariant::Normal, 1024.0), 96.0);
        assert_eq!(shape_px(StatusVariant::Normal, 680.0), 64.0);
        assert_eq!(shape_px(StatusVariant::Compact, 360.0), 48.0);
        assert_eq!(shape_px(StatusVariant::Small, 1024.0), 64.0);
        assert_eq!(padding_block_px(StatusVariant::Normal, 1024.0), 40.0);
        assert_eq!(padding_block_px(StatusVariant::Normal, 360.0), 20.0);
        // Small keeps 28px narrow; compact always 12px.
        assert_eq!(padding_block_px(StatusVariant::Small, 360.0), 28.0);
        assert_eq!(padding_block_px(StatusVariant::Compact, 1024.0), 12.0);
        assert_eq!(gap_px(StatusVariant::Normal, 1024.0), 20.0);
        assert_eq!(gap_px(StatusVariant::Small, 1024.0), 16.0);
        assert_eq!(gap_px(StatusVariant::Small, 360.0), 12.0);
        assert_eq!(gap_px(StatusVariant::Compact, 360.0), 16.0);
    }

    #[test]
    fn text_size_and_the_long_message_override() {
        assert_eq!(text_font_rem(StatusVariant::Normal, 1024.0, false), 1.25);
        assert_eq!(text_font_rem(StatusVariant::Normal, 360.0, false), 1.125);
        assert_eq!(text_font_rem(StatusVariant::Compact, 360.0, false), 1.0);
        assert_eq!(text_font_rem(StatusVariant::Small, 1024.0, false), 1.125);
        assert_eq!(text_font_rem(StatusVariant::Normal, 1024.0, true), 1.0);
        assert_eq!(text_font_rem(StatusVariant::Small, 360.0, true), 1.0);
    }

    #[test]
    fn container_mixes_by_tone() {
        assert_eq!(container_mix(StatusTone::Error), 0.18);
        assert_eq!(container_mix(StatusTone::Neutral), 0.10);
    }

    #[test]
    fn card_width_caps_at_720_and_the_fill() {
        assert_eq!(card_inline_px(1024.0, 1.0, None), 720.0);
        assert_eq!(card_inline_px(400.0, 1.0, None), 384.0);
        assert_eq!(card_inline_px(400.0, 0.5, None), 392.0);
        assert_eq!(card_inline_px(400.0, 1.0, Some(300.0)), 300.0);
    }

    #[test]
    fn icon_and_message_block_sizes() {
        assert!((icon_font_px(96.0) - 40.32).abs() < 1e-9);
        // Normal: 80 padding + 96 shape + 20 gap + 60 body.
        assert_eq!(message_block_px(StatusVariant::Normal, 1024.0, 60.0), 256.0);
        // Compact row: 24 padding + the 48px shape over a 40px body.
        assert_eq!(message_block_px(StatusVariant::Compact, 1024.0, 40.0), 72.0);
        assert_eq!(
            message_block_px(StatusVariant::Compact, 1024.0, 80.0),
            104.0
        );
    }
}
