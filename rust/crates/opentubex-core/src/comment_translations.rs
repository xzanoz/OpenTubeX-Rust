//! Port of `src/renderer/helpers/comment-translations.js`: the pure
//! decisions around comment and description translation.
//!
//! Caller boundary: the language detector (worker or direct `eld` import),
//! the translation request, timers, and Autolinker stay with the caller.
//! It runs detections and translations, and linkifies the escaped text
//! when [`format_comment_translation`] says a link may be present. The
//! language detection itself is ported in `comment_language_detection`.
//! `None` mirrors a JS `null`/`undefined` value.

pub const LIKELY_TEXT_LANGUAGE_KEY: &str = "likely-text-language";
pub const MAX_AUTOMATIC_TRANSLATIONS: usize = 2;
pub const AUTOMATIC_TRANSLATION_TURN_MS: f64 = 30_000.0;
pub const NO_TRANSLATION_ERROR: &str = "YouTube did not return a comment translation";
pub const NO_TEXT_TRANSLATION_ERROR: &str = "YouTube did not return a translation";
pub const DETECTION_CANCELLED_ERROR: &str = "Language detection was cancelled";
pub const WORKER_FAILED_ERROR: &str = "Comment language detection worker failed";

/// Where a detection runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectorRoute {
    Worker,
    Direct,
}

pub fn detector_route(worker_available: bool) -> DetectorRoute {
    if worker_available {
        DetectorRoute::Worker
    } else {
        DetectorRoute::Direct
    }
}

/// A cancelled detection offers nothing: only `true` offers translation.
pub fn should_offer(worker_result: Option<bool>) -> bool {
    worker_result == Some(true)
}

/// Whether text is in an unreadable language; a cancelled detection
/// decides nothing and rejects.
pub fn unreadable_result(worker_result: Option<bool>) -> Result<bool, &'static str> {
    worker_result.ok_or(DETECTION_CANCELLED_ERROR)
}

/// The detected language; a cancelled detection rejects.
pub fn detected_language(worker_result: Option<String>) -> Result<String, &'static str> {
    worker_result.ok_or(DETECTION_CANCELLED_ERROR)
}

/// What a worker message settles its pending detection with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectionSettlement {
    Reject(String),
    Language(String),
    Available(bool),
}

/// A message from the detector worker, as the caller read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerMessage {
    pub id: u64,
    /// A truthy `data.error`.
    pub error: Option<String>,
    /// `data.language` when it is a string.
    pub language: Option<String>,
    /// `data.available === true`.
    pub available: bool,
}

/// The pending detections of the worker, by id. Ids count up from 1 and
/// are never reused, even after the worker is terminated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingDetections {
    next_id: u64,
    pending: Vec<u64>,
}

impl PendingDetections {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a detection and returns the id to post with it.
    pub fn register(&mut self) -> u64 {
        self.next_id += 1;
        self.pending.push(self.next_id);
        self.next_id
    }

    pub fn is_pending(&self, id: u64) -> bool {
        self.pending.contains(&id)
    }

    /// Settles one detection from a worker message; `None` when the id
    /// is unknown, as the original ignores such messages.
    pub fn settle(&mut self, message: &WorkerMessage) -> Option<DetectionSettlement> {
        let at = self.pending.iter().position(|id| *id == message.id)?;
        self.pending.remove(at);
        Some(if let Some(error) = &message.error {
            DetectionSettlement::Reject(error.clone())
        } else if let Some(language) = &message.language {
            DetectionSettlement::Language(language.clone())
        } else {
            DetectionSettlement::Available(message.available)
        })
    }

    /// The worker failed: every pending detection rejects with the
    /// worker's message, or the fallback when it had none.
    pub fn fail_all(&mut self, message: Option<&str>) -> Vec<(u64, String)> {
        let error = message
            .filter(|message| !message.is_empty())
            .unwrap_or(WORKER_FAILED_ERROR)
            .to_string();
        self.pending
            .drain(..)
            .map(|id| (id, error.clone()))
            .collect()
    }

    /// The detector was terminated: every pending detection resolves
    /// with `null`, which callers read as cancelled.
    pub fn terminate(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.pending)
    }
}

/// The automatic-translation turn queue: at most
/// [`MAX_AUTOMATIC_TRANSLATIONS`] run at once, the rest wait in order.
/// A finished translation hands its slot to the next one, so the running
/// count only drops when nobody is waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutomaticTranslationQueue {
    running: usize,
    queued: usize,
}

impl AutomaticTranslationQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a new automatic translation runs now or waits its turn.
    /// The caller checks `is_wanted` again when the turn comes, and
    /// gives a stalled turn up after [`AUTOMATIC_TRANSLATION_TURN_MS`].
    pub fn arrive(&mut self) -> bool {
        if self.running >= MAX_AUTOMATIC_TRANSLATIONS {
            self.queued += 1;
            false
        } else {
            self.running += 1;
            true
        }
    }

    /// One running translation finished. Returns whether a queued one
    /// takes its slot (and must be woken).
    pub fn finish(&mut self) -> bool {
        if self.queued > 0 {
            self.queued -= 1;
            true
        } else {
            self.running = self.running.saturating_sub(1);
            false
        }
    }

    pub fn running(&self) -> usize {
        self.running
    }

    pub fn queued(&self) -> usize {
        self.queued
    }
}

/// The text sent for translation, kept separate from the rendered HTML:
/// the runs' texts joined, missing ones contributing nothing.
pub fn comment_translation_source(runs: &[Option<&str>]) -> String {
    runs.iter().map(|run| run.unwrap_or("")).collect()
}

fn is_js_whitespace(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// Punctuation (`\p{P}`) as far as the standard library can tell: ASCII
/// punctuation minus the symbols among it, plus the common Unicode
/// punctuation blocks.
fn is_punctuation(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation() && !"$+<=>^`|~".contains(c);
    }
    matches!(c,
        '\u{00a1}' | '\u{00ab}' | '\u{00b7}' | '\u{00bb}' | '\u{00bf}'
        | '\u{037e}' | '\u{0387}' | '\u{055a}'..='\u{055f}' | '\u{0589}'
        | '\u{05be}' | '\u{05c0}' | '\u{05c3}' | '\u{05c6}' | '\u{05f3}' | '\u{05f4}'
        | '\u{0609}'..='\u{060d}' | '\u{061b}' | '\u{061e}' | '\u{061f}'
        | '\u{066a}'..='\u{066d}' | '\u{06d4}' | '\u{0700}'..='\u{070d}'
        | '\u{07f7}'..='\u{07f9}' | '\u{0830}'..='\u{083e}' | '\u{085e}'
        | '\u{0964}' | '\u{0965}' | '\u{0970}' | '\u{09fd}' | '\u{0a76}'
        | '\u{0af0}' | '\u{0c77}' | '\u{0c84}' | '\u{0df4}' | '\u{0e4f}'
        | '\u{0e5a}' | '\u{0e5b}' | '\u{0f04}'..='\u{0f12}' | '\u{0f3a}'..='\u{0f3d}'
        | '\u{0f85}' | '\u{0fd0}'..='\u{0fd4}' | '\u{0fd9}' | '\u{0fda}'
        | '\u{104a}'..='\u{104f}' | '\u{10fb}' | '\u{1360}'..='\u{1368}'
        | '\u{1400}' | '\u{166d}' | '\u{166e}' | '\u{169b}' | '\u{169c}'
        | '\u{16eb}'..='\u{16ed}' | '\u{1735}' | '\u{1736}' | '\u{17d4}'..='\u{17d6}'
        | '\u{17d8}'..='\u{17da}' | '\u{1800}'..='\u{180a}' | '\u{180f}'
        | '\u{1944}' | '\u{1945}' | '\u{19de}' | '\u{19df}' | '\u{1a1e}' | '\u{1a1f}'
        | '\u{1aa0}'..='\u{1aa6}' | '\u{1aa8}'..='\u{1aad}' | '\u{1b5a}'..='\u{1b60}'
        | '\u{1bfc}'..='\u{1bff}' | '\u{1c3b}'..='\u{1c3f}' | '\u{1c7e}' | '\u{1c7f}'
        | '\u{1cc0}'..='\u{1cc7}' | '\u{1cd3}' | '\u{2010}'..='\u{2027}'
        | '\u{2030}'..='\u{2043}' | '\u{2045}'..='\u{2051}' | '\u{2053}'..='\u{205e}'
        | '\u{207d}' | '\u{207e}' | '\u{208d}' | '\u{208e}' | '\u{2308}'..='\u{230b}'
        | '\u{2329}' | '\u{232a}' | '\u{2768}'..='\u{2775}' | '\u{27c5}' | '\u{27c6}'
        | '\u{27e6}'..='\u{27ef}' | '\u{2983}'..='\u{2998}' | '\u{29d8}'..='\u{29db}'
        | '\u{29fc}' | '\u{29fd}' | '\u{2cf9}'..='\u{2cfc}' | '\u{2cfe}' | '\u{2cff}'
        | '\u{2d70}' | '\u{2e00}'..='\u{2e2e}' | '\u{2e30}'..='\u{2e5d}'
        | '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{301f}'
        | '\u{3030}' | '\u{303d}' | '\u{30a0}' | '\u{30fb}' | '\u{a4fe}' | '\u{a4ff}'
        | '\u{a60d}'..='\u{a60f}' | '\u{a673}' | '\u{a67e}' | '\u{a6f2}'..='\u{a6f7}'
        | '\u{a874}'..='\u{a877}' | '\u{a8ce}' | '\u{a8cf}' | '\u{a8f8}'..='\u{a8fa}'
        | '\u{a8fc}' | '\u{a92e}' | '\u{a95f}' | '\u{a9c1}'..='\u{a9cd}' | '\u{a9de}'
        | '\u{a9df}' | '\u{aa5c}'..='\u{aa5f}' | '\u{aa77}'..='\u{aa79}'
        | '\u{aa7a}' | '\u{aa7b}' | '\u{aa7c}' | '\u{aade}' | '\u{aadf}'
        | '\u{aaeb}'..='\u{aaed}' | '\u{aaf0}' | '\u{aaf1}' | '\u{abeb}'
        | '\u{fd3e}' | '\u{fd3f}' | '\u{fe10}'..='\u{fe19}' | '\u{fe30}'..='\u{fe32}'
        | '\u{fe35}'..='\u{fe44}' | '\u{fe47}' | '\u{fe48}' | '\u{fe4d}'..='\u{fe4f}'
        | '\u{fe50}'..='\u{fe52}' | '\u{fe54}'..='\u{fe57}' | '\u{fe59}'..='\u{fe5f}'
        | '\u{fe60}'..='\u{fe61}' | '\u{fe63}'..='\u{fe66}' | '\u{fe68}'
        | '\u{fe6a}' | '\u{fe6b}' | '\u{ff01}'..='\u{ff03}' | '\u{ff05}'..='\u{ff0a}'
        | '\u{ff0c}'..='\u{ff0f}' | '\u{ff1a}' | '\u{ff1b}' | '\u{ff1f}' | '\u{ff20}'
        | '\u{ff3b}'..='\u{ff3d}' | '\u{ff3f}' | '\u{ff5b}' | '\u{ff5d}'
        | '\u{ff5f}'..='\u{ff65}')
}

/// Combining marks (`\p{M}`) the standard library's alphabetic check
/// misses, such as the Devanagari virama many scripts need.
fn is_mark(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036f}' | '\u{0483}'..='\u{0489}'
        | '\u{0591}'..='\u{05bd}' | '\u{05bf}' | '\u{05c1}' | '\u{05c2}'
        | '\u{05c4}'..='\u{05c7}' | '\u{0610}'..='\u{061a}'
        | '\u{064b}'..='\u{065f}' | '\u{0670}' | '\u{06d6}'..='\u{06dc}'
        | '\u{06df}'..='\u{06e4}' | '\u{06e7}' | '\u{06e8}' | '\u{06ea}'..='\u{06ed}'
        | '\u{0900}'..='\u{0dff}' | '\u{0e31}' | '\u{0e34}'..='\u{0e3a}'
        | '\u{0e47}'..='\u{0e4e}' | '\u{0eb1}' | '\u{0eb4}'..='\u{0eb9}'
        | '\u{0ebb}' | '\u{0ebc}' | '\u{0ec8}'..='\u{0ecd}'
        | '\u{1ab0}'..='\u{1ace}' | '\u{1dca}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20f0}' | '\u{fe00}'..='\u{fe0f}'
        | '\u{fe20}'..='\u{fe2f}')
}

/// InnerTube rejects emoji and other symbols with HTTP 400. What stays is
/// letters, marks, numbers, punctuation and separators; line breaks
/// become spaces so words on separate lines stay separate.
pub fn sanitize_comment_translation_source(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            if is_js_whitespace(c) {
                Some(' ')
            } else if c.is_alphanumeric() || is_punctuation(c) || is_mark(c) {
                Some(c)
            } else {
                None
            }
        })
        .collect()
}

/// What a translation request sends, or the error it fails with before
/// sending: a source that sanitizes to nothing is formatted as the
/// (missing) translation, which throws.
pub fn prepare_comment_translation(text: &str) -> Result<String, &'static str> {
    let source = sanitize_comment_translation_source(text);
    if source.trim().is_empty() {
        Err(NO_TRANSLATION_ERROR)
    } else {
        Ok(source)
    }
}

/// Translated text escaped for the comment renderer, and whether
/// Autolinker could find a link in it (the caller then linkifies).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormattedTranslation {
    pub escaped: String,
    pub might_contain_autolink: bool,
}

/// Whether Autolinker could find a URL, email or phone number in `text`:
/// one of `.@:+`, or at least seven digits in any grouping. The same
/// check `descriptionLinks.js` makes before linkifying.
fn might_contain_autolink(text: &str) -> bool {
    text.contains(['.', '@', ':', '+']) || text.chars().filter(|c| c.is_ascii_digit()).count() >= 7
}

/// Escapes translated text before links are added and it reaches the
/// comment renderer. A missing or blank translation is an error.
pub fn format_comment_translation(
    translated_text: Option<&str>,
) -> Result<FormattedTranslation, &'static str> {
    let translated_text = translated_text
        .filter(|text| !text.trim().is_empty())
        .ok_or(NO_TRANSLATION_ERROR)?;
    let mut escaped = String::with_capacity(translated_text.len());
    for c in translated_text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            c => escaped.push(c),
        }
    }
    Ok(FormattedTranslation {
        might_contain_autolink: might_contain_autolink(&escaped),
        escaped,
    })
}

fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{303f}' | '\u{3040}'..='\u{30ff}'
        | '\u{3100}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}' | '\u{a960}'..='\u{a97f}' | '\u{ac00}'..='\u{d7af}'
        | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}'
        | '\u{20000}'..='\u{2fa1f}')
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A URL at `chars[start..]`, as the original's pattern matches it:
/// `https://`, `http://` or `www.` at a word boundary, then everything
/// up to whitespace or CJK text, without sentence punctuation at the end.
/// Returns its length in chars.
fn url_at(chars: &[char], start: usize) -> Option<usize> {
    if start > 0 && is_word_char(chars[start - 1]) {
        return None;
    }
    let rest: String = chars[start..]
        .iter()
        .take(8)
        .collect::<String>()
        .to_lowercase();
    let prefix = ["https://", "http://", "www."]
        .iter()
        .find(|prefix| rest.starts_with(**prefix))?;
    let mut end = start + prefix.len();
    while end < chars.len() && !is_js_whitespace(chars[end]) && !is_cjk(chars[end]) {
        end += 1;
    }
    // The last character may not be sentence punctuation; the pattern
    // backtracks until it isn't, but never into the prefix alone.
    while end > start + prefix.len()
        && matches!(
            chars[end - 1],
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | ')' | ']'
        )
    {
        end -= 1;
    }
    if end == start + prefix.len() {
        // `www.` still needs one more character; a bare scheme does not
        // match either, as the pattern's last character class is required.
        return None;
    }
    Some(end - start)
}

/// An email address at `chars[start..]`: `[\w.+-]+@[\w-]+(\.[\w-]+)+`.
fn email_at(chars: &[char], start: usize) -> Option<usize> {
    let mut at = start;
    while at < chars.len() && (is_word_char(chars[at]) || matches!(chars[at], '.' | '+' | '-')) {
        at += 1;
    }
    if at == start || at >= chars.len() || chars[at] != '@' {
        return None;
    }
    let mut end = at + 1;
    let domain_start = end;
    while end < chars.len() && (is_word_char(chars[end]) || chars[end] == '-') {
        end += 1;
    }
    if end == domain_start {
        return None;
    }
    let mut groups = 0;
    loop {
        if end < chars.len() && chars[end] == '.' {
            let mut group_end = end + 1;
            while group_end < chars.len()
                && (is_word_char(chars[group_end]) || chars[group_end] == '-')
            {
                group_end += 1;
            }
            if group_end > end + 1 {
                groups += 1;
                end = group_end;
                continue;
            }
        }
        break;
    }
    if groups == 0 {
        None
    } else {
        Some(end - start)
    }
}

/// A `#hashtag` or `@handle` at `chars[start..]`, not preceded by a
/// letter, number or underscore. Sentence punctuation after it stays
/// outside, as do trailing dots and dashes.
fn tag_at(chars: &[char], start: usize) -> Option<usize> {
    if !matches!(chars[start], '#' | '@') {
        return None;
    }
    if start > 0 {
        let before = chars[start - 1];
        if before.is_alphanumeric() || before == '_' {
            return None;
        }
    }
    let mut end = start + 1;
    if end >= chars.len() || !(chars[end].is_alphanumeric() || chars[end] == '_') {
        return None;
    }
    end += 1;
    let mut last_word = end;
    while end < chars.len()
        && (chars[end].is_alphanumeric() || matches!(chars[end], '_' | '.' | '-'))
    {
        end += 1;
        if chars[end - 1].is_alphanumeric() || chars[end - 1] == '_' {
            last_word = end;
        }
    }
    Some(last_word - start)
}

/// The protected token at `chars[start..]`, in the original's alternation
/// order: URL, email, hashtag or handle.
fn protected_token_at(chars: &[char], start: usize) -> Option<usize> {
    url_at(chars, start)
        .or_else(|| email_at(chars, start))
        .or_else(|| tag_at(chars, start))
}

fn protect_tokens(line: &str, tokens: &mut Vec<String>) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(len) = protected_token_at(&chars, i) {
            let token: String = chars[i..i + len].iter().collect();
            out.push_str(&format!("{{{}}}", tokens.len()));
            tokens.push(token);
            i += len;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Replaces a protected word with a placeholder, also when punctuation
/// such as `Kappa!` follows or precedes it. Emotes with punctuation in
/// their names, such as `D:`, match as a whole first.
fn protect_word(word: &str, protected_words: &[&str], tokens: &mut Vec<String>) -> String {
    let placeholder = |tokens: &mut Vec<String>, token: &str| {
        let placeholder = format!("{{{}}}", tokens.len());
        tokens.push(token.to_string());
        placeholder
    };
    if protected_words.contains(&word) {
        return placeholder(tokens, word);
    }
    let before_len = word
        .chars()
        .take_while(|c| is_punctuation(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let after_len = word[before_len..]
        .chars()
        .rev()
        .take_while(|c| is_punctuation(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let core = &word[before_len..word.len() - after_len];
    if core != word && protected_words.contains(&core) {
        format!(
            "{}{}{}",
            &word[..before_len],
            placeholder(tokens, core),
            &word[word.len() - after_len..]
        )
    } else {
        word.to_string()
    }
}

fn protect_words(line: &str, protected_words: &[&str], tokens: &mut Vec<String>) -> String {
    // Split keeping the whitespace runs, like `split(/(\s+)/)`.
    let mut out = String::new();
    let mut word = String::new();
    let mut in_space = false;
    for c in line.chars() {
        let space = is_js_whitespace(c);
        if space != in_space && !word.is_empty() {
            out.push_str(&if in_space {
                word.clone()
            } else {
                protect_word(&word, protected_words, tokens)
            });
            word.clear();
        }
        in_space = space;
        word.push(c);
    }
    if !word.is_empty() {
        out.push_str(&if in_space {
            word
        } else {
            protect_word(&word, protected_words, tokens)
        });
    }
    out
}

/// A multiline text prepared for translation: the lines to send joined by
/// newlines, and what [`finish_layout_translation`] needs to put the
/// answer back into the original layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedLayout {
    lines: Vec<String>,
    line_indexes: Vec<usize>,
    sources: Vec<String>,
    tokens: Vec<String>,
    protect: bool,
}

impl PreparedLayout {
    /// The newline-separated lines to send for translation.
    pub fn source(&self) -> String {
        self.sources.join("\n")
    }

    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }
}

/// Prepares multiline text, such as a description, for translation:
/// blank lines stay behind, and links, hashtags, handles and protected
/// words become numbered placeholders the service keeps in place. Text
/// that already contains placeholders is sent as is. `None` when there
/// is nothing to translate, and the original text stands.
pub fn prepare_layout_translation(text: &str, protected_words: &[&str]) -> Option<PreparedLayout> {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    let line_indexes: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, _)| index)
        .collect();
    if line_indexes.is_empty() {
        return None;
    }
    let protect = !contains_placeholder(text);
    let mut tokens = Vec::new();
    let sources = line_indexes
        .iter()
        .map(|index| {
            let line = lines[*index].trim();
            if !protect {
                return line.to_string();
            }
            let protected_line = protect_tokens(line, &mut tokens);
            if protected_words.is_empty() {
                protected_line
            } else {
                protect_words(&protected_line, protected_words, &mut tokens)
            }
        })
        .collect();
    Some(PreparedLayout {
        lines,
        line_indexes,
        sources,
        tokens,
        protect,
    })
}

fn contains_placeholder(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars
        .windows(3)
        .any(|window| window[0] == '{' && window[1].is_ascii_digit() && window[2] == '}')
        || {
            // Longer numbers: `{12}`.
            let mut i = 0;
            let mut found = false;
            while i < chars.len() {
                if chars[i] == '{' {
                    let mut j = i + 1;
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }
                    if j > i + 1 && j < chars.len() && chars[j] == '}' {
                        found = true;
                        break;
                    }
                }
                i += 1;
            }
            found
        }
}

/// Puts a translation back into the prepared layout: blank lines return
/// unless the translation merged or split lines, placeholders become
/// their tokens again, and tokens the translation dropped are added at
/// the end rather than lost.
pub fn finish_layout_translation(
    prepared: &PreparedLayout,
    translated: &str,
) -> Result<String, &'static str> {
    let translated = translated.trim();
    if translated.is_empty() {
        return Err(NO_TEXT_TRANSLATION_ERROR);
    }
    let translated_lines: Vec<&str> = translated
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut result = if translated_lines.len() == prepared.sources.len() {
        let mut lines = prepared.lines.clone();
        for (index, line_index) in prepared.line_indexes.iter().enumerate() {
            let indent_len = lines[*line_index]
                .chars()
                .take_while(|c| is_js_whitespace(*c))
                .map(char::len_utf8)
                .sum::<usize>();
            let indent = lines[*line_index][..indent_len].to_string();
            lines[*line_index] = format!("{indent}{}", translated_lines[index]);
        }
        lines.join("\n")
    } else {
        translated.to_string()
    };
    if !prepared.protect {
        return Ok(result);
    }
    let mut restored = vec![false; prepared.tokens.len()];
    result = restore_placeholders(&result, &prepared.tokens, &mut restored);
    let dropped: Vec<&str> = prepared
        .tokens
        .iter()
        .enumerate()
        .filter(|(index, _)| !restored[*index])
        .map(|(_, token)| token.as_str())
        .collect();
    if dropped.is_empty() {
        Ok(result)
    } else {
        Ok(format!("{result} {}", dropped.join(" ")))
    }
}

fn restore_placeholders(text: &str, tokens: &[String], restored: &mut [bool]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && chars[j] == '}' {
                let index: usize = chars[i + 1..j]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .unwrap_or(usize::MAX);
                if let Some(token) = tokens.get(index) {
                    restored[index] = true;
                    out.push_str(token);
                    // Keep words the translation attached directly, as in
                    // Japanese, out of the link.
                    if chars
                        .get(j + 1)
                        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
                    {
                        out.push(' ');
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_a_translation_with_sanitized_text() {
        assert_eq!(
            prepare_comment_translation("Danke 💗\nनमस्ते").unwrap(),
            "Danke  नमस्ते"
        );
        assert_eq!(sanitize_comment_translation_source("a$b+c=d"), "abcd");
        assert_eq!(
            sanitize_comment_translation_source("hi, there!"),
            "hi, there!"
        );
        assert_eq!(
            prepare_comment_translation("💗💗"),
            Err(NO_TRANSLATION_ERROR)
        );
        assert_eq!(
            comment_translation_source(&[Some("Hello "), None, Some("world")]),
            "Hello world"
        );
    }

    #[test]
    fn escapes_translated_markup_and_marks_links() {
        let formatted =
            format_comment_translation(Some("<script>alert(1)</script> https://example.com"))
                .unwrap();
        assert!(!formatted.escaped.contains("<script>"));
        assert!(formatted
            .escaped
            .contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(formatted.might_contain_autolink);
        let plain = format_comment_translation(Some("Thanks \"friend\"")).unwrap();
        assert_eq!(plain.escaped, "Thanks &quot;friend&quot;");
        assert!(!plain.might_contain_autolink);
        assert_eq!(format_comment_translation(None), Err(NO_TRANSLATION_ERROR));
        assert_eq!(
            format_comment_translation(Some("  ")),
            Err(NO_TRANSLATION_ERROR)
        );
    }

    #[test]
    fn translates_descriptions_line_by_line_keeping_blank_lines_and_links() {
        let prepared = prepare_layout_translation(
            "Hallo zusammen!\n\n0:00 Einleitung\nRezept: https://example.com/über-uns. #brot @kanal\n",
            &[],
        )
        .unwrap();
        assert_eq!(
            prepared.source(),
            "Hallo zusammen!\n0:00 Einleitung\nRezept: {0}. {1} {2}"
        );
        // The service adds blank lines.
        let translated = finish_layout_translation(
            &prepared,
            "Hello everyone!\n\n0:00 Introduction\n\nRecipe: {0}. {1} {2}",
        )
        .unwrap();
        assert_eq!(
            translated,
            "Hello everyone!\n\n0:00 Introduction\nRecipe: https://example.com/über-uns. #brot @kanal\n"
        );
    }

    #[test]
    fn restores_links_the_translation_moved_or_attached_words_to() {
        let prepared = prepare_layout_translation(
            "Folge @kanal und vergleiche https://example.com/a mit https://example.com/b",
            &[],
        )
        .unwrap();
        let translated =
            finish_layout_translation(&prepared, "{0}をフォローして、{2}と{1}を比較してください。")
                .unwrap();
        assert_eq!(
            translated,
            "@kanal をフォローして、https://example.com/b とhttps://example.com/a を比較してください。"
        );
    }

    #[test]
    fn ends_urls_before_japanese_text_that_follows_them() {
        let prepared =
            prepare_layout_translation("詳しくは https://example.com/helpをご覧ください。", &[])
                .unwrap();
        assert_eq!(prepared.source(), "詳しくは {0}をご覧ください。");
    }

    #[test]
    fn keeps_merged_lines_and_the_links_the_translation_dropped() {
        let prepared = prepare_layout_translation(
            "Erste Zeile #eins\nzweite Zeile https://example.com/a",
            &[],
        )
        .unwrap();
        let translated =
            finish_layout_translation(&prepared, "First line {0}, second line").unwrap();
        assert_eq!(
            translated,
            "First line #eins, second line https://example.com/a"
        );
        assert_eq!(
            finish_layout_translation(&prepared, " "),
            Err(NO_TEXT_TRANSLATION_ERROR)
        );
    }

    #[test]
    fn protected_words_and_existing_placeholders() {
        let prepared =
            prepare_layout_translation("Kappa! D: mail me at a.b@example.com", &["Kappa", "D:"])
                .unwrap();
        assert_eq!(prepared.source(), "{1}! {2} mail me at {0}");
        let translated = finish_layout_translation(&prepared, "{1}! {2} write to {0}").unwrap();
        assert_eq!(translated, "Kappa! D: write to a.b@example.com");

        // Text that already contains placeholders is sent as is.
        let prepared = prepare_layout_translation("See {0} and https://example.com", &[]).unwrap();
        assert_eq!(prepared.source(), "See {0} and https://example.com");
        assert_eq!(
            finish_layout_translation(&prepared, "Siehe {0}").unwrap(),
            "Siehe {0}"
        );
        assert!(prepare_layout_translation("\n  \n", &[]).is_none());
    }

    #[test]
    fn automatic_translations_run_two_at_a_time() {
        let mut queue = AutomaticTranslationQueue::new();
        assert!(queue.arrive());
        assert!(queue.arrive());
        assert!(!queue.arrive());
        assert!(!queue.arrive());
        // A finished translation hands its slot to the next one.
        assert!(queue.finish());
        assert_eq!(queue.running(), 2);
        assert!(queue.finish());
        assert!(!queue.finish());
        assert!(!queue.finish());
        assert_eq!(queue.running(), 0);
        // The slots are free again.
        assert!(queue.arrive());
    }

    #[test]
    fn pending_detections_settle_fail_and_terminate() {
        let mut pending = PendingDetections::new();
        let first = pending.register();
        let second = pending.register();
        assert_eq!((first, second), (1, 2));
        assert_eq!(
            pending.settle(&WorkerMessage {
                id: first,
                language: Some("de".to_string()),
                ..Default::default()
            }),
            Some(DetectionSettlement::Language("de".to_string()))
        );
        assert_eq!(
            pending.settle(&WorkerMessage {
                id: 99,
                available: true,
                ..Default::default()
            }),
            None
        );
        assert_eq!(
            pending.settle(&WorkerMessage {
                id: second,
                error: Some("boom".to_string()),
                available: true,
                ..Default::default()
            }),
            Some(DetectionSettlement::Reject("boom".to_string()))
        );

        let third = pending.register();
        assert_eq!(pending.terminate(), vec![third]);
        // Ids keep counting after termination.
        let fourth = pending.register();
        assert_eq!(fourth, 4);
        assert_eq!(
            pending.fail_all(None),
            vec![(fourth, WORKER_FAILED_ERROR.to_string())]
        );
    }

    #[test]
    fn cancelled_detections_decide_nothing() {
        assert_eq!(detector_route(true), DetectorRoute::Worker);
        assert_eq!(detector_route(false), DetectorRoute::Direct);
        assert!(should_offer(Some(true)));
        assert!(!should_offer(Some(false)));
        assert!(!should_offer(None));
        assert_eq!(unreadable_result(Some(true)), Ok(true));
        assert_eq!(unreadable_result(None), Err(DETECTION_CANCELLED_ERROR));
        assert_eq!(
            detected_language(Some("ja".to_string())),
            Ok("ja".to_string())
        );
        assert_eq!(detected_language(None), Err(DETECTION_CANCELLED_ERROR));
    }
}
