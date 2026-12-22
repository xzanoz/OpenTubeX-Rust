//! The stylesheet geometry of `TwitchChatMessage.css`
//! (`src/renderer/views/ExternalMedia/TwitchChatMessage.css`), one
//! Twitch chat message: mentions, badges, emotes, reply affordances,
//! deleted and action messages, and accented notices.
//!
//! Caller boundary: Vue rendering, the message data, click and hover
//! state, and the theme custom properties (`--accent-color`,
//! `--accent-color-opacity3`, `--tertiary-text-color`,
//! `--secondary-text-color`, `--primary-text-color`,
//! `--card-bg-color`, `--side-nav-hover-color`,
//! `--shape-corner-extra-small`, `--shape-corner-small`) stay with
//! the caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the channel
//! name gap uses physical padding so it stays on the UI's side when
//! the name's own direction differs, badges and the source avatar
//! bleed 4px into the line spacing, and without hover the reply
//! button is always visible at reduced opacity beside the message.

/// Inline padding of a message mentioning the account.
pub const MENTION_PADDING_INLINE_PX: f64 = 6.0;
/// Accent bar width of a mention and of an accented message.
pub const ACCENT_BAR_PX: f64 = 3.0;
/// Block margins of the message text and of notices/labels.
pub const CONTENT_MARGIN_BLOCK_START_PX: f64 = 5.0;
pub const CONTENT_MARGIN_BLOCK_END_PX: f64 = 2.0;
/// Font size of the message text, notices, and the translation.
pub const CONTENT_FONT_PX: f64 = 12.0;
/// Font size of the reply-parent line and the label.
pub const SMALL_FONT_PX: f64 = 11.0;
/// Deleted-message hint size, `0.6875rem` at a 16px root.
pub const DELETED_HINT_FONT_REM: f64 = 0.6875;
/// Gap before the message after a channel name, on the UI's side.
pub const CHANNEL_NAME_GAP_PX: f64 = 5.0;
/// Inline-end margin of the timestamp.
pub const TIMESTAMP_MARGIN_INLINE_END_PX: f64 = 5.0;
/// Badge and shared-source avatar size; both bleed into the line.
pub const BADGE_SIZE_PX: f64 = 18.0;
pub const BADGE_MARGIN_BLOCK_PX: f64 = -4.0;
pub const BADGE_MARGIN_INLINE_END_PX: f64 = 4.0;
/// Emote and cheermote height; a Bits-enlarged emote is four times.
pub const EMOTE_BLOCK_PX: f64 = 28.0;
pub const GIANT_EMOTE_BLOCK_PX: f64 = 112.0;
/// Gap inside the reply-parent line and the notice/label rows.
pub const REPLY_PARENT_GAP_PX: f64 = 4.0;
pub const NOTICE_GAP_PX: f64 = 6.0;
/// Reply button size, shown over the message's end.
pub const REPLY_BUTTON_SIZE_PX: f64 = 26.0;
/// Extra inline-end padding reserving room for the always-visible
/// reply button when the device cannot hover.
pub const NO_HOVER_COMMENT_PADDING_INLINE_END_PX: f64 = 30.0;
/// Reply button opacity without hover, where it always shows.
pub const NO_HOVER_REPLY_BUTTON_OPACITY: f64 = 0.7;
/// Translation block margins and its icon spacing.
pub const TRANSLATION_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const TRANSLATION_ICON_MARGIN_INLINE_END_PX: f64 = 4.0;
pub const TRANSLATION_ICON_VERTICAL_ALIGN_PX: f64 = -2.0;
/// Deleted hint spacing and opacity.
pub const DELETED_HINT_MARGIN_INLINE_START_PX: f64 = 6.0;
pub const DELETED_HINT_OPACITY: f64 = 0.8;
/// Accented message spacing and the accent share mixed into its
/// background: `color-mix(in srgb, var(--chat-accent) 12%, ...)`.
pub const ACCENTED_MARGIN_BLOCK_PX: f64 = 4.0;
pub const ACCENTED_PADDING_BLOCK_PX: f64 = 2.0;
pub const ACCENTED_PADDING_INLINE_PX: f64 = 8.0;
pub const ACCENTED_BACKGROUND_MIX: f64 = 0.12;

/// Physical padding of a channel name: the gap is on the right in an
/// LTR container and on the left in an RTL one, never both, so it
/// stays between the name and the message on the UI's side.
pub fn channel_name_padding_px(container_rtl: bool) -> (f64, f64) {
    if container_rtl {
        (CHANNEL_NAME_GAP_PX, 0.0)
    } else {
        (0.0, CHANNEL_NAME_GAP_PX)
    }
}

/// A name or mention button's decoration: underlined only while
/// hovered or focus-visible; it otherwise looks like plain bold text.
pub fn name_text_decoration(hover: bool, focus_visible: bool) -> Option<&'static str> {
    (hover || focus_visible).then_some("underline")
}

/// The reply button's opacity: hidden until the message is hovered
/// or the button is focus-visible, but always shown at reduced
/// opacity when the device cannot hover.
pub fn reply_button_opacity(hover_capable: bool, comment_hover: bool, focus_visible: bool) -> f64 {
    if !hover_capable {
        NO_HOVER_REPLY_BUTTON_OPACITY
    } else if comment_hover || focus_visible {
        1.0
    } else {
        0.0
    }
}

/// Inline-end padding of a comment that has a reply button: room is
/// reserved beside the message only when the button always shows.
pub fn comment_padding_inline_end_px(hover_capable: bool, has_reply_button: bool) -> f64 {
    if !hover_capable && has_reply_button {
        NO_HOVER_COMMENT_PADDING_INLINE_END_PX
    } else {
        0.0
    }
}

/// The reply button's shadow token: lifted over the message while
/// hovering is possible, flat beside it otherwise.
pub fn reply_button_shadow(hover_capable: bool) -> Option<&'static str> {
    hover_capable.then_some("0 1px 3px rgb(0 0 0 / 30%)")
}

/// An emote image's block size: the giant size only for the emote a
/// viewer enlarged with Bits.
pub fn emote_block_px(giant: bool) -> f64 {
    if giant {
        GIANT_EMOTE_BLOCK_PX
    } else {
        EMOTE_BLOCK_PX
    }
}

/// The accent color of an accented message by its kind. Primary and
/// highlighted messages share the theme accent; muted moderator
/// notices get no bar or background at all, so they return `None`.
pub fn accent_color(kind: &str) -> Option<&'static str> {
    match kind {
        "accent-primary" | "highlighted" => Some("var(--accent-color)"),
        "accent-blue" => Some("#00a8e8"),
        "accent-green" => Some("#00b36b"),
        "accent-orange" => Some("#f08c00"),
        "accent-purple" => Some("#9146ff"),
        _ => None,
    }
}

/// Block padding of an accented message: muted notices collapse it
/// to zero along with their border and background.
pub fn accented_padding_block_px(muted: bool) -> f64 {
    if muted {
        0.0
    } else {
        ACCENTED_PADDING_BLOCK_PX
    }
}

/// Whether message text is italic: deleted messages, the deleted
/// reply-parent text, and `/me` action messages are.
pub fn message_italic(deleted: bool, action: bool) -> bool {
    deleted || action
}

/// The reply-parent line's cursor and block-end margin: clickable
/// normally, inert with no bottom margin inside a thread.
pub fn reply_parent_cursor(in_thread: bool) -> &'static str {
    if in_thread {
        "auto"
    } else {
        "pointer"
    }
}

pub fn reply_parent_margin_block_end_px(in_thread: bool) -> f64 {
    if in_thread {
        0.0
    } else {
        CONTENT_MARGIN_BLOCK_END_PX
    }
}

/// Notice text weight: notices are semibold, but a muted notice is
/// quiet italic normal-weight secondary text; labels are secondary.
pub fn notice_font_weight(muted: bool) -> u32 {
    if muted {
        400
    } else {
        600
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_name_gap_stays_on_the_ui_side() {
        assert_eq!(channel_name_padding_px(false), (0.0, 5.0));
        assert_eq!(channel_name_padding_px(true), (5.0, 0.0));
    }

    #[test]
    fn names_underline_only_on_hover_or_focus() {
        assert_eq!(name_text_decoration(false, false), None);
        assert_eq!(name_text_decoration(true, false), Some("underline"));
        assert_eq!(name_text_decoration(false, true), Some("underline"));
    }

    #[test]
    fn reply_button_visibility_follows_hover_capability() {
        assert_eq!(reply_button_opacity(true, false, false), 0.0);
        assert_eq!(reply_button_opacity(true, true, false), 1.0);
        assert_eq!(reply_button_opacity(true, false, true), 1.0);
        assert_eq!(reply_button_opacity(false, false, false), 0.7);
        assert_eq!(comment_padding_inline_end_px(false, true), 30.0);
        assert_eq!(comment_padding_inline_end_px(false, false), 0.0);
        assert_eq!(comment_padding_inline_end_px(true, true), 0.0);
        assert!(reply_button_shadow(true).is_some());
        assert_eq!(reply_button_shadow(false), None);
    }

    #[test]
    fn emote_sizes_and_accent_colors() {
        assert_eq!(emote_block_px(false), 28.0);
        assert_eq!(emote_block_px(true), 112.0);
        assert_eq!(accent_color("highlighted"), accent_color("accent-primary"));
        assert_eq!(accent_color("accent-purple"), Some("#9146ff"));
        assert_eq!(accent_color("accent-muted"), None);
        assert_eq!(accent_color("plain"), None);
        assert_eq!(accented_padding_block_px(true), 0.0);
        assert_eq!(accented_padding_block_px(false), 2.0);
    }

    #[test]
    fn deleted_action_and_thread_rules() {
        assert!(message_italic(true, false));
        assert!(message_italic(false, true));
        assert!(!message_italic(false, false));
        assert_eq!(reply_parent_cursor(true), "auto");
        assert_eq!(reply_parent_cursor(false), "pointer");
        assert_eq!(reply_parent_margin_block_end_px(true), 0.0);
        assert_eq!(notice_font_weight(true), 400);
        assert_eq!(notice_font_weight(false), 600);
    }
}
