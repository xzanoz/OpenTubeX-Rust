//! The stylesheet geometry of `WatchVideoDescription.css`
//! (`src/renderer/components/WatchVideoDescription/WatchVideoDescription.css`):
//! the description card, its scrolling text with edge fades, the
//! expand footer, tags, and the game, music, and disclosure
//! sections under the text.
//!
//! Caller boundary: Vue rendering, which state classes are set
//! (`short`, `alwaysExpanded`, the fade classes), the processed
//! description HTML, and the theme custom properties
//! (`--app-font-family`, `--primary-color`, `--card-bg-color`,
//! `--divider-color`, the text colors, `--shape-corner-*`,
//! `--motion-fast-*`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: `alwaysExpanded` is
//! declared after `short` at equal specificity, so it wins when
//! both classes are set; the actions padding is physical, not
//! logical, because the text follows its own direction while the
//! buttons follow the UI's; and the fade mask reserves a sharp
//! 14px strip for the overlay scrollbar, mirrored in RTL.

/// Card block padding when there is no expand footer:
/// `.videoDescription:not(:has(.descriptionStatus))`.
pub const CARD_PADDING_BLOCK_PX: f64 = 16.0;
/// Description text size and line height.
pub const TEXT_FONT_PX: f64 = 17.0;
pub const TEXT_LINE_HEIGHT: f64 = 1.4;
/// Scroll cap in lines (`lh`) for the plain and short states.
pub const SCROLL_MAX_LINES: f64 = 20.0;
pub const SHORT_MAX_LINES: f64 = 5.0;
/// Edge fade size and the scrollbar strip kept out of the fade.
pub const FADE_SIZE_PX: f64 = 16.0;
pub const SCROLLBAR_RESERVE_PX: f64 = 14.0;
/// Inline space kept clear of the corner action buttons: one
/// button, or two when the translation button is present.
pub const ACTIONS_SPACE_PX: f64 = 40.0;
pub const ACTIONS_SPACE_WITH_TRANSLATION_PX: f64 = 84.0;
/// Corner actions inset, gap, and stacking order.
pub const ACTIONS_INSET_PX: f64 = 8.0;
pub const ACTIONS_GAP_PX: f64 = 4.0;
pub const ACTIONS_Z_INDEX: i32 = 2;
/// Gap after the label icon in front of a description link.
pub const LINK_ICON_GAP_PX: f64 = 4.0;
/// Expand footer: minimum block size, padding, type, and the
/// negative margins that stretch it over the card padding.
pub const STATUS_MIN_BLOCK_PX: f64 = 40.0;
pub const STATUS_PADDING_BLOCK_PX: f64 = 8.0;
pub const STATUS_PADDING_INLINE_PX: f64 = 16.0;
pub const STATUS_FONT_PX: f64 = 14.0;
pub const STATUS_LINE_PX: f64 = 20.0;
pub const STATUS_FONT_WEIGHT: u32 = 500;
/// Footer background mixes of the primary text color.
pub const STATUS_HOVER_MIX: f64 = 0.08;
pub const STATUS_ACTIVE_MIX: f64 = 0.12;
/// Footer focus outline, drawn inside the footer.
pub const STATUS_OUTLINE_PX: f64 = 2.0;
pub const STATUS_OUTLINE_OFFSET_PX: f64 = -3.0;
/// Clearance kept at the end of the content when the footer is
/// present, so the last line clears the footer and bottom fade.
pub const CONTENT_END_PX: f64 = 16.0;
/// Tag list gaps and tag padding; tag background mixes of the
/// primary color into the card background.
pub const TAG_LIST_ROW_GAP_PX: f64 = 5.0;
pub const TAG_LIST_COLUMN_GAP_PX: f64 = 15.0;
pub const TAG_PADDING_PX: f64 = 7.0;
pub const TAG_PRIMARY_MIX: f64 = 0.16;
pub const TAG_HOVER_PRIMARY_MIX: f64 = 0.26;
/// Section heading type: games, music, description sections.
pub const HEADING_FONT_PX: f64 = 17.0;
pub const HEADING_FONT_WEIGHT: u32 = 600;
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;
/// Game row gap and box art size; the source image is 160x224
/// even though YouTube renders it at 164x230.
pub const GAME_GAP_PX: f64 = 16.0;
pub const GAME_BOX_ART_INLINE_PX: f64 = 160.0;
pub const GAME_BOX_ART_BLOCK_PX: f64 = 224.0;
/// Music track and description section row gap and artwork.
pub const TRACK_GAP_PX: f64 = 12.0;
pub const TRACK_ART_PX: f64 = 64.0;
/// Secondary line size under a game, track, or section title.
pub const DETAIL_FONT_PX: f64 = 14.0;
/// Content disclosure type sizes and body opacity.
pub const DISCLOSURE_TITLE_FONT_PX: f64 = 20.0;
pub const DISCLOSURE_HEADER_FONT_PX: f64 = 15.0;
pub const DISCLOSURE_BODY_FONT_PX: f64 = 15.0;
pub const DISCLOSURE_BODY_OPACITY: f64 = 0.9;

/// How the description scroll area behaves, from the state
/// classes. `alwaysExpanded` wins over `short` because its rule
/// comes later at equal specificity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollState {
    /// Capped at 20 lines, scrolls, fades at clipped edges.
    Scrolling,
    /// Capped at 5 lines, clipped, fades at the bottom only.
    Short,
    /// No cap, no scroll, no fade.
    AlwaysExpanded,
}

pub fn scroll_state(short: bool, always_expanded: bool) -> ScrollState {
    if always_expanded {
        ScrollState::AlwaysExpanded
    } else if short {
        ScrollState::Short
    } else {
        ScrollState::Scrolling
    }
}

/// The scroll cap in lines, if the state has one.
pub fn scroll_max_lines(state: ScrollState) -> Option<f64> {
    match state {
        ScrollState::Scrolling => Some(SCROLL_MAX_LINES),
        ScrollState::Short => Some(SHORT_MAX_LINES),
        ScrollState::AlwaysExpanded => None,
    }
}

/// The `overflow-y` of the scroll area in each state. The plain
/// state sets `overflow-y: auto`; always-expanded overrides the
/// shorthand to `visible`.
pub fn scroll_overflow_y(state: ScrollState) -> &'static str {
    match state {
        ScrollState::Scrolling => "auto",
        ScrollState::Short => "clip",
        ScrollState::AlwaysExpanded => "visible",
    }
}

/// Whether the two-edge fade mask applies: only the plain
/// scrolling state, never short or always-expanded.
pub fn edge_fade_applies(state: ScrollState) -> bool {
    state == ScrollState::Scrolling
}

/// Which fade edges are transparent, from the fade classes the
/// caller sets while scrolling. Only meaningful while
/// [`edge_fade_applies`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FadeEdges {
    pub top_transparent: bool,
    pub bottom_transparent: bool,
}

pub fn fade_edges(fade_top_class: bool, fade_bottom_class: bool) -> FadeEdges {
    FadeEdges {
        top_transparent: fade_top_class,
        bottom_transparent: fade_bottom_class,
    }
}

/// The two mask layers' horizontal positions: the fading text
/// layer and the sharp scrollbar layer swap sides in RTL.
pub fn mask_positions(rtl: bool) -> (&'static str, &'static str) {
    if rtl {
        ("100% 0", "0 0")
    } else {
        ("0 0", "100% 0")
    }
}

/// Width of the fading mask layer in a scroll area: everything
/// except the reserved scrollbar strip.
pub fn fade_layer_inline_px(scroll_inline_px: f64) -> f64 {
    scroll_inline_px - SCROLLBAR_RESERVE_PX
}

/// The short state's bottom fade start: the last 16px fade out.
pub fn short_fade_start_px(scroll_block_px: f64) -> f64 {
    scroll_block_px - FADE_SIZE_PX
}

/// One description line in px: 17px at line height 1.4.
pub fn line_px() -> f64 {
    TEXT_FONT_PX * TEXT_LINE_HEIGHT
}

/// The scroll cap in px for a state, at the description's own
/// line height.
pub fn scroll_max_block_px(state: ScrollState) -> Option<f64> {
    scroll_max_lines(state).map(|lines| lines * line_px())
}

/// The short text's minimum block size: one line, or nothing
/// when the description is empty.
pub fn short_text_min_block_px(empty: bool) -> f64 {
    if empty {
        0.0
    } else {
        line_px()
    }
}

/// Inline space the text keeps clear of the corner buttons.
pub fn actions_space_px(has_translation_button: bool) -> f64 {
    if has_translation_button {
        ACTIONS_SPACE_WITH_TRANSLATION_PX
    } else {
        ACTIONS_SPACE_PX
    }
}

/// Which physical side carries the actions padding. The text
/// takes its direction from its content, so the padding is
/// physical: right in LTR, left in RTL, following the buttons.
pub fn actions_padding_side(rtl: bool) -> &'static str {
    if rtl {
        "left"
    } else {
        "right"
    }
}

/// Card block padding: only when no expand footer is present,
/// because the footer stretches over the card padding itself.
pub fn card_padding_block_px(has_status_footer: bool) -> Option<f64> {
    (!has_status_footer).then_some(CARD_PADDING_BLOCK_PX)
}

/// The description paragraph's block margin: removed when there
/// is no footer, and its bottom margin always goes when empty,
/// so metadata sits at the same height in both states.
pub fn description_margin_block(
    has_status_footer: bool,
    empty: bool,
) -> (Option<f64>, Option<f64>) {
    let top = (!has_status_footer).then_some(0.0);
    let bottom = if empty || !has_status_footer {
        Some(0.0)
    } else {
        None
    };
    (top, bottom)
}

/// Whether the card shows a pointer cursor: the short card is
/// one big expand target.
pub fn card_cursor(short: bool) -> Option<&'static str> {
    short.then_some("pointer")
}

/// Footer background mix of the primary text color: stronger
/// while pressed than on hover or focus, none at rest.
pub fn status_background_mix(hover_or_focus: bool, active: bool) -> Option<f64> {
    if active {
        Some(STATUS_ACTIVE_MIX)
    } else {
        hover_or_focus.then_some(STATUS_HOVER_MIX)
    }
}

/// Tag background mix of the primary color into the card
/// background, stronger on hover.
pub fn tag_primary_mix(hover: bool) -> f64 {
    if hover {
        TAG_HOVER_PRIMARY_MIX
    } else {
        TAG_PRIMARY_MIX
    }
}

/// Tag corner radius token: extra-small while pressed, small
/// otherwise.
pub fn tag_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// Whether a section title link underlines: only when it is a
/// link at all (`[href]`) and hovered or focused.
pub fn title_underlined(has_href: bool, hover_or_focus: bool) -> bool {
    has_href && hover_or_focus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_expanded_wins_over_short() {
        assert_eq!(scroll_state(true, true), ScrollState::AlwaysExpanded);
        assert_eq!(scroll_state(true, false), ScrollState::Short);
        assert_eq!(scroll_state(false, false), ScrollState::Scrolling);
        assert_eq!(scroll_max_lines(ScrollState::AlwaysExpanded), None);
        assert_eq!(scroll_overflow_y(ScrollState::AlwaysExpanded), "visible");
    }

    #[test]
    fn scroll_caps_follow_the_state() {
        assert_eq!(scroll_max_lines(ScrollState::Scrolling), Some(20.0));
        assert_eq!(scroll_max_lines(ScrollState::Short), Some(5.0));
        assert_eq!(scroll_overflow_y(ScrollState::Scrolling), "auto");
        assert_eq!(scroll_overflow_y(ScrollState::Short), "clip");
        assert!((line_px() - 23.8).abs() < 1e-9);
        assert!((scroll_max_block_px(ScrollState::Short).unwrap() - 119.0).abs() < 1e-9);
        assert_eq!(short_text_min_block_px(false), line_px());
        assert_eq!(short_text_min_block_px(true), 0.0);
    }

    #[test]
    fn the_edge_fade_only_applies_while_scrolling() {
        assert!(edge_fade_applies(ScrollState::Scrolling));
        assert!(!edge_fade_applies(ScrollState::Short));
        assert!(!edge_fade_applies(ScrollState::AlwaysExpanded));
        let edges = fade_edges(true, false);
        assert!(edges.top_transparent);
        assert!(!edges.bottom_transparent);
        assert_eq!(fade_layer_inline_px(400.0), 386.0);
        assert_eq!(short_fade_start_px(119.0), 103.0);
        assert_eq!(mask_positions(false), ("0 0", "100% 0"));
        assert_eq!(mask_positions(true), ("100% 0", "0 0"));
    }

    #[test]
    fn actions_space_grows_with_the_translation_button() {
        assert_eq!(actions_space_px(false), 40.0);
        assert_eq!(actions_space_px(true), 84.0);
        assert_eq!(actions_padding_side(false), "right");
        assert_eq!(actions_padding_side(true), "left");
    }

    #[test]
    fn the_footer_replaces_the_card_padding() {
        assert_eq!(card_padding_block_px(false), Some(16.0));
        assert_eq!(card_padding_block_px(true), None);
        assert_eq!(
            description_margin_block(false, false),
            (Some(0.0), Some(0.0))
        );
        assert_eq!(description_margin_block(true, true), (None, Some(0.0)));
        assert_eq!(description_margin_block(true, false), (None, None));
        assert_eq!(card_cursor(true), Some("pointer"));
        assert_eq!(card_cursor(false), None);
    }

    #[test]
    fn footer_and_tag_mixes_strengthen_on_interaction() {
        assert_eq!(status_background_mix(false, false), None);
        assert_eq!(status_background_mix(true, false), Some(0.08));
        assert_eq!(status_background_mix(true, true), Some(0.12));
        assert_eq!(status_background_mix(false, true), Some(0.12));
        assert_eq!(tag_primary_mix(false), 0.16);
        assert_eq!(tag_primary_mix(true), 0.26);
        assert_eq!(tag_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(tag_radius_token(false), "--shape-corner-small");
    }

    #[test]
    fn only_linked_titles_underline() {
        assert!(title_underlined(true, true));
        assert!(!title_underlined(false, true));
        assert!(!title_underlined(true, false));
    }
}
