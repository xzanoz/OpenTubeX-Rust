//! Port of the pure decisions in
//! `src/renderer/views/ExternalMedia/TwitchChatMessage.vue`, one
//! Twitch chat message: notices, reply parents, deleted messages,
//! message parts, and translations. The stylesheet geometry lives in
//! `twitch_chat_message_style`.
//!
//! Caller boundary: Vue rendering, the message data, translation
//! state, and emitting `reply`, `open-thread`, and `open-user` stay
//! with the caller. This module holds which classes and parts show,
//! and when a click may open a user or a thread.

/// The root classes of one message. `accented` is on when the
/// message carries an accent or is highlighted; the accent itself
/// adds an `accent-<name>` class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootClasses {
    pub mention: bool,
    pub deleted: bool,
    pub highlighted: bool,
    pub accented: bool,
}

pub fn root_classes(
    mention: bool,
    deleted: bool,
    highlighted: bool,
    accent: Option<&str>,
) -> RootClasses {
    RootClasses {
        mention,
        deleted,
        highlighted,
        accented: accent.is_some_and(|accent| !accent.is_empty()) || highlighted,
    }
}

/// The `accent-<name>` class, when the message has an accent.
pub fn accent_class(accent: Option<&str>) -> Option<String> {
    accent
        .filter(|accent| !accent.is_empty())
        .map(|accent| format!("accent-{accent}"))
}

/// Whether the message is marked translatable for the chat's
/// Translate button (`data-translatable` present or absent).
pub fn translatable_marked(can_translate: bool) -> bool {
    can_translate
}

/// Whether a notice line shows its timestamp: only when there is
/// one and the message content itself is not shown (the content
/// line carries its own timestamp then).
pub fn notice_timestamp_shown(has_timestamp: bool, show_content: bool) -> bool {
    has_timestamp && !show_content
}

/// The reply parent line: shown when the message answers another
/// message that is not the thread already open. In the chat it is a
/// button opening the thread; inside a thread it is plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyParent {
    Hidden,
    Button,
    Plain,
}

pub fn reply_parent(reply_id: Option<&str>, thread_id: Option<&str>) -> ReplyParent {
    match reply_id {
        None => ReplyParent::Hidden,
        Some(id) if Some(id) == thread_id => ReplyParent::Hidden,
        Some(_) if thread_id.is_none() => ReplyParent::Button,
        Some(_) => ReplyParent::Plain,
    }
}

/// Whether clicking the reply parent opens the thread: only the
/// button form does.
pub fn reply_parent_opens_thread(parent: ReplyParent) -> bool {
    parent == ReplyParent::Button
}

/// What the reply parent shows of the answered message: its text,
/// or the deleted placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyParentText {
    Text,
    DeletedPlaceholder,
}

pub fn reply_parent_text(reply_deleted: bool) -> ReplyParentText {
    if reply_deleted {
        ReplyParentText::DeletedPlaceholder
    } else {
        ReplyParentText::Text
    }
}

/// The message body: a deleted message first shows the reveal
/// toggle; once revealed (or never deleted) it shows its parsed
/// parts, or the plain text when there are no parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    DeletedToggle,
    PlainText,
    Parts,
}

pub fn body(deleted: bool, revealed: bool, has_parts: bool) -> Body {
    if deleted && !revealed {
        Body::DeletedToggle
    } else if has_parts {
        Body::Parts
    } else {
        Body::PlainText
    }
}

/// Whether the body takes the author's name color: action messages
/// (`/me`) do, plain ones do not.
pub fn body_colored(action: bool) -> bool {
    action
}

/// The translation line under the message. Like the original, the
/// translation of a deleted message shows only once revealed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationLine {
    Hidden,
    Loading,
    Shown,
}

pub fn translation_line(status: Option<&str>, deleted: bool, revealed: bool) -> TranslationLine {
    if deleted && !revealed {
        return TranslationLine::Hidden;
    }
    match status {
        Some("loading") => TranslationLine::Loading,
        Some("shown") => TranslationLine::Shown,
        _ => TranslationLine::Hidden,
    }
}

/// Whether clicking a name opens that user's card: only with a
/// login to open.
pub fn open_user_allowed(login: &str) -> bool {
    !login.is_empty()
}

/// The name a mention part opens the card with: the part text
/// without its leading `@`.
pub fn mention_name(part_text: &str) -> &str {
    part_text.strip_prefix('@').unwrap_or(part_text)
}

/// What a cheer part shows beside its image: the bit count when an
/// image loaded, the full text otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheerLabel {
    Bits,
    Text,
}

pub fn cheer_label(has_image: bool) -> CheerLabel {
    if has_image {
        CheerLabel::Bits
    } else {
        CheerLabel::Text
    }
}

/// Whether the reply button shows: only where the chat allows
/// replying.
pub fn reply_button_shown(can_reply: bool) -> bool {
    can_reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_classes_accent_or_highlight() {
        assert!(root_classes(false, false, true, None).accented);
        assert!(root_classes(false, false, false, Some("purple")).accented);
        assert!(!root_classes(true, true, false, Some("")).accented);
        assert_eq!(
            accent_class(Some("purple")).as_deref(),
            Some("accent-purple")
        );
        assert_eq!(accent_class(Some("")), None);
        assert_eq!(accent_class(None), None);
        assert!(translatable_marked(true));
        assert!(!translatable_marked(false));
    }

    #[test]
    fn notice_timestamp_only_without_content() {
        assert!(notice_timestamp_shown(true, false));
        assert!(!notice_timestamp_shown(true, true));
        assert!(!notice_timestamp_shown(false, false));
    }

    #[test]
    fn reply_parent_forms() {
        assert_eq!(reply_parent(None, None), ReplyParent::Hidden);
        assert_eq!(reply_parent(Some("1"), Some("1")), ReplyParent::Hidden);
        assert_eq!(reply_parent(Some("1"), None), ReplyParent::Button);
        assert_eq!(reply_parent(Some("1"), Some("2")), ReplyParent::Plain);
        assert!(reply_parent_opens_thread(ReplyParent::Button));
        assert!(!reply_parent_opens_thread(ReplyParent::Plain));
        assert_eq!(reply_parent_text(true), ReplyParentText::DeletedPlaceholder);
        assert_eq!(reply_parent_text(false), ReplyParentText::Text);
    }

    #[test]
    fn body_and_translation_wait_for_reveal() {
        assert_eq!(body(true, false, true), Body::DeletedToggle);
        assert_eq!(body(true, true, true), Body::Parts);
        assert_eq!(body(false, false, false), Body::PlainText);
        assert!(body_colored(true));
        assert!(!body_colored(false));
        assert_eq!(
            translation_line(Some("shown"), true, false),
            TranslationLine::Hidden
        );
        assert_eq!(
            translation_line(Some("shown"), true, true),
            TranslationLine::Shown
        );
        assert_eq!(
            translation_line(Some("loading"), false, false),
            TranslationLine::Loading
        );
        assert_eq!(
            translation_line(None, false, false),
            TranslationLine::Hidden
        );
    }

    #[test]
    fn names_and_cheers() {
        assert!(open_user_allowed("someone"));
        assert!(!open_user_allowed(""));
        assert_eq!(mention_name("@someone"), "someone");
        assert_eq!(mention_name("someone"), "someone");
        assert_eq!(cheer_label(true), CheerLabel::Bits);
        assert_eq!(cheer_label(false), CheerLabel::Text);
        assert!(reply_button_shown(true));
        assert!(!reply_button_shown(false));
    }
}
