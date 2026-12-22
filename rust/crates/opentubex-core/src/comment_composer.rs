//! Port of the pure decisions in
//! `src/renderer/components/CommentSection/CommentComposer.vue`: the
//! composer modes, when it can submit, the mention query and its
//! suggestions, the keyboard handling around mentions, and the
//! draft bookkeeping.
//!
//! Caller boundary: Vue rendering, the store, posting and editing
//! through the YouTube account API, toasts, focus and textarea
//! selection calls, `ResizeObserver`, profile switching, and i18n
//! stay with the caller, as do the `youTubeComments` helpers
//! (`findCommentMentions`, `getCommentSubmitText`,
//! `getCommentEditDraft`, `getRootCommentId`); their ranges, submit
//! text, and thread ID arrive as arguments. Text indices are UTF-16
//! code-unit offsets like JavaScript string indices, and the caret
//! is expected on a code-point boundary. Mention identity is an
//! opaque ID the caller assigns per mention object, because the
//! source compares mentions by object identity, not by value.

/// The comment field's maximum length.
pub const MAX_LENGTH: usize = 10_000;
/// How many mention suggestions show at most.
pub const MAX_SUGGESTIONS: usize = 6;
/// The longest mention query that still suggests, in code points.
pub const MAX_MENTION_QUERY: usize = 30;
/// Translation key of the top-level trigger and field label.
pub const ADD_COMMENT_KEY: &str = "YouTube Account.Add a comment";
/// Translation key of the reply field label.
pub const ADD_REPLY_KEY: &str = "YouTube Account.Add a reply";
/// Translation key of the edit field label.
pub const EDIT_COMMENT_KEY: &str = "YouTube Account.Edit Comment";
/// Translation key of the profile switcher.
pub const SWITCH_CHANNEL_KEY: &str = "YouTube Account.Switch Channel";
/// Translation key of the suggestions list label.
pub const MENTION_SUGGESTIONS_KEY: &str = "YouTube Account.Mention Suggestions";

/// What the composer is doing. Replies and edits open expanded from
/// their buttons; a new top-level comment starts as a single line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerMode {
    TopLevel,
    Reply,
    Edit,
}

pub fn composer_mode(has_parent: bool, has_edit_comment: bool) -> ComposerMode {
    if has_edit_comment {
        ComposerMode::Edit
    } else if has_parent {
        ComposerMode::Reply
    } else {
        ComposerMode::TopLevel
    }
}

impl ComposerMode {
    pub fn is_top_level(self) -> bool {
        self == ComposerMode::TopLevel
    }

    pub fn initially_expanded(self) -> bool {
        !self.is_top_level()
    }

    pub fn field_label_key(self) -> &'static str {
        match self {
            ComposerMode::TopLevel => ADD_COMMENT_KEY,
            ComposerMode::Reply => ADD_REPLY_KEY,
            ComposerMode::Edit => EDIT_COMMENT_KEY,
        }
    }

    pub fn field_icon(self) -> &'static str {
        match self {
            ComposerMode::TopLevel => "comment",
            ComposerMode::Reply => "reply",
            ComposerMode::Edit => "pen-to-square",
        }
    }

    pub fn submit_label_key(self) -> &'static str {
        match self {
            ComposerMode::TopLevel => "YouTube Account.Comment",
            ComposerMode::Reply => "YouTube Account.Reply",
            ComposerMode::Edit => "YouTube Account.Save",
        }
    }

    pub fn submit_icon(self) -> &'static str {
        match self {
            ComposerMode::TopLevel => "comment",
            ComposerMode::Reply => "reply",
            ComposerMode::Edit => "check",
        }
    }
}

/// A channel a comment mentions by its handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    pub handle: String,
    pub channel_id: String,
}

/// The starting draft for a reply or top-level comment: an initial
/// mention's handle plus a space, or empty. An edit's draft comes
/// from `getCommentEditDraft` in the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub mentions: Vec<Mention>,
}

pub fn initial_draft(initial_mention: Option<&Mention>) -> Draft {
    match initial_mention {
        Some(mention) => Draft {
            text: format!("{} ", mention.handle),
            mentions: vec![mention.clone()],
        },
        None => Draft {
            text: String::new(),
            mentions: Vec::new(),
        },
    }
}

/// JavaScript `\s` and `trim` whitespace, which includes the
/// zero-width no-break space Rust does not count as whitespace.
fn is_js_whitespace(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// JavaScript `String.prototype.trim`.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// Whether the submit button is enabled: not already posting, a
/// comment target exists, the text is not blank, and an edit actually
/// changes the submitted text.
pub fn can_submit(
    posting: bool,
    has_target: bool,
    text: &str,
    mode: ComposerMode,
    submit_text: &str,
    original_submit_text: &str,
) -> bool {
    !posting
        && has_target
        && !js_trim(text).is_empty()
        && (mode != ComposerMode::Edit || submit_text != original_submit_text)
}

/// A range of text, in UTF-16 code-unit offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

/// A mention found in the text, by its identity ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MentionRange {
    pub range: TextRange,
    pub mention_id: usize,
}

/// The mentions a submitted text actually uses, deduplicated in
/// first-use order, as the source's `Set` keeps them.
pub fn used_mention_ids(ranges: &[MentionRange]) -> Vec<usize> {
    let mut used = Vec::new();
    for range in ranges {
        if !used.contains(&range.mention_id) {
            used.push(range.mention_id);
        }
    }
    used
}

/// The profile switcher shows as a button only with more than one
/// profile to switch between, and disables while switching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarChrome {
    pub can_switch_profile: bool,
    pub is_button: bool,
    pub disabled: bool,
    pub has_menu: bool,
}

pub fn avatar_chrome(profile_count: usize, switching: bool) -> AvatarChrome {
    let can_switch = profile_count > 1;
    AvatarChrome {
        can_switch_profile: can_switch,
        is_button: can_switch,
        disabled: can_switch && switching,
        has_menu: can_switch,
    }
}

/// A profile as the switcher menu reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileEntry {
    pub name: String,
    pub handle: String,
    pub thumbnail: Option<String>,
}

/// One switcher menu entry. The handle is a second line so a long
/// one does not break off its last characters, and a missing
/// thumbnail becomes the empty icon with a fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileMenuItem {
    pub label: String,
    pub detail: String,
    pub icon: String,
    pub fallback_icon: &'static str,
    pub round_icon: bool,
    pub checked: bool,
    pub enabled: bool,
    /// Choosing it switches; the current profile does nothing.
    pub switches: bool,
}

pub fn profile_menu_items(
    profiles: &[ProfileEntry],
    selected_index: Option<usize>,
    switching: bool,
) -> Vec<ProfileMenuItem> {
    profiles
        .iter()
        .enumerate()
        .map(|(index, entry)| ProfileMenuItem {
            label: entry.name.clone(),
            detail: entry.handle.clone(),
            icon: entry.thumbnail.clone().unwrap_or_default(),
            fallback_icon: "circle-user",
            round_icon: true,
            checked: selected_index == Some(index),
            enabled: !switching,
            switches: selected_index != Some(index),
        })
        .collect()
}

/// The suggestions element IDs: the list, one option, and the CSS
/// anchor name, which keeps the `useId` colons as they are.
pub fn suggestions_anchor(suggestions_id: &str) -> String {
    format!("--mention-suggestions-{suggestions_id}")
}

pub fn suggestion_option_id(suggestions_id: &str, index: usize) -> String {
    format!("{suggestions_id}-{index}")
}

/// The field's suggestion ARIA attributes, present only while
/// suggestions show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestionAria {
    pub controls: Option<String>,
    pub active_descendant: Option<String>,
    pub anchor_name: Option<String>,
}

pub fn suggestion_aria(
    suggestions_id: &str,
    suggestion_count: usize,
    active_suggestion: usize,
) -> SuggestionAria {
    if suggestion_count == 0 {
        SuggestionAria {
            controls: None,
            active_descendant: None,
            anchor_name: None,
        }
    } else {
        SuggestionAria {
            controls: Some(suggestions_id.to_string()),
            active_descendant: Some(suggestion_option_id(suggestions_id, active_suggestion)),
            anchor_name: Some(suggestions_anchor(suggestions_id)),
        }
    }
}

/// A mention query being typed: where its `@` sits and the lowercased
/// text after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionQuery {
    pub start: usize,
    pub query: String,
}

/// Whether a character can sit right before a mention's `@`: anything
/// but a letter, mark, number, underscore, period, hyphen, middle
/// dot, or another `@`. Rust's alphabetic and alphanumeric classes
/// stand in for the Unicode categories, with the combining
/// diacriticals block counted as marks.
fn blocks_mention_start(character: char) -> bool {
    character.is_alphanumeric()
        || character.is_alphabetic()
        || matches!(character, '_' | '.' | '-' | '·' | '@')
        || ('\u{300}'..='\u{36f}').contains(&character)
}

/// The mention query ending at the caret, if any: an `@` followed by
/// at most 30 non-space, non-`@` code points, starting where a
/// mention may start, not dismissed with Escape, and not inside an
/// existing mention.
pub fn mention_query(
    text: &str,
    caret: usize,
    dismissed_query_start: i64,
    mention_ranges: &[TextRange],
) -> Option<MentionQuery> {
    // Code points before the caret, with their UTF-16 offsets.
    let mut prefix: Vec<(char, usize)> = Vec::new();
    let mut offset = 0;
    for character in text.chars() {
        if offset + character.len_utf16() > caret {
            break;
        }
        prefix.push((character, offset));
        offset += character.len_utf16();
    }
    let at = prefix
        .iter()
        .rposition(|(character, _)| *character == '@')?;
    let query_chars = &prefix[at + 1..];
    if query_chars.len() > MAX_MENTION_QUERY
        || query_chars
            .iter()
            .any(|(character, _)| is_js_whitespace(*character) || *character == '@')
    {
        return None;
    }
    let start = prefix[at].1;
    if at > 0 {
        let (before, _) = prefix[at - 1];
        // The source tests one UTF-16 unit before the `@`, so an
        // astral character reads as a lone surrogate and never
        // blocks, even when it is a letter.
        if before.len_utf16() == 1 && blocks_mention_start(before) {
            return None;
        }
    }
    if start as i64 == dismissed_query_start {
        return None;
    }
    if mention_ranges
        .iter()
        .any(|range| start >= range.start && start < range.end)
    {
        return None;
    }
    let query: String = query_chars
        .iter()
        .flat_map(|(character, _)| character.to_lowercase())
        .collect();
    Some(MentionQuery { start, query })
}

/// A channel the suggestions can offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionCandidate {
    pub handle: String,
    pub channel_id: String,
    pub thumbnail: String,
}

/// The suggestions for a query: candidates whose handle, without its
/// first character, contains the query, prefix matches first, at
/// most six. No query or an unfocused field suggests nothing; an
/// empty query matches everyone.
pub fn suggestions(
    candidates: &[MentionCandidate],
    query: Option<&str>,
    focused: bool,
) -> Vec<MentionCandidate> {
    let Some(query) = query else {
        return Vec::new();
    };
    if !focused {
        return Vec::new();
    }
    let body = |candidate: &MentionCandidate| {
        candidate
            .handle
            .chars()
            .skip(1)
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let matches: Vec<&MentionCandidate> = candidates
        .iter()
        .filter(|candidate| body(candidate).contains(query))
        .collect();
    matches
        .iter()
        .filter(|candidate| body(candidate).starts_with(query))
        .chain(
            matches
                .iter()
                .filter(|candidate| !body(candidate).starts_with(query)),
        )
        .take(MAX_SUGGESTIONS)
        .map(|candidate| (*candidate).clone())
        .collect()
}

/// The active suggestion after an arrow key, wrapping around. A new
/// suggestion list resets it to the first.
pub fn move_active_suggestion(active: usize, count: usize, down: bool) -> usize {
    if count == 0 {
        return active;
    }
    (active + if down { 1 } else { count - 1 }) % count
}

pub fn reset_active_suggestion() -> usize {
    0
}

/// Inserting a picked mention: the mention to add, unless its handle
/// is already picked, and the query text to replace with the handle
/// and a trailing space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertMention {
    pub add_mention: Option<Mention>,
    pub replace: TextRange,
    pub replacement: String,
}

pub fn insert_mention(
    has_textarea: bool,
    query: Option<&MentionQuery>,
    caret: usize,
    mentions: &[Mention],
    candidate: &MentionCandidate,
) -> Option<InsertMention> {
    let query = query?;
    if !has_textarea {
        return None;
    }
    let add_mention = if mentions
        .iter()
        .any(|mention| mention.handle == candidate.handle)
    {
        None
    } else {
        Some(Mention {
            handle: candidate.handle.clone(),
            channel_id: candidate.channel_id.clone(),
        })
    };
    Some(InsertMention {
        add_mention,
        replace: TextRange {
            start: query.start,
            end: caret,
        },
        replacement: format!("{} ", candidate.handle),
    })
}

/// The textarea selection, in UTF-16 offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub start: usize,
    pub end: usize,
}

/// The caret after it is read back: a collapsed caret inside a
/// mention snaps to its nearer edge, ties to the end, so the caret
/// skips over mentions. Otherwise the selection end is the caret.
pub fn caret_after_update(selection: Selection, mention_ranges: &[TextRange]) -> usize {
    if selection.start == selection.end {
        if let Some(range) = mention_ranges
            .iter()
            .find(|range| selection.start > range.start && selection.start < range.end)
        {
            return if selection.start - range.start < range.end - selection.start {
                range.start
            } else {
                range.end
            };
        }
    }
    selection.end
}

/// What a mention-aware key press does to the text or selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MentionKeyAction {
    None,
    /// A deletion over part of a mention first expands the selection
    /// to cover it whole; the key's default then deletes it, so the
    /// press itself is not prevented.
    ExpandSelection(TextRange),
    /// Deleting at a mention's edge removes the whole mention.
    DeleteRange(TextRange),
    /// An arrow at a mention's edge jumps to its other edge.
    MoveCaret(usize),
}

/// A key press as the composer reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent<'a> {
    pub key: &'a str,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
    pub composing: bool,
    pub is_textarea: bool,
}

impl KeyEvent<'_> {
    /// A plain key press in the textarea, no modifiers.
    pub fn plain(key: &str) -> KeyEvent<'_> {
        KeyEvent {
            key,
            ctrl_key: false,
            meta_key: false,
            shift_key: false,
            alt_key: false,
            composing: false,
            is_textarea: true,
        }
    }
}

/// The mention part of a key press. A selection deletion expands
/// over any mention it cuts, whatever the modifiers; a collapsed
/// caret needs no shift, alt, or meta, but ctrl still deletes a
/// whole mention while it keeps arrows word-wise.
pub fn mention_key(
    event: KeyEvent,
    selection: Selection,
    mention_ranges: &[TextRange],
) -> MentionKeyAction {
    if selection.start != selection.end && matches!(event.key, "Backspace" | "Delete") {
        let start = mention_ranges
            .iter()
            .find(|range| range.start < selection.start && range.end > selection.start)
            .map_or(selection.start, |range| range.start);
        let end = mention_ranges
            .iter()
            .find(|range| range.start < selection.end && range.end > selection.end)
            .map_or(selection.end, |range| range.end);
        return MentionKeyAction::ExpandSelection(TextRange { start, end });
    }
    if selection.start != selection.end || event.shift_key || event.alt_key || event.meta_key {
        return MentionKeyAction::None;
    }
    let at_end = mention_ranges
        .iter()
        .find(|range| range.end == selection.start);
    let at_start = mention_ranges
        .iter()
        .find(|range| range.start == selection.start);
    match event.key {
        "Backspace" => at_end.map_or(MentionKeyAction::None, |range| {
            MentionKeyAction::DeleteRange(*range)
        }),
        "Delete" => at_start.map_or(MentionKeyAction::None, |range| {
            MentionKeyAction::DeleteRange(*range)
        }),
        "ArrowLeft" if !event.ctrl_key => at_end.map_or(MentionKeyAction::None, |range| {
            MentionKeyAction::MoveCaret(range.start)
        }),
        "ArrowRight" if !event.ctrl_key => at_start.map_or(MentionKeyAction::None, |range| {
            MentionKeyAction::MoveCaret(range.end)
        }),
        _ => MentionKeyAction::None,
    }
}

/// What a key press in the field does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerKeyAction {
    /// Composition, or not the textarea: left alone.
    Ignore,
    /// Ctrl or Cmd with Enter submits, if it can.
    Submit,
    MoveActiveSuggestion {
        down: bool,
    },
    InsertActiveSuggestion,
    /// Escape dismisses the query at this start until it changes.
    DismissSuggestions {
        query_start: usize,
    },
    Mention(MentionKeyAction),
}

/// A key press and whether its default is prevented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComposerKeyPlan {
    pub action: ComposerKeyAction,
    pub prevent_default: bool,
}

/// The field's keydown handling. Suggestion keys come before mention
/// keys while suggestions show, and Enter or Tab picks one even with
/// ctrl or alt held, as long as shift is not.
pub fn handle_keydown(
    event: KeyEvent,
    suggestion_count: usize,
    mention_query_start: Option<usize>,
    selection: Selection,
    mention_ranges: &[TextRange],
) -> ComposerKeyPlan {
    if event.composing || !event.is_textarea {
        return ComposerKeyPlan {
            action: ComposerKeyAction::Ignore,
            prevent_default: false,
        };
    }
    if event.key == "Enter"
        && (event.ctrl_key || event.meta_key)
        && !event.shift_key
        && !event.alt_key
    {
        return ComposerKeyPlan {
            action: ComposerKeyAction::Submit,
            prevent_default: true,
        };
    }
    if suggestion_count > 0 {
        let action = match event.key {
            "ArrowDown" => Some(ComposerKeyAction::MoveActiveSuggestion { down: true }),
            "ArrowUp" => Some(ComposerKeyAction::MoveActiveSuggestion { down: false }),
            "Enter" | "Tab" if !event.shift_key => Some(ComposerKeyAction::InsertActiveSuggestion),
            "Escape" => mention_query_start
                .map(|query_start| ComposerKeyAction::DismissSuggestions { query_start }),
            _ => None,
        };
        if let Some(action) = action {
            return ComposerKeyPlan {
                action,
                prevent_default: true,
            };
        }
    }
    let action = mention_key(event, selection, mention_ranges);
    ComposerKeyPlan {
        action: ComposerKeyAction::Mention(action),
        prevent_default: matches!(
            action,
            MentionKeyAction::DeleteRange(_) | MentionKeyAction::MoveCaret(_)
        ),
    }
}

/// The mention bookkeeping after the text changes. `found` are the
/// mentions `findCommentMentions` located in the new text, by ID;
/// undo and redo may also restore removed ones, which a fresh edit
/// cannot. A handle typed again stays plain text until picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionBookkeeping {
    pub mentions: Vec<usize>,
    pub removed_mentions: Vec<usize>,
    pub dismissed_query_start: i64,
}

pub fn handle_input(
    value: &str,
    input_type: &str,
    mentions: &[usize],
    removed_mentions: &[usize],
    found: &[MentionRange],
    dismissed_query_start: i64,
) -> MentionBookkeeping {
    let restoring = matches!(input_type, "historyUndo" | "historyRedo");
    let candidates: Vec<usize> = if restoring {
        mentions.iter().chain(removed_mentions).copied().collect()
    } else {
        mentions.to_vec()
    };
    let kept: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|id| found.iter().any(|range| range.mention_id == *id))
        .collect();
    let (mentions, removed) = if kept == mentions {
        (mentions.to_vec(), removed_mentions.to_vec())
    } else {
        let mut removed: Vec<usize> = Vec::new();
        for id in removed_mentions.iter().chain(mentions) {
            if !removed.contains(id) && !kept.contains(id) {
                removed.push(*id);
            }
        }
        (kept, removed)
    };
    // A new `@` in place of a dismissed one suggests again.
    let dismissed = if char_at_utf16(value, dismissed_query_start) == Some('@') {
        dismissed_query_start
    } else {
        -1
    };
    MentionBookkeeping {
        mentions,
        removed_mentions: removed,
        dismissed_query_start: dismissed,
    }
}

fn char_at_utf16(text: &str, index: i64) -> Option<char> {
    let index = usize::try_from(index).ok()?;
    let mut offset = 0;
    for character in text.chars() {
        if offset == index {
            return Some(character);
        }
        offset += character.len_utf16();
        if offset > index {
            // Inside an astral character the source reads a lone
            // surrogate, which is not `@`.
            return None;
        }
    }
    None
}

/// Cancelling clears the draft, then collapses a top-level composer
/// or tells the parent a reply or edit is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelPlan {
    Collapse,
    EmitDone,
}

pub fn cancel(mode: ComposerMode) -> CancelPlan {
    if mode.is_top_level() {
        CancelPlan::Collapse
    } else {
        CancelPlan::EmitDone
    }
}

/// The cleared draft state, shared by cancel and a posted comment:
/// the top-level box stays for the next comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearedDraft {
    pub text_empty: bool,
    pub mentions_empty: bool,
    pub removed_mentions_empty: bool,
    pub dismissed_query_start: i64,
}

pub fn clear_draft() -> ClearedDraft {
    ClearedDraft {
        text_empty: true,
        mentions_empty: true,
        removed_mentions_empty: true,
        dismissed_query_start: -1,
    }
}

/// A posted reply's ID in loaded form: replies are
/// `parentId.replyId`, which a posted reply's ID may lack, so the
/// thread ID prefixes it unless it already contains a period.
pub fn posted_comment_id(thread_id: Option<&str>, created_id: &str) -> String {
    match thread_id {
        Some(thread) if !created_id.contains('.') => format!("{thread}.{created_id}"),
        _ => created_id.to_string(),
    }
}

/// What follows a successful post: clear the draft, collapse a
/// top-level composer, toast, and emit posted then done. An edit
/// toasts and emits done without clearing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmitSuccess {
    pub clear_draft: bool,
    pub collapse: bool,
    pub toast_key: &'static str,
    pub toast_icon: &'static str,
    pub emit_posted: bool,
    pub emit_done: bool,
}

pub fn submit_success(mode: ComposerMode) -> SubmitSuccess {
    match mode {
        ComposerMode::Edit => SubmitSuccess {
            clear_draft: false,
            collapse: false,
            toast_key: "YouTube Account.Comment Edited",
            toast_icon: "pen-to-square",
            emit_posted: false,
            emit_done: true,
        },
        ComposerMode::TopLevel | ComposerMode::Reply => SubmitSuccess {
            clear_draft: true,
            collapse: mode.is_top_level(),
            toast_key: if mode.is_top_level() {
                "YouTube Account.Comment Posted"
            } else {
                "YouTube Account.Reply Posted"
            },
            toast_icon: "comment",
            emit_posted: true,
            emit_done: true,
        },
    }
}

/// The failure toast's key by mode.
pub fn submit_failure_key(mode: ComposerMode) -> &'static str {
    match mode {
        ComposerMode::Edit => "YouTube Account.Edit Comment Failed",
        ComposerMode::TopLevel | ComposerMode::Reply => "YouTube Account.Comment Failed",
    }
}

/// The error text for a failure toast: the error's message, or the
/// error stringified when it has none.
pub fn error_text(message: Option<&str>, stringified: &str) -> String {
    message.unwrap_or(stringified).to_string()
}

/// The composer's height tracking: a shorter text shrinks the
/// auto-sized box and with it the comment list, which then clamps
/// its scroll. The last height updates either way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeightTracker {
    pub last_height: f64,
}

impl HeightTracker {
    pub fn resized(&mut self, height: f64) -> bool {
        let clamp = height < self.last_height;
        self.last_height = height;
        clamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(handle: &str) -> MentionCandidate {
        MentionCandidate {
            handle: handle.to_string(),
            channel_id: format!("id-{handle}"),
            thumbnail: String::new(),
        }
    }

    #[test]
    fn modes_and_their_labels() {
        assert_eq!(composer_mode(false, false), ComposerMode::TopLevel);
        assert_eq!(composer_mode(true, false), ComposerMode::Reply);
        assert_eq!(composer_mode(true, true), ComposerMode::Edit);
        assert!(!ComposerMode::TopLevel.initially_expanded());
        assert!(ComposerMode::Reply.initially_expanded());
        assert!(ComposerMode::Edit.initially_expanded());
        assert_eq!(ComposerMode::Edit.field_icon(), "pen-to-square");
        assert_eq!(
            ComposerMode::Reply.submit_label_key(),
            "YouTube Account.Reply"
        );
    }

    #[test]
    fn initial_draft_from_a_mention() {
        let mention = Mention {
            handle: "@alice".to_string(),
            channel_id: "a".to_string(),
        };
        let draft = initial_draft(Some(&mention));
        assert_eq!(draft.text, "@alice ");
        assert_eq!(draft.mentions, [mention]);
        assert_eq!(initial_draft(None).text, "");
        assert!(initial_draft(None).mentions.is_empty());
    }

    #[test]
    fn can_submit_needs_target_text_and_a_change() {
        assert!(can_submit(
            false,
            true,
            " hi ",
            ComposerMode::TopLevel,
            "hi",
            ""
        ));
        assert!(!can_submit(
            true,
            true,
            "hi",
            ComposerMode::TopLevel,
            "hi",
            ""
        ));
        assert!(!can_submit(
            false,
            false,
            "hi",
            ComposerMode::TopLevel,
            "hi",
            ""
        ));
        assert!(!can_submit(
            false,
            true,
            "  \u{feff} ",
            ComposerMode::TopLevel,
            "",
            ""
        ));
        assert!(!can_submit(
            false,
            true,
            "hi",
            ComposerMode::Edit,
            "hi",
            "hi"
        ));
        assert!(can_submit(
            false,
            true,
            "hi!",
            ComposerMode::Edit,
            "hi!",
            "hi"
        ));
        assert_eq!(js_trim("\u{a0}hi\u{3000}"), "hi");
    }

    #[test]
    fn used_mentions_deduplicate_in_order() {
        let ranges = [
            MentionRange {
                range: TextRange { start: 0, end: 2 },
                mention_id: 2,
            },
            MentionRange {
                range: TextRange { start: 3, end: 5 },
                mention_id: 1,
            },
            MentionRange {
                range: TextRange { start: 6, end: 8 },
                mention_id: 2,
            },
        ];
        assert_eq!(used_mention_ids(&ranges), [2, 1]);
        assert!(used_mention_ids(&[]).is_empty());
    }

    #[test]
    fn profile_switcher_chrome_and_items() {
        assert!(!avatar_chrome(1, false).is_button);
        assert!(avatar_chrome(2, false).is_button);
        assert!(avatar_chrome(2, true).disabled);
        assert!(!avatar_chrome(1, true).disabled);

        let profiles = vec![
            ProfileEntry {
                name: "One".to_string(),
                handle: "@one".to_string(),
                thumbnail: None,
            },
            ProfileEntry {
                name: "Two".to_string(),
                handle: "@two".to_string(),
                thumbnail: Some("https://x/t".to_string()),
            },
        ];
        let items = profile_menu_items(&profiles, Some(0), false);
        assert_eq!(items[0].icon, "");
        assert!(items[0].checked);
        assert!(!items[0].switches);
        assert_eq!(items[1].icon, "https://x/t");
        assert!(items[1].switches);
        assert!(items.iter().all(|item| item.enabled && item.round_icon));
        // With no selected profile every entry switches.
        assert!(profile_menu_items(&profiles, None, true)
            .iter()
            .all(|item| item.switches && !item.enabled && !item.checked));
    }

    #[test]
    fn suggestion_aria_only_while_showing() {
        let aria = suggestion_aria(":r0:", 3, 1);
        assert_eq!(aria.controls.as_deref(), Some(":r0:"));
        assert_eq!(aria.active_descendant.as_deref(), Some(":r0:-1"));
        assert_eq!(
            aria.anchor_name.as_deref(),
            Some("--mention-suggestions-:r0:")
        );
        assert_eq!(suggestion_aria(":r0:", 0, 0).controls, None);
    }

    #[test]
    fn mention_query_reads_back_from_the_caret() {
        let query = mention_query("hi @Al", 6, -1, &[]).expect("query");
        assert_eq!(query.start, 3);
        assert_eq!(query.query, "al");
        assert_eq!(mention_query("@", 1, -1, &[]).expect("query").query, "");
        assert_eq!(
            mention_query("hi @al there", 6, -1, &[])
                .expect("query")
                .query,
            "al"
        );
        assert_eq!(mention_query("no mention", 10, -1, &[]), None);
        assert_eq!(mention_query("hi @al ice", 10, -1, &[]), None);
    }

    #[test]
    fn mention_query_start_rules() {
        // After a word character, a period, or another @, no query.
        assert_eq!(mention_query("mail@al", 7, -1, &[]), None);
        assert_eq!(mention_query(".@al", 4, -1, &[]), None);
        assert_eq!(mention_query("@@al", 4, -1, &[]), None);
        assert_eq!(mention_query("-@al", 4, -1, &[]), None);
        // After punctuation or at the start, a query.
        assert!(mention_query("(@al", 4, -1, &[]).is_some());
        assert!(mention_query(" @al", 4, -1, &[]).is_some());
        // An astral letter before the @ reads as a lone surrogate in
        // the source and does not block.
        assert!(mention_query("\u{1d518}@al", 6, -1, &[]).is_some());
        // Dismissed, or inside an existing mention: no query.
        assert_eq!(mention_query(" @al", 4, 1, &[]), None);
        assert!(mention_query(" @al", 4, 0, &[]).is_some());
        let ranges = [TextRange { start: 1, end: 4 }];
        assert_eq!(mention_query(" @al", 4, -1, &ranges), None);
    }

    #[test]
    fn mention_query_length_limit() {
        let thirty = format!("@{}", "a".repeat(30));
        assert!(mention_query(&thirty, 31, -1, &[]).is_some());
        let thirty_one = format!("@{}", "a".repeat(31));
        assert_eq!(mention_query(&thirty_one, 32, -1, &[]), None);
        // A second @ restarts the query.
        let query = mention_query("@alice @bo", 10, -1, &[]).expect("query");
        assert_eq!(query.start, 7);
        assert_eq!(query.query, "bo");
    }

    #[test]
    fn suggestions_prefix_first_then_contains() {
        let candidates = vec![
            candidate("@xalice"),
            candidate("@alice"),
            candidate("@bob"),
            candidate("@alina"),
        ];
        let found = suggestions(&candidates, Some("al"), true);
        let handles: Vec<&str> = found.iter().map(|c| c.handle.as_str()).collect();
        assert_eq!(handles, ["@alice", "@alina", "@xalice"]);
        assert!(suggestions(&candidates, None, true).is_empty());
        assert!(suggestions(&candidates, Some("al"), false).is_empty());
        // An empty query matches everyone, prefix test included.
        assert_eq!(suggestions(&candidates, Some(""), true).len(), 4);
    }

    #[test]
    fn suggestions_cap_at_six() {
        let candidates: Vec<MentionCandidate> = (0..9)
            .map(|index| candidate(&format!("@al{index}")))
            .collect();
        assert_eq!(suggestions(&candidates, Some("al"), true).len(), 6);
        assert_eq!(move_active_suggestion(0, 3, true), 1);
        assert_eq!(move_active_suggestion(2, 3, true), 0);
        assert_eq!(move_active_suggestion(0, 3, false), 2);
        assert_eq!(reset_active_suggestion(), 0);
    }

    #[test]
    fn insert_mention_replaces_the_query() {
        let query = MentionQuery {
            start: 3,
            query: "al".to_string(),
        };
        let plan =
            insert_mention(true, Some(&query), 6, &[], &candidate("@alice")).expect("insert");
        assert_eq!(plan.replace, TextRange { start: 3, end: 6 });
        assert_eq!(plan.replacement, "@alice ");
        assert_eq!(plan.add_mention.expect("added").channel_id, "id-@alice");

        let existing = [Mention {
            handle: "@alice".to_string(),
            channel_id: "other".to_string(),
        }];
        let plan =
            insert_mention(true, Some(&query), 6, &existing, &candidate("@alice")).expect("insert");
        assert_eq!(plan.add_mention, None);
        assert_eq!(
            insert_mention(false, Some(&query), 6, &[], &candidate("@a")),
            None
        );
        assert_eq!(insert_mention(true, None, 6, &[], &candidate("@a")), None);
    }

    #[test]
    fn caret_snaps_out_of_mentions() {
        let ranges = [TextRange { start: 3, end: 9 }];
        let at = |position| Selection {
            start: position,
            end: position,
        };
        assert_eq!(caret_after_update(at(4), &ranges), 3);
        assert_eq!(caret_after_update(at(8), &ranges), 9);
        // The middle ties to the end.
        assert_eq!(caret_after_update(at(6), &ranges), 9);
        assert_eq!(caret_after_update(at(3), &ranges), 3);
        assert_eq!(caret_after_update(at(9), &ranges), 9);
        assert_eq!(
            caret_after_update(Selection { start: 4, end: 8 }, &ranges),
            8
        );
    }

    #[test]
    fn mention_key_deletes_and_jumps_whole_mentions() {
        let ranges = [TextRange { start: 3, end: 9 }];
        let at = |position| Selection {
            start: position,
            end: position,
        };
        assert_eq!(
            mention_key(KeyEvent::plain("Backspace"), at(9), &ranges),
            MentionKeyAction::DeleteRange(ranges[0])
        );
        assert_eq!(
            mention_key(KeyEvent::plain("Delete"), at(3), &ranges),
            MentionKeyAction::DeleteRange(ranges[0])
        );
        assert_eq!(
            mention_key(KeyEvent::plain("ArrowLeft"), at(9), &ranges),
            MentionKeyAction::MoveCaret(3)
        );
        assert_eq!(
            mention_key(KeyEvent::plain("ArrowRight"), at(3), &ranges),
            MentionKeyAction::MoveCaret(9)
        );
        assert_eq!(
            mention_key(KeyEvent::plain("Backspace"), at(5), &ranges),
            MentionKeyAction::None
        );
    }

    #[test]
    fn mention_key_modifier_rules() {
        let ranges = [TextRange { start: 3, end: 9 }];
        let at_end = Selection { start: 9, end: 9 };
        let mut event = KeyEvent::plain("Backspace");
        event.ctrl_key = true;
        // Ctrl still deletes the whole mention.
        assert_eq!(
            mention_key(event, at_end, &ranges),
            MentionKeyAction::DeleteRange(ranges[0])
        );
        let mut event = KeyEvent::plain("ArrowLeft");
        event.ctrl_key = true;
        assert_eq!(mention_key(event, at_end, &ranges), MentionKeyAction::None);
        let mut event = KeyEvent::plain("Backspace");
        event.shift_key = true;
        assert_eq!(mention_key(event, at_end, &ranges), MentionKeyAction::None);
        let mut event = KeyEvent::plain("Backspace");
        event.meta_key = true;
        assert_eq!(mention_key(event, at_end, &ranges), MentionKeyAction::None);
    }

    #[test]
    fn mention_key_expands_a_cutting_selection() {
        let ranges = [
            TextRange { start: 3, end: 9 },
            TextRange { start: 12, end: 18 },
        ];
        let selection = Selection { start: 5, end: 15 };
        assert_eq!(
            mention_key(KeyEvent::plain("Backspace"), selection, &ranges),
            MentionKeyAction::ExpandSelection(TextRange { start: 3, end: 18 })
        );
        // Even with shift held, the expansion happens.
        let mut event = KeyEvent::plain("Delete");
        event.shift_key = true;
        assert_eq!(
            mention_key(event, selection, &ranges),
            MentionKeyAction::ExpandSelection(TextRange { start: 3, end: 18 })
        );
        // A selection between mentions stays as it is.
        let between = Selection { start: 10, end: 11 };
        assert_eq!(
            mention_key(KeyEvent::plain("Backspace"), between, &ranges),
            MentionKeyAction::ExpandSelection(between_range(between))
        );
    }

    fn between_range(selection: Selection) -> TextRange {
        TextRange {
            start: selection.start,
            end: selection.end,
        }
    }

    #[test]
    fn keydown_submit_and_suggestion_keys() {
        let at = Selection { start: 0, end: 0 };
        let mut event = KeyEvent::plain("Enter");
        event.ctrl_key = true;
        let plan = handle_keydown(event, 0, None, at, &[]);
        assert_eq!(plan.action, ComposerKeyAction::Submit);
        assert!(plan.prevent_default);
        event.shift_key = true;
        assert_ne!(
            handle_keydown(event, 0, None, at, &[]).action,
            ComposerKeyAction::Submit
        );

        let plan = handle_keydown(KeyEvent::plain("ArrowDown"), 3, Some(1), at, &[]);
        assert_eq!(
            plan.action,
            ComposerKeyAction::MoveActiveSuggestion { down: true }
        );
        let plan = handle_keydown(KeyEvent::plain("Tab"), 3, Some(1), at, &[]);
        assert_eq!(plan.action, ComposerKeyAction::InsertActiveSuggestion);
        let mut event = KeyEvent::plain("Enter");
        event.alt_key = true;
        assert_eq!(
            handle_keydown(event, 3, Some(1), at, &[]).action,
            ComposerKeyAction::InsertActiveSuggestion
        );
        let plan = handle_keydown(KeyEvent::plain("Escape"), 3, Some(7), at, &[]);
        assert_eq!(
            plan.action,
            ComposerKeyAction::DismissSuggestions { query_start: 7 }
        );
        assert!(plan.prevent_default);
    }

    #[test]
    fn keydown_falls_through_to_mention_keys() {
        let ranges = [TextRange { start: 3, end: 9 }];
        let at_end = Selection { start: 9, end: 9 };
        // Shift+Enter does not pick a suggestion; it reaches the
        // mention handler, which ignores it.
        let mut event = KeyEvent::plain("Enter");
        event.shift_key = true;
        let plan = handle_keydown(event, 3, Some(1), at_end, &ranges);
        assert_eq!(
            plan.action,
            ComposerKeyAction::Mention(MentionKeyAction::None)
        );
        assert!(!plan.prevent_default);
        // Backspace at a mention's end deletes it, suggestions or not.
        let plan = handle_keydown(KeyEvent::plain("Backspace"), 3, Some(1), at_end, &ranges);
        assert_eq!(
            plan.action,
            ComposerKeyAction::Mention(MentionKeyAction::DeleteRange(ranges[0]))
        );
        assert!(plan.prevent_default);
        // Composition and other elements are left alone.
        let mut event = KeyEvent::plain("Enter");
        event.composing = true;
        event.ctrl_key = true;
        assert_eq!(
            handle_keydown(event, 0, None, at_end, &[]).action,
            ComposerKeyAction::Ignore
        );
        let mut event = KeyEvent::plain("Enter");
        event.is_textarea = false;
        assert_eq!(
            handle_keydown(event, 0, None, at_end, &[]).action,
            ComposerKeyAction::Ignore
        );
    }

    fn found(ids: &[usize]) -> Vec<MentionRange> {
        ids.iter()
            .map(|id| MentionRange {
                range: TextRange { start: 0, end: 1 },
                mention_id: *id,
            })
            .collect()
    }

    #[test]
    fn handle_input_drops_vanished_mentions() {
        let book = handle_input("@alice", "insertText", &[1, 2], &[], &found(&[1]), -1);
        assert_eq!(book.mentions, [1]);
        assert_eq!(book.removed_mentions, [2]);
        // Nothing vanished: bookkeeping is untouched.
        let book = handle_input("@alice", "insertText", &[1], &[2], &found(&[1]), -1);
        assert_eq!(book.mentions, [1]);
        assert_eq!(book.removed_mentions, [2]);
    }

    #[test]
    fn handle_input_undo_restores_removed_mentions() {
        let book = handle_input(
            "@alice @bob",
            "historyUndo",
            &[1],
            &[2],
            &found(&[1, 2]),
            -1,
        );
        assert_eq!(book.mentions, [1, 2]);
        assert!(book.removed_mentions.is_empty());
        // A fresh edit cannot bring a removed mention back, even
        // when its handle is in the text again.
        let book = handle_input("@alice @bob", "insertText", &[1], &[2], &found(&[1]), -1);
        assert_eq!(book.mentions, [1]);
        assert_eq!(book.removed_mentions, [2]);
    }

    #[test]
    fn handle_input_dismissed_query_resets() {
        // The dismissed @ is gone, so suggestions may return.
        let book = handle_input("hello", "insertText", &[], &[], &[], 1);
        assert_eq!(book.dismissed_query_start, -1);
        let book = handle_input(" @al", "insertText", &[], &[], &[], 1);
        assert_eq!(book.dismissed_query_start, 1);
        let book = handle_input(" @al", "insertText", &[], &[], &[], -1);
        assert_eq!(book.dismissed_query_start, -1);
    }

    #[test]
    fn cancel_clear_and_posted_id() {
        assert_eq!(cancel(ComposerMode::TopLevel), CancelPlan::Collapse);
        assert_eq!(cancel(ComposerMode::Reply), CancelPlan::EmitDone);
        assert_eq!(cancel(ComposerMode::Edit), CancelPlan::EmitDone);
        assert_eq!(clear_draft().dismissed_query_start, -1);
        assert_eq!(posted_comment_id(Some("root"), "reply1"), "root.reply1");
        assert_eq!(
            posted_comment_id(Some("root"), "root.reply1"),
            "root.reply1"
        );
        assert_eq!(posted_comment_id(None, "new1"), "new1");
    }

    #[test]
    fn submit_success_and_failure() {
        let top = submit_success(ComposerMode::TopLevel);
        assert!(top.clear_draft);
        assert!(top.collapse);
        assert!(top.emit_posted);
        assert!(top.emit_done);
        let reply = submit_success(ComposerMode::Reply);
        assert!(!reply.collapse);
        assert_eq!(reply.toast_key, "YouTube Account.Reply Posted");
        let edit = submit_success(ComposerMode::Edit);
        assert!(!edit.clear_draft);
        assert!(!edit.emit_posted);
        assert_eq!(edit.toast_icon, "pen-to-square");
        assert_eq!(
            submit_failure_key(ComposerMode::Edit),
            "YouTube Account.Edit Comment Failed"
        );
        assert_eq!(error_text(Some("boom"), "Error: boom"), "boom");
        assert_eq!(error_text(None, "undefined"), "undefined");
    }

    #[test]
    fn height_tracker_clamps_only_on_shrink() {
        let mut tracker = HeightTracker::default();
        assert!(!tracker.resized(100.0));
        assert!(!tracker.resized(120.0));
        assert!(tracker.resized(80.0));
        assert!(!tracker.resized(80.0));
        assert_eq!(tracker.last_height, 80.0);
    }
}
