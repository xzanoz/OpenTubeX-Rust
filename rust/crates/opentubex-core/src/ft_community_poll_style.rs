//! The stylesheet geometry of `FtCommunityPoll.css`
//! (`src/renderer/components/FtCommunityPoll/FtCommunityPoll.css`),
//! community poll and quiz choices: radio circles, neutral filled
//! option bars, and the result share fill after voting.
//!
//! Caller boundary: Vue rendering, vote state and shares, and
//! the theme custom properties (`--primary-text-color`,
//! `--secondary-card-bg-color`, `--secondary-text-color`,
//! `--primary-color`, `--destructive-color`,
//! `--shape-corner-medium`, `--shape-corner-small`, `--poll-share`,
//! and the motion tokens) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: option text uses physical
//! margins because choices take direction from their content,
//! and the correct-answer green is a fixed hex, too light for
//! text on light themes, so only the icon takes it.

/// Vote count block-end padding and weight.
pub const VOTE_COUNT_PADDING_END_PX: f64 = 6.0;
pub const VOTE_COUNT_WEIGHT: u32 = 600;
/// Empty radio circle: block size (and minimum inline size) and
/// border width. The filled dot sits inside it.
pub const EMPTY_CIRCLE_PX: f64 = 10.0;
pub const EMPTY_CIRCLE_BORDER_PX: f64 = 2.0;
pub const FILLED_CIRCLE_PX: f64 = 6.0;
pub const FILLED_CIRCLE_INSET_PX: f64 = 2.0;
/// Physical margin beside the circle for the option text.
pub const OPTION_TEXT_MARGIN_PX: f64 = 10.0;
/// Option bar: block padding, inline-start padding, block-end
/// margin, and the transparent border keeping the former
/// outline's box size.
pub const OPTION_PADDING_BLOCK_PX: f64 = 5.0;
pub const OPTION_PADDING_INLINE_START_PX: f64 = 10.0;
pub const OPTION_MARGIN_BLOCK_END_PX: f64 = 10.0;
pub const OPTION_BORDER_PX: f64 = 1.0;
/// Border width once an answer is marked correct or wrong.
pub const MARKED_BORDER_PX: f64 = 2.0;
/// Share of the primary text color mixed into the secondary
/// card background at rest, and on hover or focus.
pub const OPTION_REST_MIX: f64 = 0.06;
pub const OPTION_HOVER_MIX: f64 = 0.12;
/// Result fill mixes: the share fill, stronger for the voted
/// option in the primary color.
pub const RESULT_FILL_MIX: f64 = 0.10;
pub const RESULT_VOTED_FILL_MIX: f64 = 0.25;
/// Poll image block size and its inline-start margin; the retry
/// placeholder glyph size.
pub const POLL_IMAGE_BLOCK_PX: f64 = 125.0;
pub const POLL_IMAGE_MARGIN_INLINE_START_PX: f64 = 10.0;
pub const RETRY_GLYPH_PX: f64 = 48.0;
/// Fixed correct-answer green.
pub const CORRECT_COLOR: &str = "#78da71";
/// Filled dot color before any state applies.
pub const FILLED_CIRCLE_COLOR: &str = "#000";
/// Reveal-answer weight; option share inline padding and weight.
pub const REVEAL_WEIGHT: u32 = 500;
pub const SHARE_PADDING_INLINE_PX: f64 = 12.0;
pub const SHARE_WEIGHT: u32 = 600;
/// Votable option focus outline width and offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;
/// Quiz result row gap and block margins; explanation margin.
pub const QUIZ_RESULT_GAP_PX: f64 = 6.0;
pub const QUIZ_RESULT_MARGIN_BLOCK_END_PX: f64 = 6.0;
pub const QUIZ_EXPLANATION_MARGIN_BLOCK_END_PX: f64 = 10.0;

/// Answer state of an option, as the stylesheet marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionState {
    Plain,
    Correct,
    Wrong,
    Pressed,
}

/// Option border width: marked answers thicken it; pressed
/// (voted) options only recolor the resting border.
pub fn option_border_px(state: OptionState) -> f64 {
    match state {
        OptionState::Correct | OptionState::Wrong => MARKED_BORDER_PX,
        OptionState::Plain | OptionState::Pressed => OPTION_BORDER_PX,
    }
}

/// Option border color token: transparent at rest, the fixed
/// green or destructive token when marked, primary when pressed.
pub fn option_border_color(state: OptionState) -> &'static str {
    match state {
        OptionState::Plain => "transparent",
        OptionState::Correct => CORRECT_COLOR,
        OptionState::Wrong => "--destructive-color",
        OptionState::Pressed => "--primary-color",
    }
}

/// Filled dot color: black at rest, then the state's color.
pub fn filled_circle_color(state: OptionState) -> &'static str {
    match state {
        OptionState::Plain => FILLED_CIRCLE_COLOR,
        OptionState::Correct => CORRECT_COLOR,
        OptionState::Wrong => "--destructive-color",
        OptionState::Pressed => "--primary-color",
    }
}

/// Share of the primary text color in the option background:
/// stronger on hover or focus.
pub fn option_background_mix(hover_or_focus: bool) -> f64 {
    if hover_or_focus {
        OPTION_HOVER_MIX
    } else {
        OPTION_REST_MIX
    }
}

/// Result fill: mix share and whether it mixes the primary color
/// (the voted option) or the primary text color.
pub fn result_fill(voted: bool) -> (f64, &'static str) {
    if voted {
        (RESULT_VOTED_FILL_MIX, "--primary-color")
    } else {
        (RESULT_FILL_MIX, "--primary-text-color")
    }
}

/// Result fill inline size from the vote share fraction.
pub fn result_fill_inline_px(option_inline_px: f64, share: f64) -> f64 {
    option_inline_px * share
}

/// Option text physical margins (left, right): the gap stays on
/// the UI's side even when the choice text runs the other way.
pub fn option_text_margins_px(option_rtl: bool) -> (f64, f64) {
    if option_rtl {
        (0.0, OPTION_TEXT_MARGIN_PX)
    } else {
        (OPTION_TEXT_MARGIN_PX, 0.0)
    }
}

/// Reveal-answer corner token: small while pressed, medium
/// otherwise (the resting option radius).
pub fn reveal_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

/// Quiz result icon color token; only the icon takes it.
pub fn quiz_icon_color(correct: bool) -> &'static str {
    if correct {
        CORRECT_COLOR
    } else {
        "--destructive-color"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_answers_thicken_and_recolor_the_border() {
        assert_eq!(option_border_px(OptionState::Plain), 1.0);
        assert_eq!(option_border_px(OptionState::Pressed), 1.0);
        assert_eq!(option_border_px(OptionState::Correct), 2.0);
        assert_eq!(option_border_px(OptionState::Wrong), 2.0);
        assert_eq!(option_border_color(OptionState::Plain), "transparent");
        assert_eq!(option_border_color(OptionState::Correct), "#78da71");
        assert_eq!(
            option_border_color(OptionState::Wrong),
            "--destructive-color"
        );
        assert_eq!(option_border_color(OptionState::Pressed), "--primary-color");
    }

    #[test]
    fn filled_dot_follows_the_state() {
        assert_eq!(filled_circle_color(OptionState::Plain), "#000");
        assert_eq!(filled_circle_color(OptionState::Correct), "#78da71");
        assert_eq!(
            filled_circle_color(OptionState::Wrong),
            "--destructive-color"
        );
        assert_eq!(filled_circle_color(OptionState::Pressed), "--primary-color");
    }

    #[test]
    fn backgrounds_strengthen_on_hover_and_for_the_vote() {
        assert_eq!(option_background_mix(false), 0.06);
        assert_eq!(option_background_mix(true), 0.12);
        assert_eq!(result_fill(false), (0.10, "--primary-text-color"));
        assert_eq!(result_fill(true), (0.25, "--primary-color"));
        assert_eq!(result_fill_inline_px(300.0, 0.4), 120.0);
    }

    #[test]
    fn text_gap_stays_on_the_ui_side() {
        assert_eq!(option_text_margins_px(false), (10.0, 0.0));
        assert_eq!(option_text_margins_px(true), (0.0, 10.0));
    }

    #[test]
    fn reveal_radius_and_quiz_icon_follow_state() {
        assert_eq!(reveal_radius_token(false), "--shape-corner-medium");
        assert_eq!(reveal_radius_token(true), "--shape-corner-small");
        assert_eq!(quiz_icon_color(true), "#78da71");
        assert_eq!(quiz_icon_color(false), "--destructive-color");
    }
}
