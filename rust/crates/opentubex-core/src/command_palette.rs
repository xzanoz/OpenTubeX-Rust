//! Port of `src/renderer/helpers/commandPalette.js`.
//!
//! Fuzzy matching, ranking, and highlighting for the command palette, plus
//! the synthetic keyboard event a chosen shortcut command dispatches.
//!
//! Caller boundary: the `textSearch.js` helpers this module imports
//! (`normalizeSearchText`, `foldLatinLetters`, `fuzzyTextScore`,
//! `fuzzyWordScore`, `findSubsequenceIndexes`) are inlined below from their
//! existing port, so this file stands alone. Highlight indexes count UTF-16
//! code units, as JS string indexes do. `platform` is the caller's
//! `process.platform` (`"darwin"` selects the Command key for `ctrl`).

use std::collections::HashMap;

pub const OPEN_COMMAND_PALETTE_EVENT: &str = "opentubex:open-command-palette";

/// Keeps keyboard-specific commands available on desktop and on Android when
/// Android reports a physical keyboard.
pub fn should_show_keyboard_shortcut_command(
    is_capacitor: bool,
    hardware_keyboard_attached: bool,
) -> bool {
    !is_capacitor || hardware_keyboard_attached
}

/// Scores a normalized query, lower being better: the query as a whole, or
/// otherwise each of its words, each matching any field.
pub fn score_query(
    query: &str,
    tokens: Option<&[String]>,
    mut best_field_score: impl FnMut(&str) -> f64,
) -> f64 {
    let score = best_field_score(query);
    if score.is_finite() || tokens.is_none() {
        return score;
    }
    let mut score = 24.0;
    for token in tokens.unwrap() {
        let token_score = best_field_score(token);
        if !token_score.is_finite() {
            return f64::INFINITY;
        }
        score += token_score;
    }
    score
}

/// The words of a normalized query with several, or `None` for one word.
pub fn query_tokens(query: &str) -> Option<Vec<String>> {
    query
        .contains(' ')
        .then(|| query.split(' ').map(str::to_string).collect())
}

// Field weights, added to the score of a match in the field.
pub const ALIAS_WEIGHT: f64 = 3.0;
pub const GROUP_WEIGHT: f64 = 6.0;
// Search-only commands, such as local videos, rank after direct actions.
pub const SEARCH_ONLY_PENALTY: f64 = 20.0;
// Broad queries match much of a large library; the palette lists the best ones.
pub const MAX_VIDEO_MATCHES: usize = 50;

/// Text that repeats across many commands, such as groups, sources and
/// channels, normalized and scored once per search. Bounded so unique text
/// cannot retain the whole library.
pub struct SharedTextScorer {
    locale: String,
    normalized_text: HashMap<String, String>,
    scores_by_token: HashMap<String, HashMap<String, f64>>,
}

impl SharedTextScorer {
    pub fn new(locale: &str) -> Self {
        SharedTextScorer {
            locale: locale.to_string(),
            normalized_text: HashMap::new(),
            scores_by_token: HashMap::new(),
        }
    }

    pub fn normalize(&mut self, text: &str) -> String {
        if let Some(normalized) = self.normalized_text.get(text) {
            return normalized.clone();
        }
        let normalized = normalize_search_text(text, &self.locale);
        if self.normalized_text.len() < 10_000 {
            self.normalized_text
                .insert(text.to_string(), normalized.clone());
        }
        normalized
    }

    pub fn score(&mut self, token: &str, candidate: &str) -> f64 {
        let scores = self.scores_by_token.entry(token.to_string()).or_default();
        if let Some(score) = scores.get(candidate) {
            return *score;
        }
        let score = fuzzy_text_score(token, candidate, None);
        if scores.len() < 10_000 {
            scores.insert(candidate.to_string(), score);
        }
        score
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaletteCommand {
    pub id: String,
    pub label: String,
    pub group: String,
    pub aliases: Vec<String>,
    pub search_only: bool,
    pub local_video: bool,
}

fn score_command(
    query: &str,
    tokens: Option<&[String]>,
    command: &PaletteCommand,
    shared: &mut SharedTextScorer,
) -> f64 {
    let mut fields: Vec<(String, f64, Option<String>)> = vec![(command.label.clone(), 0.0, None)];
    fields.extend(
        command
            .aliases
            .iter()
            .map(|alias| (alias.clone(), ALIAS_WEIGHT, None)),
    );
    fields.push((command.group.clone(), GROUP_WEIGHT, None));

    let mut best_field_score = |token: &str| {
        let mut best = f64::INFINITY;
        for (value, weight, normalized) in &mut fields {
            // A field cannot beat its minimum weight; avoid fuzzy work once
            // a better label match has already won.
            if *weight < best {
                let normalized = normalized.get_or_insert_with(|| shared.normalize(value));
                best = best.min(shared.score(token, normalized) + *weight);
            }
        }
        best
    };
    let score = score_query(query, tokens, &mut best_field_score);
    score
        + if command.search_only {
            SEARCH_ONLY_PENALTY
        } else {
            0.0
        }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandMatch {
    pub command: PaletteCommand,
    pub index: usize,
    pub score: f64,
}

/// Fuzzy matches command labels, aliases, and groups. The original registry
/// order breaks score ties, so broad searches stay predictable as commands
/// update around the active tab.
pub fn filter_command_palette_commands(
    commands: &[PaletteCommand],
    query: &str,
    locale: &str,
) -> Vec<PaletteCommand> {
    let normalized_query = normalize_search_text(query, locale);
    if normalized_query.is_empty() {
        return commands.to_vec();
    }
    let tokens = query_tokens(&normalized_query);
    let mut shared = SharedTextScorer::new(locale);
    let mut scored: Vec<CommandMatch> = Vec::new();
    let mut videos: Vec<CommandMatch> = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let score = score_command(&normalized_query, tokens.as_deref(), command, &mut shared);
        if !score.is_finite() {
            continue;
        }
        let matched = CommandMatch {
            command: command.clone(),
            index,
            score,
        };
        if command.local_video {
            insert_match(&mut videos, matched, MAX_VIDEO_MATCHES);
        } else {
            scored.push(matched);
        }
    }
    scored.extend(videos);
    scored.sort_by(|a, b| compare_matches(a, b).partial_cmp(&0.0).unwrap());
    scored.into_iter().map(|matched| matched.command).collect()
}

/// Keeps only the best matches while scanning. Sorting and discarding every
/// match at the end would create one large CPU burst. `matches` stays sorted.
pub fn insert_match(matches: &mut Vec<CommandMatch>, matched: CommandMatch, limit: usize) {
    if matches.len() >= limit
        && matches
            .last()
            .is_some_and(|last| compare_matches(&matched, last) >= 0.0)
    {
        return;
    }
    let mut start = 0;
    let mut end = matches.len();
    while start < end {
        let middle = (start + end) / 2;
        if compare_matches(&matched, &matches[middle]) < 0.0 {
            end = middle;
        } else {
            start = middle + 1;
        }
    }
    matches.insert(start, matched);
    if matches.len() > limit {
        matches.pop();
    }
}

pub fn compare_matches(first: &CommandMatch, second: &CommandMatch) -> f64 {
    let by_score = first.score - second.score;
    if by_score != 0.0 {
        by_score
    } else {
        first.index as f64 - second.index as f64
    }
}

fn normalized_character_map(value: &str, locale: &str) -> (Vec<char>, String, Vec<usize>) {
    let characters: Vec<char> = value.chars().collect();
    let mut candidate = String::new();
    let mut original_indexes = Vec::new();
    for (index, character) in characters.iter().enumerate() {
        // Matches normalize_search_text for each character.
        let lowered = lowercase_locale(&character.to_string(), locale);
        let mut stripped = String::new();
        for c in lowered.chars() {
            match decompose(c) {
                Some(decomposed) => {
                    stripped.extend(decomposed.chars().filter(|d| !is_combining_mark(*d)))
                }
                None => {
                    if !is_combining_mark(c) {
                        stripped.push(c);
                    }
                }
            }
        }
        let normalized = fold_latin_letters(&stripped);
        for _ in 0..normalized.encode_utf16().count() {
            original_indexes.push(index);
        }
        candidate.push_str(&normalized);
    }
    (characters, candidate, original_indexes)
}

fn token_highlight_indexes(token: &str, candidate: &str) -> Vec<usize> {
    // Indexes count UTF-16 code units, as in the original.
    let candidate_units = code_units(candidate);
    let token_units = code_units(token);
    if let Some(index) = find_subslice(&candidate_units, &token_units) {
        return (index..index + token_units.len()).collect();
    }

    let mut best_match: Option<(f64, Vec<usize>)> = None;
    for (word_start, word) in word_spans(candidate) {
        let score = fuzzy_word_score(token, &word);
        if !score.is_finite() || best_match.as_ref().is_some_and(|(best, _)| *best <= score) {
            continue;
        }
        let word_unit_start = code_units(&candidate[..word_start]).len();
        let indexes = match find_subsequence_indexes(token, &word) {
            Some(indexes) => indexes
                .into_iter()
                .map(|index| word_unit_start + index)
                .collect(),
            None => (word_unit_start..word_unit_start + code_units(&word).len()).collect(),
        };
        best_match = Some((score, indexes));
    }
    if let Some((_, indexes)) = best_match {
        return indexes;
    }

    let mut compact_candidate = String::new();
    let mut compact_indexes = Vec::new();
    for (unit_index, unit) in candidate_units.iter().enumerate() {
        let c = char::from_u32(*unit as u32).unwrap_or('\0');
        if c.is_whitespace() {
            continue;
        }
        compact_candidate.push(c);
        compact_indexes.push(unit_index);
    }
    find_subsequence_indexes(token, &compact_candidate)
        .map(|indexes| {
            indexes
                .into_iter()
                .map(|index| compact_indexes[index])
                .collect()
        })
        .unwrap_or_default()
}

fn find_subslice(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `\S+` matches with their byte offsets.
fn word_spans(candidate: &str) -> Vec<(usize, String)> {
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (index, c) in candidate.char_indices() {
        if c.is_whitespace() {
            if let Some(word_start) = start.take() {
                spans.push((word_start, candidate[word_start..index].to_string()));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(word_start) = start {
        spans.push((word_start, candidate[word_start..].to_string()));
    }
    spans
}

#[derive(Clone, Debug, PartialEq)]
pub struct HighlightSegment {
    pub text: String,
    pub highlighted: bool,
}

/// Splits visible command text into plain and highlighted fuzzy-match
/// segments.
pub fn highlight_command_text(value: &str, query: &str, locale: &str) -> Vec<HighlightSegment> {
    let normalized_query = normalize_search_text(query, locale);
    if normalized_query.is_empty() {
        return vec![HighlightSegment {
            text: value.to_string(),
            highlighted: false,
        }];
    }
    let (characters, candidate, original_indexes) = normalized_character_map(value, locale);
    let mut highlighted_indexes: Vec<usize> = Vec::new();
    for token in normalized_query.split(' ') {
        for index in token_highlight_indexes(token, &candidate) {
            if let Some(original) = original_indexes.get(index) {
                if !highlighted_indexes.contains(original) {
                    highlighted_indexes.push(*original);
                }
            }
        }
    }
    let mut segments: Vec<HighlightSegment> = Vec::new();
    for (index, character) in characters.iter().enumerate() {
        let highlighted = highlighted_indexes.contains(&index);
        match segments.last_mut() {
            Some(last) if last.highlighted == highlighted => last.text.push(*character),
            _ => segments.push(HighlightSegment {
                text: character.to_string(),
                highlighted,
            }),
        }
    }
    segments
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardEventInit {
    pub key: String,
    pub code: String,
    pub bubbles: bool,
    pub cancelable: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

/// Builds a synthetic key event for existing renderer shortcut handlers. This
/// lets palette commands invoke the same player action code as the keyboard.
/// `platform` is `process.platform`.
pub fn keyboard_event_init_from_shortcut(shortcut: &str, platform: &str) -> KeyboardEventInit {
    let lowered = shortcut.to_lowercase();
    let mut parts: Vec<&str> = lowered.split('+').collect();
    let mut key = parts.pop().unwrap_or("").to_string();
    let implicit_shift_keys = [
        "!", "\"", "#", "$", "%", "&", "'", "(", ")", "*", "+", "plus", ":", "<", ">", "?", "@",
        "^", "_", "{", "|", "}",
    ];
    key = match key.as_str() {
        "arrowdown" => "ArrowDown".to_string(),
        "arrowleft" => "ArrowLeft".to_string(),
        "arrowright" => "ArrowRight".to_string(),
        "arrowup" => "ArrowUp".to_string(),
        "end" => "End".to_string(),
        "home" => "Home".to_string(),
        "minus" => "-".to_string(),
        "plus" => "+".to_string(),
        "space" => " ".to_string(),
        _ => key,
    };
    let uses_portable_control = parts.contains(&"ctrl");
    let uses_physical_control = parts.contains(&"control");
    let code = if key.encode_utf16().count() == 1
        && key.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
    {
        format!("Key{}", key.to_uppercase())
    } else {
        String::new()
    };
    KeyboardEventInit {
        code,
        bubbles: true,
        cancelable: true,
        ctrl_key: uses_physical_control || (uses_portable_control && platform != "darwin"),
        meta_key: parts.contains(&"cmd") || (uses_portable_control && platform == "darwin"),
        alt_key: parts.contains(&"alt") || parts.contains(&"option"),
        shift_key: parts.contains(&"shift")
            || implicit_shift_keys.contains(&key.to_lowercase().as_str()),
        key,
    }
}

// --- textSearch.js helpers, inlined from their port ---
fn code_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Latin letters that have no decomposition but are commonly typed without
/// their stroke or as two letters, such as "strasse" for "straße". Turkish
/// dotless ı stays a letter of its own, which Turkish lowercasing produces.
pub fn fold_latin_letters(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' | 'ð' => out.push('d'),
            'þ' => out.push_str("th"),
            'ħ' => out.push('h'),
            'ŧ' => out.push('t'),
            _ => out.push(c),
        }
    }
    out
}

fn is_combining_mark(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A
        | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x0E31 | 0x0E34..=0x0E3A
        | 0x0E47..=0x0E4E | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F)
}

/// The base letter a precomposed or compatibility character decomposes to,
/// or `None` when it stays as it is.
fn decompose(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å'
        | 'ā'
        | 'ă'
        | 'ą'
        | 'ǎ'
        | 'ȁ'
        | 'ȃ'
        | 'ạ'
        | 'ả'
        | 'ấ'
        | 'ầ'
        | 'ẩ'
        | 'ẫ'
        | 'ậ'
        | 'ắ'
        | 'ằ'
        | 'ẳ'
        | 'ẵ'
        | 'ặ' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' => "d",
        'è'..='ë'
        | 'ē'
        | 'ĕ'
        | 'ė'
        | 'ę'
        | 'ě'
        | 'ȅ'
        | 'ȇ'
        | 'ẹ'
        | 'ẻ'
        | 'ẽ'
        | 'ế'
        | 'ề'
        | 'ể'
        | 'ễ'
        | 'ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ḥ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ị' | 'ỉ' => {
            // Turkish dotless ı has no decomposition and stays itself.
            if c == 'ı' {
                return None;
            }
            "i"
        }
        'ĵ' => "j",
        'ķ' | 'K' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ḷ' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ṇ' => "n",
        'ò'..='ö'
        | 'ō'
        | 'ŏ'
        | 'ő'
        | 'ǒ'
        | 'ȍ'
        | 'ȏ'
        | 'ọ'
        | 'ỏ'
        | 'ố'
        | 'ồ'
        | 'ổ'
        | 'ỗ'
        | 'ộ'
        | 'ớ'
        | 'ờ'
        | 'ở'
        | 'ỡ'
        | 'ợ' => "o",
        'ŕ' | 'ŗ' | 'ř' | 'ṛ' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ṣ' => "s",
        'ţ' | 'ť' | 'ț' | 'ṭ' => "t",
        'ù'..='ü'
        | 'ũ'
        | 'ū'
        | 'ŭ'
        | 'ů'
        | 'ű'
        | 'ų'
        | 'ǔ'
        | 'ȕ'
        | 'ȗ'
        | 'ụ'
        | 'ủ'
        | 'ứ'
        | 'ừ'
        | 'ử'
        | 'ữ'
        | 'ự' => "u",
        'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' | 'ﬆ' => "st",
        '①' => "1",
        '②' => "2",
        '③' => "3",
        '④' => "4",
        '⑤' => "5",
        '⑥' => "6",
        '⑦' => "7",
        '⑧' => "8",
        '⑨' => "9",
        '⓪' => "0",
        _ => return None,
    })
}

fn lowercase_locale(value: &str, locale: &str) -> String {
    let language = locale.split(['-', '_']).next().unwrap_or("");
    if language == "tr" || language == "az" {
        value
            .chars()
            .flat_map(|c| match c {
                'I' => "ı".chars().collect::<Vec<_>>(),
                'İ' => vec!['i'],
                _ => c.to_lowercase().collect(),
            })
            .collect()
    } else {
        // `str::to_lowercase` keeps the final-sigma context JS has.
        value.to_lowercase()
    }
}

/// Normalizes search text without losing words written in non-Latin scripts.
pub fn normalize_search_text(value: &str, locale: &str) -> String {
    // English and German use default Unicode casing, as do other locales
    // without special casing rules here.
    let lowercase = lowercase_locale(value, locale);
    let folded = if lowercase.is_ascii() {
        lowercase
    } else {
        let decomposed: String = lowercase
            .chars()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(|c| match decompose(c) {
                Some(base) => base.chars().collect::<Vec<_>>(),
                None => vec![c],
            })
            .collect();
        fold_latin_letters(&decomposed)
    };
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The edit distance between `first` and `second[start..end]`, or infinity
/// once it exceeds `maximum`.
fn edit_distance(first: &[u16], second: &[u16], start: usize, end: usize, maximum: usize) -> f64 {
    let (mut first_start, mut first_end) = (0, first.len());
    let (mut second_start, mut second_end) = (start, end);
    // Matching boundary characters never increase optimal Damerau-Levenshtein distance.
    while first_start < first_end
        && second_start < second_end
        && first[first_start] == second[second_start]
    {
        first_start += 1;
        second_start += 1;
    }
    while first_end > first_start
        && second_end > second_start
        && first[first_end - 1] == second[second_end - 1]
    {
        first_end -= 1;
        second_end -= 1;
    }
    let first_len = first_end - first_start;
    let length = second_end - second_start;
    if first_len == 0 {
        return if length <= maximum {
            length as f64
        } else {
            f64::INFINITY
        };
    }
    if length == 0 {
        return if first_len <= maximum {
            first_len as f64
        } else {
            f64::INFINITY
        };
    }
    // Fast paths for single substitution or adjacent transposition
    if first_len == 1 && length == 1 {
        return 1.0;
    }
    if first_len == 2
        && length == 2
        && first[first_start] == second[second_start + 1]
        && first[first_start + 1] == second[second_start]
    {
        return 1.0;
    }
    let inf = (maximum + 1) as i32;
    // A match can never leave the diagonal band allowed by the edit budget.
    // Three rows retain adjacent transpositions without a full quadratic matrix.
    let mut previous_previous = vec![inf; length + 2];
    let mut previous: Vec<i32> = (0..=length as i32).chain([inf]).collect();
    let mut current = vec![inf; length + 2];
    for row in 1..=first_len {
        let band_start = 1.max(row.saturating_sub(maximum));
        let band_end = length.min(row + maximum);
        let character = first[first_start + row - 1];
        let border = if band_start == 1 { row as i32 } else { inf };
        current[band_start - 1] = border;
        let mut minimum = border;
        for column in band_start..=band_end {
            let sc = second[second_start + column - 1];
            let mut best = previous[column] + 1;
            best = best.min(current[column - 1] + 1);
            best = best.min(previous[column - 1] + i32::from(character != sc));
            if row > 1
                && column > 1
                && character == second[second_start + column - 2]
                && first[first_start + row - 2] == sc
            {
                best = best.min(previous_previous[column - 2] + 1);
            }
            current[column] = best;
            minimum = minimum.min(best);
        }
        if minimum > maximum as i32 {
            return f64::INFINITY;
        }
        current[band_end + 1] = inf;
        std::mem::swap(&mut previous_previous, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    if previous[length] <= maximum as i32 {
        previous[length] as f64
    } else {
        f64::INFINITY
    }
}

pub fn find_subsequence_indexes(query: &str, candidate: &str) -> Option<Vec<usize>> {
    let query = code_units(query);
    let candidate = code_units(candidate);
    if query.len() < 3 {
        return None;
    }
    let mut indexes = Vec::new();
    let mut query_index = 0;
    for (candidate_index, unit) in candidate.iter().enumerate() {
        if query_index >= query.len() {
            break;
        }
        if *unit != query[query_index] {
            continue;
        }
        indexes.push(candidate_index);
        query_index += 1;
    }
    if query_index != query.len() {
        return None;
    }
    let span = indexes[indexes.len() - 1] - indexes[0] + 1;
    (span <= query.len() * 2 + 2).then_some(indexes)
}

/// Scores the indexes `find_subsequence_indexes` finds in
/// `candidate[start..end]` without allocating them, optionally ignoring the
/// candidate's spaces.
fn subsequence_score(
    query: &[u16],
    candidate: &[u16],
    start: usize,
    end: usize,
    skip_spaces: bool,
) -> f64 {
    if query.len() < 3 {
        return f64::INFINITY;
    }
    let (mut matched, mut first, mut last, mut position) = (0, 0, 0, 0);
    for &character in &candidate[start..end] {
        if matched >= query.len() {
            break;
        }
        if skip_spaces && character == 32 {
            continue;
        }
        if character == query[matched] {
            if matched == 0 {
                first = position;
            }
            last = position;
            matched += 1;
        }
        position += 1;
    }
    if matched != query.len() {
        return f64::INFINITY;
    }
    let span = last - first + 1;
    // The gaps between matched characters add up to the span they leave unmatched
    if span <= query.len() * 2 + 2 {
        12.0 + first as f64 / 4.0 + (span - query.len()) as f64
    } else {
        f64::INFINITY
    }
}

fn allowed_edits(query: &[u16]) -> usize {
    if query.len() >= 7 {
        2
    } else if query.len() >= 4 {
        1
    } else {
        0
    }
}

fn word_score(query: &[u16], candidate: &[u16], start: usize, end: usize) -> f64 {
    let length = end - start;
    let edits = allowed_edits(query);
    if edits > 0 && query.len().abs_diff(length) <= edits {
        let distance = edit_distance(query, candidate, start, end, edits);
        if distance <= edits as f64 {
            return 8.0 + distance * 2.0 + query.len().abs_diff(length) as f64 / 4.0;
        }
    }
    subsequence_score(query, candidate, start, end, false)
}

pub fn fuzzy_word_score(query: &str, candidate: &str) -> f64 {
    let candidate = code_units(candidate);
    word_score(&code_units(query), &candidate, 0, candidate.len())
}

/// The characters text contains, as bits of a number, which characters can
/// share. A text without a character's bit lacks the character.
pub fn text_character_mask(text: &str) -> i32 {
    text_character_mask_range(&code_units(text), 0, text.encode_utf16().count())
}

fn text_character_mask_range(text: &[u16], start: usize, end: usize) -> i32 {
    let mut mask = 0i32;
    for unit in &text[start..end] {
        mask |= 1i32 << (unit & 31);
    }
    mask
}

/// The number of characters of the query that the mask's text lacks.
fn missing_characters(query: &[u16], mask: i32, ignore_spaces: bool) -> usize {
    query
        .iter()
        .filter(|unit| mask & (1i32 << (*unit & 31)) == 0 && !(ignore_spaces && **unit == 32))
        .count()
}

// The lowest scores of the fuzzy matches of words and of the whole text
const MIN_WORD_SCORE: f64 = 8.0;
const MIN_COMPACT_SCORE: f64 = 16.0;

/// Fast bitwise lower-bound check: true if `mask` is definitely missing more
/// than `max_missing` distinct characters from `query_mask` (0..=2).
fn exceeds_missing_bit_bound(query_mask: i32, mask: i32, max_missing: usize) -> bool {
    let diff = query_mask & !mask;
    if diff == 0 {
        return false;
    }
    if max_missing == 0 {
        return true;
    }
    let without_one = diff & (diff - 1);
    if without_one == 0 {
        return false;
    }
    if max_missing == 1 {
        return true;
    }
    without_one & (without_one - 1) != 0
}

fn word_ranges(candidate: &[u16]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    loop {
        let end = candidate[start..]
            .iter()
            .position(|unit| *unit == 32)
            .map_or(candidate.len(), |index| start + index);
        ranges.push((start, end));
        if end >= candidate.len() {
            return ranges;
        }
        start = end + 1;
    }
}

/// Boolean fast path for `fuzzy_text_score(...).is_finite()` when callers
/// already verified the candidate does not contain the query and only need
/// match/no-match. Masks are `text_character_mask` values the caller keeps.
pub fn has_fuzzy_text_match(
    query: &str,
    candidate: &str,
    candidate_mask: Option<i32>,
    query_mask: Option<i32>,
    compact_query_mask: Option<i32>,
    compact_query: Option<&str>,
) -> bool {
    let query_units = code_units(query);
    let candidate_units = code_units(candidate);
    if query_units.len() < 3 {
        return false;
    }
    let candidate_mask = candidate_mask
        .unwrap_or_else(|| text_character_mask_range(&candidate_units, 0, candidate_units.len()));
    let query_mask =
        query_mask.unwrap_or_else(|| text_character_mask_range(&query_units, 0, query_units.len()));
    let edits = allowed_edits(&query_units);
    if !exceeds_missing_bit_bound(query_mask, candidate_mask, edits) {
        let missing = if query_mask & !candidate_mask == 0 {
            0
        } else {
            missing_characters(&query_units, candidate_mask, false)
        };
        if missing <= edits {
            for (start, end) in word_ranges(&candidate_units) {
                let length = end - start;
                let diff = query_units.len().abs_diff(length);
                if diff <= edits {
                    let word_mask = text_character_mask_range(&candidate_units, start, end);
                    if !exceeds_missing_bit_bound(query_mask, word_mask, edits)
                        && (query_mask & !word_mask == 0
                            || missing_characters(&query_units, word_mask, false) <= edits)
                    {
                        if edits > 0
                            && edit_distance(&query_units, &candidate_units, start, end, edits)
                                <= edits as f64
                        {
                            return true;
                        }
                        if subsequence_score(&query_units, &candidate_units, start, end, false)
                            .is_finite()
                        {
                            return true;
                        }
                    }
                } else if missing == 0 && length >= query_units.len() {
                    let word_mask = text_character_mask_range(&candidate_units, start, end);
                    if query_mask & !word_mask == 0
                        && subsequence_score(&query_units, &candidate_units, start, end, false)
                            .is_finite()
                    {
                        return true;
                    }
                }
            }
        }
    }
    let compact_owned;
    let compact_query = match compact_query {
        Some(compact) => compact,
        None if query.contains(' ') => {
            compact_owned = query.replace(' ', "");
            &compact_owned
        }
        None => query,
    };
    let compact_units = code_units(compact_query);
    let compact_mask = compact_query_mask.unwrap_or_else(|| {
        if compact_query == query {
            query_mask
        } else {
            text_character_mask_range(&compact_units, 0, compact_units.len())
        }
    });
    if compact_mask & !candidate_mask != 0 {
        return false;
    }
    subsequence_score(
        &compact_units,
        &candidate_units,
        0,
        candidate_units.len(),
        true,
    )
    .is_finite()
}

/// Scores how well `query` matches normalized text, lower being better, or
/// infinity when it does not match.
pub fn fuzzy_text_score(query: &str, candidate: &str, candidate_mask: Option<i32>) -> f64 {
    let query_units = code_units(query);
    let candidate_units = code_units(candidate);
    if candidate == query {
        return 0.0;
    }
    if candidate.starts_with(query) {
        return 1.0 + (candidate_units.len() - query_units.len()) as f64 / 100.0;
    }
    let mut best_score = f64::INFINITY;
    let position = candidate_units
        .windows(query_units.len().max(1))
        .position(|window| window == query_units.as_slice());
    if let Some(position) = position {
        for (index, (start, end)) in word_ranges(&candidate_units).into_iter().enumerate() {
            if start + query_units.len() <= end
                && candidate_units[start..start + query_units.len()] == query_units[..]
            {
                if start + query_units.len() == end {
                    return 2.0 + index as f64 / 100.0;
                }
                best_score = best_score.min(3.0 + index as f64 / 100.0);
            }
        }
        best_score = best_score.min(4.0 + position as f64 / 100.0);
    }
    // Shorter queries only match exactly
    if query_units.len() < 3 || best_score < MIN_WORD_SCORE {
        return best_score;
    }
    // An edit changes one character, and subsequences have every character
    let candidate_mask = candidate_mask
        .unwrap_or_else(|| text_character_mask_range(&candidate_units, 0, candidate_units.len()));
    let edits = allowed_edits(&query_units);
    let query_mask = text_character_mask_range(&query_units, 0, query_units.len());
    if !exceeds_missing_bit_bound(query_mask, candidate_mask, edits) {
        let missing = if query_mask & !candidate_mask == 0 {
            0
        } else {
            missing_characters(&query_units, candidate_mask, false)
        };
        if missing <= edits {
            for (index, (start, end)) in word_ranges(&candidate_units).into_iter().enumerate() {
                let length = end - start;
                if query_units.len().abs_diff(length) <= edits {
                    let word_mask = text_character_mask_range(&candidate_units, start, end);
                    if !exceeds_missing_bit_bound(query_mask, word_mask, edits)
                        && (query_mask & !word_mask == 0
                            || missing_characters(&query_units, word_mask, false) <= edits)
                    {
                        best_score = best_score.min(
                            word_score(&query_units, &candidate_units, start, end)
                                + index as f64 / 100.0,
                        );
                    }
                } else if missing == 0 && length >= query_units.len() {
                    best_score = best_score.min(
                        word_score(&query_units, &candidate_units, start, end)
                            + index as f64 / 100.0,
                    );
                }
            }
        }
    }
    if best_score < MIN_COMPACT_SCORE || missing_characters(&query_units, candidate_mask, true) > 0
    {
        return best_score;
    }
    let compact_query = query.replace(' ', "");
    best_score.min(
        subsequence_score(
            &code_units(&compact_query),
            &candidate_units,
            0,
            candidate_units.len(),
            true,
        ) + 4.0,
    )
}

/// Finds every case-insensitive occurrence of `query` in `text`, for the find
/// bar. Offsets are UTF-16 code units into `text`.
pub fn find_text_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let normalized_query = query.to_lowercase();
    if normalized_query.is_empty() {
        return Vec::new();
    }
    let mut normalized_text = text.to_lowercase();
    // Some characters lowercase to more code units, such as 'İ' to 'i' and a
    // combining dot, so offsets in the lowercase text map back per character.
    // The whole text stays the text searched, as lowercasing depends on
    // context (a final 'Σ' becomes 'ς'), and only the lengths come from each
    // character.
    let mut starts = None;
    let mut ends = None;
    if normalized_text.encode_utf16().count() != text.encode_utf16().count() {
        let (mut start_list, mut end_list) = (Vec::new(), Vec::new());
        let mut per_character = String::new();
        let mut offset = 0;
        for character in text.chars() {
            let lowercase: String = character.to_lowercase().collect();
            for _ in 0..lowercase.encode_utf16().count() {
                start_list.push(offset);
                end_list.push(offset + character.len_utf16());
            }
            per_character.push_str(&lowercase);
            offset += character.len_utf16();
        }
        // Context never changes a lowercase length, but if it did, the offsets
        // would only fit the text lowercased per character
        if per_character.encode_utf16().count() != normalized_text.encode_utf16().count() {
            normalized_text = per_character;
        }
        starts = Some(start_list);
        ends = Some(end_list);
    }
    let haystack = code_units(&normalized_text);
    let needle = code_units(&normalized_query);
    let mut matches = Vec::new();
    let mut index = 0;
    while index + needle.len() <= haystack.len() {
        match haystack[index..]
            .windows(needle.len())
            .position(|window| window == needle.as_slice())
        {
            Some(found) => {
                let start = index + found;
                let end = start + needle.len();
                matches.push(match (&starts, &ends) {
                    (Some(starts), Some(ends)) => (starts[start], ends[end - 1]),
                    _ => (start, end),
                });
                index = end;
            }
            None => break,
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, label: &str, group: &str) -> PaletteCommand {
        PaletteCommand {
            id: id.into(),
            label: label.into(),
            group: group.into(),
            ..Default::default()
        }
    }

    #[test]
    fn keyboard_shortcut_visibility() {
        assert!(should_show_keyboard_shortcut_command(false, false));
        assert!(!should_show_keyboard_shortcut_command(true, false));
        assert!(should_show_keyboard_shortcut_command(true, true));
    }

    #[test]
    fn score_query_falls_back_to_tokens() {
        let best = |token: &str| match token {
            "open" => 1.0,
            "settings" => 2.0,
            _ => f64::INFINITY,
        };
        assert_eq!(score_query("open", None, best), 1.0);
        let tokens = query_tokens("open settings").unwrap();
        assert_eq!(score_query("open settings", Some(&tokens), best), 27.0);
        let tokens = query_tokens("open missing").unwrap();
        assert_eq!(
            score_query("open missing", Some(&tokens), best),
            f64::INFINITY
        );
        assert!(query_tokens("single").is_none());
    }

    #[test]
    fn filter_ranks_label_over_group_and_keeps_order_on_ties() {
        let commands = vec![
            command("a", "Open settings", "General"),
            command("b", "Close tab", "Settings"),
            command("c", "Unrelated thing", "Other"),
        ];
        let filtered = filter_command_palette_commands(&commands, "settings", "en");
        let ids: Vec<&str> = filtered.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.first(), Some(&"a"));
        assert!(!ids.contains(&"c"));
        // Empty query returns everything in registry order.
        let all = filter_command_palette_commands(&commands, "  ", "en");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "a");
    }

    #[test]
    fn aliases_and_search_only_penalty() {
        let mut aliased = command("a", "Preferences", "General");
        aliased.aliases = vec!["settings".into()];
        let mut video = command("v", "Settings tour", "Videos");
        video.local_video = true;
        video.search_only = true;
        let plain = command("p", "Settings", "General");
        let filtered = filter_command_palette_commands(&[video, aliased, plain], "settings", "en");
        let ids: Vec<&str> = filtered.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["p", "a", "v"]);
    }

    #[test]
    fn insert_match_keeps_best_within_limit() {
        let mut matches = Vec::new();
        for (index, score) in [(0, 5.0), (1, 1.0), (2, 3.0), (3, 0.5)] {
            insert_match(
                &mut matches,
                CommandMatch {
                    command: command("x", "X", "G"),
                    index,
                    score,
                },
                2,
            );
        }
        let scores: Vec<f64> = matches.iter().map(|m| m.score).collect();
        assert_eq!(scores, vec![0.5, 1.0]);
    }

    #[test]
    fn highlight_marks_matched_letters() {
        let segments = highlight_command_text("Open settings", "set", "en");
        let highlighted: String = segments
            .iter()
            .filter(|segment| segment.highlighted)
            .map(|segment| segment.text.as_str())
            .collect();
        assert_eq!(highlighted, "set");
        let plain = highlight_command_text("Open settings", "", "en");
        assert_eq!(plain.len(), 1);
        assert!(!plain[0].highlighted);
        // Accents fold for matching but the original letters highlight.
        let accented = highlight_command_text("Café", "cafe", "en");
        assert!(accented.iter().all(|segment| segment.highlighted));
    }

    #[test]
    fn shortcut_keyboard_events() {
        let event = keyboard_event_init_from_shortcut("ctrl+shift+p", "linux");
        assert_eq!(event.key, "p");
        assert_eq!(event.code, "KeyP");
        assert!(event.ctrl_key && event.shift_key && !event.meta_key);
        // Portable ctrl becomes Command on macOS.
        let mac = keyboard_event_init_from_shortcut("ctrl+p", "darwin");
        assert!(mac.meta_key && !mac.ctrl_key);
        let physical = keyboard_event_init_from_shortcut("control+p", "darwin");
        assert!(physical.ctrl_key && !physical.meta_key);
        let arrow = keyboard_event_init_from_shortcut("alt+arrowup", "linux");
        assert_eq!(arrow.key, "ArrowUp");
        assert!(arrow.alt_key);
        let bang = keyboard_event_init_from_shortcut("!", "linux");
        assert!(bang.shift_key);
        let space = keyboard_event_init_from_shortcut("space", "linux");
        assert_eq!(space.key, " ");
    }

    #[test]
    fn shared_scorer_caches() {
        let mut scorer = SharedTextScorer::new("en");
        assert_eq!(scorer.normalize("Café  Menu"), "cafe menu");
        assert_eq!(scorer.normalize("Café  Menu"), "cafe menu");
        assert!(scorer.score("cafe", "cafe menu").is_finite());
        assert_eq!(
            scorer.score("cafe", "cafe menu"),
            scorer.score("cafe", "cafe menu")
        );
    }
}
