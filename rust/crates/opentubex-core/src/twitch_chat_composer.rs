//! Pure text rules of
//! `src/renderer/views/ExternalMedia/TwitchChatComposer.vue`:
//! emote tokenizing, single-line cleanup, fitting text within the
//! length cap, and the undo history that replaces the browser's.
//!
//! Caller boundary: the content-editable DOM, selection ranges,
//! clipboard and drag events, input-method composition, and Vue
//! reactivity stay with the caller. Offsets and lengths here are
//! UTF-16 code units, as in the source's string indexes.

/// The states to undo to. Rebuilding the content breaks the
/// browser's own undo.
pub const MAX_HISTORY: usize = 100;
pub const EMOTE_CLASS: &str = "twitchComposerEmote";
pub const EMOTE_IMAGE_CLASS: &str = "twitchComposerEmoteImage";
pub const EMOTE_NAME_CLASS: &str = "twitchComposerEmoteName";
pub const EMOTE_IMAGE_REFERRER_POLICY: &str = "no-referrer";
pub const EMOTE_IMAGE_DECODING: &str = "async";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

impl TextRange {
    pub const fn caret(offset: usize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    pub fn is_collapsed(self) -> bool {
        self.start == self.end
    }
}

/// Length in UTF-16 code units, the source's string length.
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// JavaScript `\s`: ASCII whitespace plus the Unicode space
/// separators and line/paragraph separators.
pub fn is_js_whitespace(character: char) -> bool {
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

/// Reading the editor back: non-breaking spaces and line breaks
/// become plain spaces.
pub fn normalize_read_text(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{a0}' | '\r' | '\n' => ' ',
            character => character,
        })
        .collect()
}

/// Chat messages have no line breaks: each run becomes one space.
pub fn to_single_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_break = false;
    for character in text.chars() {
        if matches!(character, '\r' | '\n') {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
        } else {
            out.push(character);
            in_break = false;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token<'a> {
    Text(String),
    Emote {
        name: &'a str,
        src: &'a str,
        srcset: Option<&'a str>,
    },
}

/// Splits text into plain runs and emote images. A word names an
/// emote only when it exactly matches one, is not whitespace, and
/// is not the word being typed (`typing_end` is its end offset, or
/// -1): it stays text until complete, as it may name an emote on
/// the way. Adjacent plain parts merge into one run.
pub fn tokenize<'a>(
    text: &'a str,
    emotes: &[(&'a str, &'a str, Option<&'a str>)],
    typing_end: i64,
) -> Vec<Token<'a>> {
    let mut tokens: Vec<Token<'a>> = Vec::new();
    let mut position = 0i64;
    let mut start = 0usize;
    let mut parts: Vec<&'a str> = Vec::new();
    let mut in_whitespace = None;
    for (index, character) in text.char_indices() {
        let whitespace = is_js_whitespace(character);
        match in_whitespace {
            None => in_whitespace = Some(whitespace),
            Some(current) if current != whitespace => {
                parts.push(&text[start..index]);
                start = index;
                in_whitespace = Some(whitespace);
            }
            _ => {}
        }
    }
    if start < text.len() {
        parts.push(&text[start..]);
    }
    for part in parts {
        position += utf16_len(part) as i64;
        let emote = if part.chars().next().is_some_and(is_js_whitespace) || position == typing_end {
            None
        } else {
            emotes.iter().find(|(name, _, _)| *name == part)
        };
        match emote {
            Some((name, src, srcset)) => tokens.push(Token::Emote {
                name,
                src,
                srcset: *srcset,
            }),
            None => match tokens.last_mut() {
                Some(Token::Text(run)) => run.push_str(part),
                _ => tokens.push(Token::Text(part.to_string())),
            },
        }
    }
    tokens
}

/// Truncates to the length cap in UTF-16 units, on a character
/// boundary, and clamps the selection into what remains.
pub fn clamp_to_maxlength(
    text: &str,
    selection: TextRange,
    maxlength: usize,
) -> (String, TextRange) {
    if utf16_len(text) <= maxlength {
        return (text.to_string(), selection);
    }
    let mut units = 0usize;
    let mut end = 0usize;
    for (index, character) in text.char_indices() {
        if units + character.len_utf16() > maxlength {
            break;
        }
        units += character.len_utf16();
        end = index + character.len_utf8();
    }
    let truncated = &text[..end];
    let length = utf16_len(truncated);
    (
        truncated.to_string(),
        TextRange {
            start: selection.start.min(length),
            end: selection.end.min(length),
        },
    )
}

/// Where the word being typed ends: the caret, when typing with a
/// collapsed selection; otherwise -1, so every complete word can
/// show its emote.
pub fn typing_end(typing: bool, selection: TextRange) -> i64 {
    if typing && selection.is_collapsed() {
        selection.end as i64
    } else {
        -1
    }
}

/// The text an insertion may add in place of the selection: as
/// much of the single-line text as fits within the cap, in whole
/// characters. `None` when nothing fits and nothing is selected,
/// so the caller leaves the editor untouched; replacing a
/// selection with nothing still counts.
pub fn fitting_insertion(
    current_length: usize,
    selection: TextRange,
    text: &str,
    maxlength: usize,
) -> Option<String> {
    let room =
        maxlength as i64 - (current_length as i64 - (selection.end - selection.start) as i64);
    let mut fitting = String::new();
    let mut fitting_units = 0i64;
    for character in to_single_line(text).chars() {
        let units = character.len_utf16() as i64;
        if fitting_units + units > room {
            break;
        }
        fitting_units += units;
        fitting.push(character);
    }
    if fitting.is_empty() && selection.is_collapsed() {
        None
    } else {
        Some(fitting)
    }
}

/// Whether a typed insertion must go through the fitting path
/// instead of the browser: it holds a line break, or it would pass
/// the length cap.
pub fn needs_fitting_insertion(
    data: &str,
    current_length: usize,
    selection: TextRange,
    maxlength: usize,
) -> bool {
    data.contains(['\r', '\n'])
        || current_length - (selection.end - selection.start) + utf16_len(data) > maxlength
}

/// Whether replacing a range with an insertion stays within the
/// cap. Like an emote, a mention that would not fit is left out,
/// as sending would cut it.
pub fn replacement_fits(
    current_length: usize,
    start: usize,
    end: usize,
    insertion: &str,
    maxlength: usize,
) -> bool {
    current_length - (end - start) + utf16_len(insertion) <= maxlength
}

/// The insertion for text added at the selection, optionally as a
/// word separated from the text around it. `None` when it would
/// not fit within the cap. As in the source, a word insertion
/// always gains a trailing space unless whitespace already follows,
/// even at the end of the text.
pub fn word_insertion(
    current: &str,
    selection: TextRange,
    text: &str,
    as_word: bool,
    maxlength: usize,
) -> Option<String> {
    let mut insertion = text.to_string();
    if as_word {
        let before = char_before_utf16_offset(current, selection.start);
        if selection.start > 0 && !before.is_some_and(is_js_whitespace) {
            insertion = format!(" {insertion}");
        }
        let after = char_at_utf16_offset(current, selection.end);
        if !after.is_some_and(is_js_whitespace) {
            insertion.push(' ');
        }
    }
    replacement_fits(
        utf16_len(current),
        selection.start,
        selection.end,
        &insertion,
        maxlength,
    )
    .then_some(insertion)
}

fn char_at_utf16_offset(text: &str, offset: usize) -> Option<char> {
    let mut units = 0usize;
    for character in text.chars() {
        if units == offset {
            return Some(character);
        }
        units += character.len_utf16();
    }
    None
}

fn char_before_utf16_offset(text: &str, offset: usize) -> Option<char> {
    let mut units = 0usize;
    let mut previous = None;
    for character in text.chars() {
        if units >= offset {
            break;
        }
        previous = Some(character);
        units += character.len_utf16();
    }
    previous
}

/// The selected text, for copying emote names the browser would
/// leave out. Offsets are UTF-16 units on character boundaries.
pub fn selected_text(text: &str, selection: TextRange) -> String {
    let mut out = String::new();
    let mut units = 0usize;
    for character in text.chars() {
        let next = units + character.len_utf16();
        if units >= selection.start && next <= selection.end {
            out.push(character);
        }
        units = next;
    }
    out
}

/// Sending needs an enabled box with text in it.
pub fn can_send(disabled: bool, text: &str) -> bool {
    !disabled && !text.is_empty()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeforeInputAction {
    Undo,
    Redo,
    /// Styles and line breaks have no place in a chat message.
    Prevent,
    /// Check the typed text against the cap before it lands.
    CheckFitting,
    /// Let the browser edit; the input handler syncs afterwards.
    Pass,
}

/// What a `beforeinput` event needs. An input method undoes and
/// composes its own text, so composing events pass through.
pub fn before_input_action(input_type: &str, is_composing: bool) -> BeforeInputAction {
    if input_type == "historyUndo" && !is_composing {
        BeforeInputAction::Undo
    } else if input_type == "historyRedo" && !is_composing {
        BeforeInputAction::Redo
    } else if input_type.starts_with("format")
        || input_type == "insertParagraph"
        || input_type == "insertLineBreak"
    {
        BeforeInputAction::Prevent
    } else if matches!(input_type, "insertText" | "insertReplacementText") && !is_composing {
        BeforeInputAction::CheckFitting
    } else {
        BeforeInputAction::Pass
    }
}

/// The history step a keydown asks for: Ctrl/Cmd+Z undoes,
/// Ctrl/Cmd+Shift+Z and Ctrl/Cmd+Y redo. Alt or composing keys
/// pass through to the caller.
pub fn history_step_for_key(
    ctrl_or_meta: bool,
    alt: bool,
    shift: bool,
    key: &str,
    is_composing: bool,
) -> Option<i64> {
    if !ctrl_or_meta || alt || is_composing {
        return None;
    }
    match key.to_ascii_lowercase().as_str() {
        "y" => Some(1),
        "z" => Some(if shift { 1 } else { -1 }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryState {
    pub text: String,
    pub selection: TextRange,
}

/// The undo history. A run of edits of one kind joins into a
/// single step: typing without whitespace, or deleting, continuing
/// where the last edit left the caret.
#[derive(Debug, Clone)]
pub struct ComposerHistory {
    states: Vec<HistoryState>,
    index: usize,
    last_edit_type: Option<String>,
    last_edit_caret: i64,
}

impl Default for ComposerHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl ComposerHistory {
    pub fn new() -> Self {
        Self {
            states: vec![HistoryState {
                text: String::new(),
                selection: TextRange::caret(0),
            }],
            index: 0,
            last_edit_type: None,
            last_edit_caret: -1,
        }
    }

    /// Records the text after an edit. `edit_type` is the input
    /// event's type, or `None` for a programmatic replacement,
    /// which is always its own step; `data` is the typed text.
    pub fn record(
        &mut self,
        text: &str,
        selection: TextRange,
        edit_type: Option<&str>,
        data: Option<&str>,
    ) {
        if self.states[self.index].text == text {
            self.states[self.index].selection = selection;
            return;
        }
        self.states.truncate(self.index + 1);
        // A run continues where the last edit left the caret, so
        // moving it starts a new step.
        let removed = utf16_len(&self.states[self.index].text) as i64 - utf16_len(text) as i64;
        let caret = selection.end as i64;
        let continues = if edit_type == Some("insertText") {
            caret - data.map_or(0, utf16_len) as i64 == self.last_edit_caret
        } else {
            caret == self.last_edit_caret || caret == self.last_edit_caret - removed
        };
        let joins = edit_type.is_some()
            && edit_type.map(str::to_string) == self.last_edit_type
            && self.index > 0
            && continues
            && (edit_type.is_some_and(|kind| kind.starts_with("delete"))
                || (edit_type == Some("insertText")
                    && !data.unwrap_or("").chars().any(is_js_whitespace)));
        self.last_edit_caret = caret;
        let state = HistoryState {
            text: text.to_string(),
            selection,
        };
        if joins {
            self.states[self.index] = state;
        } else {
            self.states.push(state);
            if self.states.len() > MAX_HISTORY {
                self.states.remove(0);
            }
            self.index = self.states.len() - 1;
        }
        self.last_edit_type = edit_type.map(str::to_string);
    }

    /// Steps -1 to undo or 1 to redo, returning the state to show,
    /// or `None` at either end.
    pub fn step(&mut self, step: i64) -> Option<HistoryState> {
        let target = self.index as i64 + step;
        if target < 0 || target as usize >= self.states.len() {
            return None;
        }
        self.index = target as usize;
        self.last_edit_type = None;
        Some(self.states[self.index].clone())
    }

    /// Emptying the box, as after sending, starts its history over.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    pub fn current(&self) -> &HistoryState {
        &self.states[self.index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_cleanup() {
        assert_eq!(normalize_read_text("a\u{a0}b\rc\nd"), "a b c d");
        assert_eq!(to_single_line("a\r\n\r\nb\nc"), "a b c");
        assert_eq!(utf16_len("a\u{1f600}b"), 4);
        assert!(is_js_whitespace('\u{3000}'));
        assert!(!is_js_whitespace('a'));
    }

    #[test]
    fn tokenizing_emotes() {
        let emotes = [
            ("Wave", "wave.png", Some("wave@2x.png")),
            ("Dance", "d.png", None),
        ];
        let tokens = tokenize("hi Wave ! Dance", &emotes, -1);
        assert_eq!(
            tokens,
            vec![
                Token::Text("hi ".to_string()),
                Token::Emote {
                    name: "Wave",
                    src: "wave.png",
                    srcset: Some("wave@2x.png"),
                },
                Token::Text(" ! ".to_string()),
                Token::Emote {
                    name: "Dance",
                    src: "d.png",
                    srcset: None,
                },
            ]
        );
        // The word being typed stays text until it is complete.
        assert_eq!(
            tokenize("hi Wave", &emotes, 7),
            vec![Token::Text("hi Wave".to_string())]
        );
        assert_eq!(
            tokenize("Wavey Wave", &emotes, -1).len(),
            2,
            "only exact words match"
        );
        assert!(tokenize("", &emotes, -1).is_empty());
    }

    #[test]
    fn clamping_and_typing_end() {
        let (text, selection) = clamp_to_maxlength("abcdef", TextRange { start: 2, end: 6 }, 4);
        assert_eq!(text, "abcd");
        assert_eq!(selection, TextRange { start: 2, end: 4 });
        let (text, _) = clamp_to_maxlength("a\u{1f600}b", TextRange::caret(4), 2);
        assert_eq!(text, "a");
        assert_eq!(typing_end(true, TextRange::caret(5)), 5);
        assert_eq!(typing_end(true, TextRange { start: 1, end: 5 }), -1);
        assert_eq!(typing_end(false, TextRange::caret(5)), -1);
    }

    #[test]
    fn fitting_insertions() {
        assert_eq!(
            fitting_insertion(3, TextRange::caret(3), "hello\nworld", 8).as_deref(),
            Some("hello")
        );
        assert_eq!(fitting_insertion(8, TextRange::caret(8), "x", 8), None);
        assert_eq!(
            fitting_insertion(8, TextRange { start: 6, end: 8 }, "xyz", 8).as_deref(),
            Some("xy")
        );
        assert_eq!(
            fitting_insertion(8, TextRange { start: 6, end: 8 }, "", 8).as_deref(),
            Some("")
        );
        // Whole characters only, never half a surrogate pair.
        assert_eq!(
            fitting_insertion(0, TextRange::caret(0), "\u{1f600}\u{1f600}", 3).as_deref(),
            Some("\u{1f600}")
        );
        assert!(needs_fitting_insertion("a\nb", 0, TextRange::caret(0), 500));
        assert!(needs_fitting_insertion(
            "abc",
            498,
            TextRange::caret(498),
            500
        ));
        assert!(!needs_fitting_insertion(
            "ab",
            498,
            TextRange::caret(498),
            500
        ));
        assert!(replacement_fits(10, 2, 5, "abcd", 11));
        assert!(!replacement_fits(10, 2, 5, "abcde", 11));
    }

    #[test]
    fn word_insertions() {
        assert_eq!(
            word_insertion("hi there", TextRange::caret(2), "Wave", true, 500).as_deref(),
            Some(" Wave")
        );
        assert_eq!(
            word_insertion("hi", TextRange::caret(2), "Wave", true, 500).as_deref(),
            Some(" Wave ")
        );
        assert_eq!(
            word_insertion("hi ", TextRange::caret(3), "Wave", true, 500).as_deref(),
            Some("Wave ")
        );
        assert_eq!(
            word_insertion("hi", TextRange::caret(2), "Wave", false, 500).as_deref(),
            Some("Wave")
        );
        assert_eq!(
            word_insertion("hi", TextRange::caret(2), "Wave", true, 5),
            None
        );
    }

    #[test]
    fn selection_and_send() {
        assert_eq!(
            selected_text("hi Wave !", TextRange { start: 3, end: 7 }),
            "Wave"
        );
        assert!(can_send(false, "hi"));
        assert!(!can_send(true, "hi"));
        assert!(!can_send(false, ""));
    }

    #[test]
    fn input_and_key_actions() {
        assert_eq!(
            before_input_action("historyUndo", false),
            BeforeInputAction::Undo
        );
        assert_eq!(
            before_input_action("historyUndo", true),
            BeforeInputAction::Pass
        );
        assert_eq!(
            before_input_action("historyRedo", false),
            BeforeInputAction::Redo
        );
        assert_eq!(
            before_input_action("formatBold", false),
            BeforeInputAction::Prevent
        );
        assert_eq!(
            before_input_action("insertParagraph", false),
            BeforeInputAction::Prevent
        );
        assert_eq!(
            before_input_action("insertText", false),
            BeforeInputAction::CheckFitting
        );
        assert_eq!(
            before_input_action("insertText", true),
            BeforeInputAction::Pass
        );
        assert_eq!(
            before_input_action("deleteContentBackward", false),
            BeforeInputAction::Pass
        );
        assert_eq!(
            history_step_for_key(true, false, false, "z", false),
            Some(-1)
        );
        assert_eq!(history_step_for_key(true, false, true, "Z", false), Some(1));
        assert_eq!(
            history_step_for_key(true, false, false, "y", false),
            Some(1)
        );
        assert_eq!(history_step_for_key(true, true, false, "z", false), None);
        assert_eq!(history_step_for_key(true, false, false, "z", true), None);
        assert_eq!(history_step_for_key(false, false, false, "z", false), None);
    }

    #[test]
    fn history_joins_typing_runs() {
        let mut history = ComposerHistory::new();
        history.record("h", TextRange::caret(1), Some("insertText"), Some("h"));
        history.record("hi", TextRange::caret(2), Some("insertText"), Some("i"));
        assert_eq!(history.state_count(), 2, "one step for the run");
        history.record("hi ", TextRange::caret(3), Some("insertText"), Some(" "));
        assert_eq!(history.state_count(), 3, "whitespace starts a new step");
        // Typing on from the space joins its step, replacing it.
        history.record("hi t", TextRange::caret(4), Some("insertText"), Some("t"));
        assert_eq!(history.state_count(), 3);
        assert_eq!(history.step(-1).unwrap().text, "hi");
        assert_eq!(history.step(-1).unwrap().text, "");
        assert_eq!(history.step(-1), None);
        assert_eq!(history.step(1).unwrap().text, "hi");
        // A new edit after undo drops the redo states.
        history.record("hi!", TextRange::caret(3), None, None);
        assert_eq!(history.step(1), None);
        assert_eq!(history.current().text, "hi!");
    }

    #[test]
    fn history_joins_deletes_and_caps() {
        let mut history = ComposerHistory::new();
        history.record("abc", TextRange::caret(3), None, None);
        history.record(
            "ab",
            TextRange::caret(2),
            Some("deleteContentBackward"),
            None,
        );
        history.record(
            "a",
            TextRange::caret(1),
            Some("deleteContentBackward"),
            None,
        );
        assert_eq!(history.state_count(), 3);
        assert_eq!(history.step(-1).unwrap().text, "abc");
        history.clear();
        assert_eq!(history.state_count(), 1);
        assert_eq!(history.current().text, "");
        for index in 0..150 {
            history.record(&format!("text{index}"), TextRange::caret(0), None, None);
        }
        assert_eq!(history.state_count(), MAX_HISTORY);
    }
}
