//! The stylesheet geometry of `TwitchChat.css`
//! (`src/renderer/views/ExternalMedia/TwitchChat.css`), the Twitch
//! live chat panel: its composer, thread and translate bars,
//! mention suggestions, shared-chat header, and character counter.
//!
//! Caller boundary: Vue rendering, the chat data and scroll
//! position, popover anchoring, and the theme custom properties
//! (`--panel-resize-size`, `--live-chat-padding-inline`,
//! `--primary-color`, `--card-bg-color`, `--accent-color`,
//! `--shape-corner-medium`, `--shape-corner-small`, the text and
//! hover colors) stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the panel keeps its height and opts out of
//! scroll anchoring (`overflow-anchor: none`), shared-chat avatars
//! overlap by 6px, and the concealed chat view falls back to
//! `display: none` where `content-visibility: hidden` is unsafe.

/// Default panel block size, and the sidebar panel cap it sets:
/// `block-size: var(--panel-resize-size, 500px)`.
pub const PANEL_DEFAULT_BLOCK_PX: f64 = 500.0;
pub const SIDEBAR_PANEL_MAX_BLOCK_PX: f64 = 500.0;

/// Composer column gap and its top padding; the fullscreen dock
/// adds bottom padding since it has none of its own.
pub const COMPOSER_GAP_PX: f64 = 6.0;
pub const COMPOSER_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const FULLSCREEN_COMPOSER_PADDING_BLOCK_END_PX: f64 = 12.0;
/// Gap in the composer row (message box, emote button, counter).
pub const COMPOSER_ROW_GAP_PX: f64 = 4.0;

/// Emote picker block size and the space above its divider.
pub const EMOTE_PICKER_BLOCK_PX: f64 = 220.0;
pub const EMOTE_PICKER_PADDING_BLOCK_START_PX: f64 = 8.0;
/// Divider width above the picker, thread header, and settings.
pub const DIVIDER_PX: f64 = 1.0;

/// Thread column gap and header bottom padding.
pub const THREAD_GAP_PX: f64 = 4.0;
pub const THREAD_HEADER_GAP_PX: f64 = 4.0;
pub const THREAD_HEADER_PADDING_BLOCK_END_PX: f64 = 4.0;

/// Accent bar on the reply and translate bars: border width and
/// the padding after it.
pub const ACCENT_BAR_PX: f64 = 3.0;
pub const ACCENT_BAR_PADDING_INLINE_START_PX: f64 = 6.0;
/// Gap inside the reply bar, and the translate bar's grid gaps.
pub const REPLY_BAR_GAP_PX: f64 = 8.0;
pub const TRANSLATE_BAR_GAP_BLOCK_PX: f64 = 4.0;
pub const TRANSLATE_BAR_GAP_INLINE_PX: f64 = 8.0;
/// Compact language select inside the translate bar.
pub const LANGUAGE_SELECT_BLOCK_PX: f64 = 36.0;
pub const LANGUAGE_SELECT_PADDING_BLOCK_PX: f64 = 2.0;

/// Mention suggestions: minimum and maximum inline size, the
/// margin below the popover, and its padding. The maximum is
/// `min(280px, 100%)`, or `min(280px, anchor-size(inline))` as a
/// popover.
pub const SUGGESTIONS_MIN_INLINE_PX: f64 = 160.0;
pub const SUGGESTIONS_MAX_INLINE_PX: f64 = 280.0;
pub const SUGGESTIONS_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const SUGGESTIONS_PADDING_PX: f64 = 4.0;
/// Share of the primary color mixed into the suggestions
/// background: `color-mix(in srgb, var(--primary-color) 4%, ...)`.
pub const SUGGESTIONS_PRIMARY_MIX: f64 = 0.04;
/// One suggestion's padding and gap.
pub const SUGGESTION_PADDING_BLOCK_PX: f64 = 4.0;
pub const SUGGESTION_PADDING_INLINE_PX: f64 = 8.0;
pub const SUGGESTION_GAP_PX: f64 = 8.0;
/// Emote inside a suggestion: fixed block size, capped inline.
pub const SUGGESTION_EMOTE_BLOCK_PX: f64 = 24.0;
pub const SUGGESTION_EMOTE_MAX_INLINE_PX: f64 = 48.0;

/// Shared-chat summary padding, channel list gap, and the chevron
/// turn while open.
pub const SHARED_SUMMARY_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const SHARED_SUMMARY_PADDING_BLOCK_END_PX: f64 = 6.0;
pub const SHARED_CHANNELS_GAP_PX: f64 = 6.0;
pub const SHARED_CHEVRON_OPEN_ROTATE_DEG: f64 = 180.0;
pub const SHARED_CHEVRON_TRANSITION_S: f64 = 0.15;
/// Shared-chat avatar size, overlap, and ring width.
pub const AVATAR_SIZE_PX: f64 = 20.0;
pub const AVATAR_OVERLAP_PX: f64 = 6.0;
pub const AVATAR_RING_PX: f64 = 2.0;

/// Character counter minimum inline size, in ch, so it does not
/// jump as digits change.
pub const COUNTER_MIN_INLINE_CH: f64 = 2.0;

/// Hover translate button size, and how far it shifts inline when
/// a reply button sits beside it.
pub const TRANSLATE_BUTTON_SIZE_PX: f64 = 26.0;
pub const TRANSLATE_BUTTON_REPLY_OFFSET_PX: f64 = 28.0;

/// Chat modes row gap, and the separator between modes with its
/// inline margin in em.
pub const MODES_GAP_PX: f64 = 6.0;
pub const MODE_SEPARATOR: &str = "·";
pub const MODE_SEPARATOR_MARGIN_EM: f64 = 0.4;

/// The panel's block size: the resize size when set, else 500px.
pub fn panel_block_px(resize_size_px: Option<f64>) -> f64 {
    resize_size_px.unwrap_or(PANEL_DEFAULT_BLOCK_PX)
}

/// The composer's block padding: top always, bottom only in the
/// fullscreen dock.
pub fn composer_padding_block_px(fullscreen: bool) -> (f64, f64) {
    let end = if fullscreen {
        FULLSCREEN_COMPOSER_PADDING_BLOCK_END_PX
    } else {
        0.0
    };
    (COMPOSER_PADDING_BLOCK_START_PX, end)
}

/// The suggestions box inline size for its content size: at least
/// 160px, at most the smaller of 280px and the room given (the
/// container, or the anchor as a popover).
pub fn suggestions_inline_px(content_px: f64, room_px: f64) -> f64 {
    content_px.clamp(
        SUGGESTIONS_MIN_INLINE_PX,
        SUGGESTIONS_MAX_INLINE_PX
            .min(room_px)
            .max(SUGGESTIONS_MIN_INLINE_PX),
    )
}

/// The separator after a chat mode: every mode but the last.
pub fn mode_separator(is_last: bool) -> Option<&'static str> {
    (!is_last).then_some(MODE_SEPARATOR)
}

/// Inline size of a row of overlapping shared-chat avatars.
pub fn avatars_inline_px(count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        AVATAR_SIZE_PX + (count - 1) as f64 * (AVATAR_SIZE_PX - AVATAR_OVERLAP_PX)
    }
}

/// The shared-chat chevron rotation: turned while open.
pub fn chevron_rotate_deg(open: bool) -> f64 {
    if open {
        SHARED_CHEVRON_OPEN_ROTATE_DEG
    } else {
        0.0
    }
}

/// The counter's color token and weight: accent and bold once the
/// message is full, secondary text otherwise.
pub fn counter_style(full: bool) -> (&'static str, &'static str) {
    if full {
        ("--accent-color", "bold")
    } else {
        ("--secondary-text-color", "normal")
    }
}

/// How the concealed chat view hides: kept laid out but invisible
/// where `content-visibility: hidden` is supported and safe
/// (not WebKit's `-apple-system-body`), `display: none` elsewhere.
pub fn concealed_display(content_visibility_safe: bool) -> &'static str {
    if content_visibility_safe {
        "content-visibility: hidden"
    } else {
        "display: none"
    }
}

/// The hover translate button's inline-end offset: shifted past
/// the reply button when one is present.
pub fn translate_button_offset_px(has_reply_button: bool) -> f64 {
    if has_reply_button {
        TRANSLATE_BUTTON_REPLY_OFFSET_PX
    } else {
        0.0
    }
}

/// The translate button's cursor: progress while disabled.
pub fn translate_button_cursor(disabled: bool) -> &'static str {
    if disabled {
        "progress"
    } else {
        "pointer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_defaults_to_500px() {
        assert_eq!(panel_block_px(None), 500.0);
        assert_eq!(panel_block_px(Some(640.0)), 640.0);
    }

    #[test]
    fn fullscreen_composer_gains_bottom_padding() {
        assert_eq!(composer_padding_block_px(false), (8.0, 0.0));
        assert_eq!(composer_padding_block_px(true), (8.0, 12.0));
    }

    #[test]
    fn suggestions_stay_between_minimum_and_room() {
        assert_eq!(suggestions_inline_px(100.0, 400.0), 160.0);
        assert_eq!(suggestions_inline_px(220.0, 400.0), 220.0);
        assert_eq!(suggestions_inline_px(400.0, 400.0), 280.0);
        assert_eq!(suggestions_inline_px(400.0, 200.0), 200.0);
    }

    #[test]
    fn modes_are_separated_except_after_the_last() {
        assert_eq!(mode_separator(false), Some("·"));
        assert_eq!(mode_separator(true), None);
    }

    #[test]
    fn avatars_overlap_by_six_pixels() {
        assert_eq!(avatars_inline_px(0), 0.0);
        assert_eq!(avatars_inline_px(1), 20.0);
        assert_eq!(avatars_inline_px(3), 48.0);
    }

    #[test]
    fn chevron_turns_while_open() {
        assert_eq!(chevron_rotate_deg(true), 180.0);
        assert_eq!(chevron_rotate_deg(false), 0.0);
    }

    #[test]
    fn full_counter_turns_accent_and_bold() {
        assert_eq!(counter_style(true), ("--accent-color", "bold"));
        assert_eq!(counter_style(false), ("--secondary-text-color", "normal"));
    }

    #[test]
    fn concealed_view_falls_back_without_content_visibility() {
        assert_eq!(concealed_display(true), "content-visibility: hidden");
        assert_eq!(concealed_display(false), "display: none");
    }

    #[test]
    fn translate_button_shifts_past_reply_and_waits_disabled() {
        assert_eq!(translate_button_offset_px(true), 28.0);
        assert_eq!(translate_button_offset_px(false), 0.0);
        assert_eq!(translate_button_cursor(true), "progress");
        assert_eq!(translate_button_cursor(false), "pointer");
    }
}
