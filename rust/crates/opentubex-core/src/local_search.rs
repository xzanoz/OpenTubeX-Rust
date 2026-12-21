//! Port of `src/renderer/helpers/localSearch.js`, with the
//! `normalizeSearchText` / `hasFuzzyTextMatch` / `textCharacterMask`
//! helpers it imports from `textSearch.js` inlined.
//! The unit tests below mirror `tests/unit/local-search.test.mjs`.
//!
//! Records stay with the caller, which extracts each searched field's
//! value (a property read or a computed field) into [`FieldValue`]s in
//! definition order; Vue reactivity tracking (`readSearchFields`) is the
//! caller re-extracting. The cooperative async variants check
//! cancellation between records like `runCooperatively`; yielding to the
//! event loop between batches is the caller's. Lengths count Unicode
//! scalar values where JavaScript counts UTF-16 code units, and accent
//! folding covers Latin letters plus combining marks instead of full
//! NFKD decomposition.

/// A searched field's value: a string, a list of strings, or nothing.
/// Non-string list entries are dropped by the caller, as `appendTexts`
/// drops them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FieldValue {
    #[default]
    Missing,
    Text(String),
    List(Vec<String>),
}

impl FieldValue {
    fn texts(&self) -> Vec<&str> {
        match self {
            FieldValue::Missing => Vec::new(),
            FieldValue::Text(text) => vec![text],
            FieldValue::List(texts) => texts.iter().map(String::as_str).collect(),
        }
    }
}

/// The fields a search looks through, by count: fuzzy fields first, then
/// exact ones, then identifiers. Each term of a query must occur in one of
/// the fuzzy or exact fields. Terms with typos or skipped letters only
/// match the fuzzy fields, such as titles and names. Long text, such as
/// descriptions, would match nearly any term fuzzily somewhere, so its
/// exact fields need the term as typed. Identifiers, such as IDs and
/// addresses, only match a query they contain as a whole, as short terms
/// would match parts of most of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchFields {
    pub fuzzy_count: usize,
    /// The number of fuzzy and exact fields.
    pub term_count: usize,
    pub field_count: usize,
}

pub fn define_search_fields(fuzzy: usize, exact: usize, identifiers: usize) -> SearchFields {
    SearchFields {
        fuzzy_count: fuzzy,
        term_count: fuzzy + exact,
        field_count: fuzzy + exact + identifiers,
    }
}

/// The title and channel of videos.
pub const VIDEO_SEARCH_FIELDS: SearchFields = SearchFields {
    fuzzy_count: 2,
    term_count: 2,
    field_count: 2,
};

const PLAYLIST_SEARCH_FIELDS: SearchFields = SearchFields {
    fuzzy_count: 1,
    term_count: 1,
    field_count: 1,
};

/// The name and handle of channels, and their ID as typed.
pub const CHANNEL_SEARCH_FIELDS: SearchFields = SearchFields {
    fuzzy_count: 2,
    term_count: 2,
    field_count: 3,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchTerm {
    pub text: String,
    /// Whether the term only matches as typed.
    pub exact: bool,
    mask: u32,
    compact_text: String,
    compact_mask: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSearch {
    /// The whole query, normalized like the terms.
    pub text: String,
    pub terms: Vec<SearchTerm>,
    pub case_sensitive: bool,
    pub locale: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSearchOptions {
    /// Match the terms as typed, without fuzzy matching.
    pub case_sensitive: bool,
    /// The locale that lowercases the text.
    pub locale: String,
}

impl Default for LocalSearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            locale: "en-US".to_string(),
        }
    }
}

/// Splits a query into the terms that each match must contain. A quoted
/// phrase only matches as typed, which also finds text that fuzzy matches
/// would bury. `None` for a query without terms.
pub fn create_local_search(query: &str, options: &LocalSearchOptions) -> Option<LocalSearch> {
    let normalize = |value: &str| {
        if options.case_sensitive {
            value.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            normalize_search_text(value, &options.locale)
        }
    };
    let mut terms = Vec::new();
    for (raw, phrase) in query_terms(query) {
        let text = normalize(raw);
        if text.is_empty() {
            continue;
        }
        let exact = phrase || options.case_sensitive;
        let (mask, compact_text, compact_mask) = if exact || text.chars().count() < 3 {
            (0, String::new(), 0)
        } else {
            let mask = text_character_mask(&text);
            let compact_text = text.replace(' ', "");
            let compact_mask = if compact_text == text {
                mask
            } else {
                text_character_mask(&compact_text)
            };
            (mask, compact_text, compact_mask)
        };
        terms.push(SearchTerm {
            text,
            exact,
            mask,
            compact_text,
            compact_mask,
        });
    }
    if terms.is_empty() {
        return None;
    }
    Some(LocalSearch {
        text: normalize(&query.replace('"', " ")),
        terms,
        case_sensitive: options.case_sensitive,
        locale: options.locale.clone(),
    })
}

/// `/"([^"]*)"|[^\s"]+/g`: quoted phrases and bare terms, in order. An
/// unclosed quote doesn't become part of the term.
fn query_terms(query: &str) -> Vec<(&str, bool)> {
    let mut terms = Vec::new();
    let mut rest = query;
    while !rest.is_empty() {
        let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '"');
        // A quote that opens a phrase only counts where a term starts;
        // the regex tries the quoted alternative first at each position.
        let skipped = rest.len() - trimmed.len();
        if skipped > 0 && rest[..skipped].contains('"') {
            // The quote was consumed as part of a bare term boundary;
            // re-scan from just after the first quote as a phrase if it
            // closes, matching the regex's leftmost match.
            let after_quote = &rest[rest.find('"').unwrap() + 1..];
            if let Some(end) = after_quote.find('"') {
                // Only a phrase when nothing but whitespace precedes it.
                if rest[..rest.find('"').unwrap()].trim().is_empty() {
                    terms.push((&after_quote[..end], true));
                    rest = &after_quote[end + 1..];
                    continue;
                }
            }
        }
        rest = trimmed;
        if rest.is_empty() {
            break;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"')
            .unwrap_or(rest.len());
        terms.push((&rest[..end], false));
        rest = &rest[end..];
    }
    terms
}

/// The normalized texts of one record, in definition order.
struct SearchText {
    texts: Vec<String>,
    masks: Vec<u32>,
    fuzzy_count: usize,
    term_count: usize,
}

fn read_search_text(values: &[FieldValue], definition: &SearchFields, locale: &str) -> SearchText {
    let mut texts = Vec::new();
    let mut fuzzy_count = 0;
    let mut term_count = 0;
    for index in 0..definition.field_count {
        if index == definition.fuzzy_count {
            fuzzy_count = texts.len();
        }
        if index == definition.term_count {
            term_count = texts.len();
        }
        if let Some(value) = values.get(index) {
            texts.extend(
                value
                    .texts()
                    .into_iter()
                    .map(|text| normalize_search_text(text, locale)),
            );
        }
    }
    if definition.fuzzy_count == definition.field_count {
        fuzzy_count = texts.len();
    }
    if definition.term_count == definition.field_count {
        term_count = texts.len();
    }
    let masks = texts[..fuzzy_count]
        .iter()
        .map(|text| text_character_mask(text))
        .collect();
    SearchText {
        texts,
        masks,
        fuzzy_count,
        term_count,
    }
}

fn matches_term(term: &SearchTerm, search_text: &SearchText) -> bool {
    for index in 0..search_text.term_count {
        if search_text.texts[index].contains(&term.text) {
            return true;
        }
    }
    // Fuzzy matching costs far more, so it only runs when no field contains the term.
    if term.exact {
        return false;
    }
    (0..search_text.fuzzy_count).any(|index| {
        has_fuzzy_text_match(
            &term.text,
            &search_text.texts[index],
            search_text.masks[index],
            term.mask,
            term.compact_mask,
            &term.compact_text,
        )
    })
}

/// Whether the fields of a record contain every term of a search, each in
/// any of them, with typos and skipped letters in the fuzzy fields, or
/// whether an identifier of the record contains the whole query.
/// `values` holds the record's field values in definition order.
pub fn matches_local_search(
    search: &LocalSearch,
    values: &[FieldValue],
    definition: &SearchFields,
) -> bool {
    if search.case_sensitive {
        return matches_case_sensitive(search, values, definition);
    }
    let search_text = read_search_text(values, definition, &search.locale);
    for index in search_text.term_count..search_text.texts.len() {
        if search_text.texts[index].contains(&search.text) {
            return true;
        }
    }
    search
        .terms
        .iter()
        .all(|term| matches_term(term, &search_text))
}

/// Direct matching for case-sensitive searches: fields need no
/// normalization, so they are checked as they are.
fn matches_case_sensitive(
    search: &LocalSearch,
    values: &[FieldValue],
    definition: &SearchFields,
) -> bool {
    for index in definition.term_count..definition.field_count {
        if let Some(value) = values.get(index) {
            if value
                .texts()
                .into_iter()
                .any(|text| text.contains(&search.text))
            {
                return true;
            }
        }
    }
    search.terms.iter().all(|term| {
        (0..definition.term_count).any(|index| {
            values.get(index).is_some_and(|value| {
                value
                    .texts()
                    .into_iter()
                    .any(|text| text.contains(&term.text))
            })
        })
    })
}

/// The records that match a query, in their order. Every record matches a
/// query without terms (JavaScript returns `items` itself).
pub fn filter_by_search<'a, T>(
    items: &'a [T],
    query: &str,
    definition: &SearchFields,
    options: &LocalSearchOptions,
    extract: impl Fn(&T) -> Vec<FieldValue>,
) -> Vec<&'a T> {
    let Some(search) = create_local_search(query, options) else {
        return items.iter().collect();
    };
    items
        .iter()
        .filter(|item| matches_local_search(&search, &extract(item), definition))
        .collect()
}

/// The same search in batches that let input and rendering run between
/// them, for lists that grow with the library. `None` when cancelled;
/// `is_cancelled` is checked between records, as `runCooperatively` does.
pub fn filter_by_search_async<'a, T>(
    items: &'a [T],
    query: &str,
    definition: &SearchFields,
    options: &LocalSearchOptions,
    extract: impl Fn(&T) -> Vec<FieldValue>,
    is_cancelled: &mut dyn FnMut() -> bool,
) -> Option<Vec<&'a T>> {
    let Some(search) = create_local_search(query, options) else {
        return Some(items.iter().collect());
    };
    let mut matches = Vec::new();
    for item in items {
        if is_cancelled() {
            return None;
        }
        if matches_local_search(&search, &extract(item), definition) {
            matches.push(item);
        }
    }
    Some(matches)
}

/// Reads the fields that a search of the records reads, through the
/// caller's extractor, so a reactive effect can track them.
pub fn read_search_fields<T>(items: &[T], extract: impl Fn(&T) -> Vec<FieldValue>) {
    for item in items {
        let _ = extract(item);
    }
}

/// A playlist reduced to what playlist search reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistSearchInput {
    pub playlist_name: Option<String>,
    /// Title/author pairs of its videos, when it has a video list.
    pub videos: Option<Vec<(Option<String>, Option<String>)>>,
}

fn playlist_matches(
    search: &LocalSearch,
    playlist: &PlaylistSearchInput,
    match_videos: bool,
    is_cancelled: &mut dyn FnMut() -> bool,
) -> Option<bool> {
    // A playlist without a name never matches, even by its videos.
    let Some(name) = playlist.playlist_name.as_ref() else {
        return Some(false);
    };
    let name_values = [FieldValue::Text(name.clone())];
    if matches_local_search(search, &name_values, &PLAYLIST_SEARCH_FIELDS) {
        return Some(true);
    }
    if !match_videos {
        return Some(false);
    }
    for (title, author) in playlist.videos.as_deref().unwrap_or_default() {
        if is_cancelled() {
            return None;
        }
        let values = [
            title.clone().map(FieldValue::Text).unwrap_or_default(),
            author.clone().map(FieldValue::Text).unwrap_or_default(),
        ];
        if matches_local_search(search, &values, &VIDEO_SEARCH_FIELDS) {
            return Some(true);
        }
    }
    Some(false)
}

/// The playlists whose name matches a query, in their order.
pub fn filter_playlists_by_search<'a, T>(
    playlists: &'a [T],
    query: &str,
    locale: Option<&str>,
    extract: impl Fn(&T) -> PlaylistSearchInput,
) -> Vec<&'a T> {
    let options = LocalSearchOptions {
        locale: locale.unwrap_or("en-US").to_string(),
        ..Default::default()
    };
    let Some(search) = create_local_search(query, &options) else {
        return playlists.iter().collect();
    };
    playlists
        .iter()
        .filter(|playlist| {
            playlist_matches(&search, &extract(playlist), false, &mut || false) == Some(true)
        })
        .collect()
}

/// The playlists whose name matches a query, or that hold a video whose
/// title and channel match it, in their order. `None` when cancelled.
pub fn filter_playlists_by_search_async<'a, T>(
    playlists: &'a [T],
    query: &str,
    match_videos: bool,
    locale: Option<&str>,
    extract: impl Fn(&T) -> PlaylistSearchInput,
    is_cancelled: &mut dyn FnMut() -> bool,
) -> Option<Vec<&'a T>> {
    let options = LocalSearchOptions {
        locale: locale.unwrap_or("en-US").to_string(),
        ..Default::default()
    };
    let Some(search) = create_local_search(query, &options) else {
        return Some(playlists.iter().collect());
    };
    let mut matches = Vec::new();
    for playlist in playlists {
        if is_cancelled() {
            return None;
        }
        match playlist_matches(&search, &extract(playlist), match_videos, is_cancelled) {
            Some(true) => matches.push(playlist),
            Some(false) => {}
            None => return None,
        }
    }
    Some(matches)
}

/// Reads the fields that a playlist search reads, through the caller's
/// extractor, so a reactive effect can track them.
pub fn read_playlist_search_fields<T>(
    playlists: &[T],
    match_videos: bool,
    extract: impl Fn(&T) -> PlaylistSearchInput,
) {
    for playlist in playlists {
        let input = extract(playlist);
        if match_videos {
            let _ = input.videos;
        }
    }
}

// --- textSearch.js helpers, inlined ---

/// Normalizes search text without losing words written in non-Latin scripts.
pub fn normalize_search_text(value: &str, locale: &str) -> String {
    let lowercase = lower_case(value, locale);
    let folded: String = if lowercase.is_ascii() {
        lowercase
    } else {
        lowercase.chars().flat_map(fold_latin_letter).collect()
    };
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lower_case(value: &str, locale: &str) -> String {
    // Turkish and Azerbaijani dotless ı stays a letter of its own.
    if locale.starts_with("tr") || locale.starts_with("az") {
        value
            .chars()
            .flat_map(|c| match c {
                'I' => vec!['ı'],
                'İ' => vec!['i', '\u{307}'],
                _ => c.to_lowercase().collect(),
            })
            .collect()
    } else {
        value.to_lowercase()
    }
}

/// Decomposition plus mark stripping plus the Latin letters that have no
/// decomposition but are commonly typed without their stroke or as two
/// letters, such as "strasse" for "straße", for one lowercase character.
fn fold_latin_letter(c: char) -> Vec<char> {
    let folded: &str = match c {
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'ø' => "o",
        'ł' => "l",
        'đ' | 'ð' => "d",
        'þ' => "th",
        'ħ' => "h",
        'ŧ' => "t",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' | 'ạ' | 'ả' | 'ấ'
        | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế'
        | 'ề' | 'ể' | 'ễ' | 'ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' | 'ị' | 'ỉ' =>
        {
            // Dotless ı is its own letter in Turkish text; JS keeps it.
            if c == 'ı' {
                return vec![c];
            }
            "i"
        }
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ȍ' | 'ȏ' | 'ọ' | 'ỏ' | 'ố' | 'ồ'
        | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ȕ' | 'ȗ' | 'ụ' | 'ủ'
        | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => "u",
        'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        '\u{300}'..='\u{36f}' => "",
        _ => return vec![c],
    };
    folded.chars().collect()
}

/// The characters text contains, as bits of a number, which characters can
/// share. A text without a character's bit lacks the character.
pub fn text_character_mask(text: &str) -> u32 {
    text.chars()
        .fold(0, |mask, c| mask | (1 << (c as u32 & 31)))
}

fn allowed_edits(query_len: usize) -> usize {
    if query_len >= 7 {
        2
    } else if query_len >= 4 {
        1
    } else {
        0
    }
}

/// The number of characters of the query that the mask's text lacks.
fn missing_characters(query: &[char], mask: u32, ignore_spaces: bool) -> usize {
    query
        .iter()
        .filter(|&&c| mask & (1 << (c as u32 & 31)) == 0 && !(ignore_spaces && c == ' '))
        .count()
}

/// True if `mask` is definitely missing more than `max_missing` distinct
/// characters from `query_mask` (max_missing in 0..=2).
fn exceeds_missing_bit_bound(query_mask: u32, mask: u32, max_missing: usize) -> bool {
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

/// The edit distance between `first` and `second`, or `None` once it
/// exceeds `maximum`. Damerau-Levenshtein with adjacent transpositions.
fn edit_distance(first: &[char], second: &[char], maximum: usize) -> Option<usize> {
    let mut first_start = 0;
    let mut first_end = first.len();
    let mut second_start = 0;
    let mut second_end = second.len();
    // Matching boundary characters never increase the optimal distance.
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
    let first = &first[first_start..first_end];
    let second = &second[second_start..second_end];
    if first.is_empty() {
        return (second.len() <= maximum).then_some(second.len());
    }
    if second.is_empty() {
        return (first.len() <= maximum).then_some(first.len());
    }
    if first.len() == 1 && second.len() == 1 {
        return Some(1);
    }
    if first.len() == 2 && second.len() == 2 && first[0] == second[1] && first[1] == second[0] {
        return Some(1);
    }
    let inf = maximum + 1;
    let length = second.len();
    let mut previous_previous = vec![inf; length + 2];
    let mut previous: Vec<usize> = (0..=length).chain([inf]).collect();
    let mut current = vec![inf; length + 2];
    for row in 1..=first.len() {
        let band_start = 1.max(row.saturating_sub(maximum));
        let band_end = length.min(row + maximum);
        let character = first[row - 1];
        let border = if band_start == 1 { row } else { inf };
        current[band_start - 1] = border;
        let mut minimum = border;
        for column in band_start..=band_end {
            let sc = second[column - 1];
            let mut best = previous[column] + 1;
            best = best.min(current[column - 1] + 1);
            best = best.min(previous[column - 1] + usize::from(character != sc));
            if row > 1 && column > 1 && character == second[column - 2] && first[row - 2] == sc {
                best = best.min(previous_previous[column - 2] + 1);
            }
            current[column] = best;
            minimum = minimum.min(best);
        }
        if minimum > maximum {
            return None;
        }
        current[band_end + 1] = inf;
        std::mem::swap(&mut previous_previous, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    (previous[length] <= maximum).then_some(previous[length])
}

/// Scores the subsequence match of `query` in `candidate`, optionally
/// ignoring the candidate's spaces; `None` when there is none.
fn subsequence_score(query: &[char], candidate: &[char], skip_spaces: bool) -> Option<f64> {
    if query.len() < 3 {
        return None;
    }
    let mut matched = 0;
    let mut first = 0;
    let mut last = 0;
    let mut position = 0;
    for &character in candidate {
        if matched == query.len() {
            break;
        }
        if skip_spaces && character == ' ' {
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
        return None;
    }
    let span = last - first + 1;
    (span <= query.len() * 2 + 2).then(|| 12.0 + first as f64 / 4.0 + (span - query.len()) as f64)
}

/// Boolean fast path for a fuzzy match when the caller already verified
/// the candidate does not contain the query.
pub fn has_fuzzy_text_match(
    query: &str,
    candidate: &str,
    candidate_mask: u32,
    query_mask: u32,
    compact_query_mask: u32,
    compact_query: &str,
) -> bool {
    let query_chars: Vec<char> = query.chars().collect();
    if query_chars.len() < 3 {
        return false;
    }
    let edits = allowed_edits(query_chars.len());
    if !exceeds_missing_bit_bound(query_mask, candidate_mask, edits) {
        let missing = if query_mask & !candidate_mask == 0 {
            0
        } else {
            missing_characters(&query_chars, candidate_mask, false)
        };
        if missing <= edits {
            for word in candidate.split(' ') {
                let word_chars: Vec<char> = word.chars().collect();
                let diff = query_chars.len().abs_diff(word_chars.len());
                if diff <= edits {
                    let word_mask = text_character_mask(word);
                    if !exceeds_missing_bit_bound(query_mask, word_mask, edits)
                        && (query_mask & !word_mask == 0
                            || missing_characters(&query_chars, word_mask, false) <= edits)
                    {
                        if edits > 0 && edit_distance(&query_chars, &word_chars, edits).is_some() {
                            return true;
                        }
                        if subsequence_score(&query_chars, &word_chars, false).is_some() {
                            return true;
                        }
                    }
                } else if missing == 0 && word_chars.len() >= query_chars.len() {
                    let word_mask = text_character_mask(word);
                    if query_mask & !word_mask == 0
                        && subsequence_score(&query_chars, &word_chars, false).is_some()
                    {
                        return true;
                    }
                }
            }
        }
    }

    if compact_query_mask & !candidate_mask != 0 {
        return false;
    }
    let compact_chars: Vec<char> = compact_query.chars().collect();
    let candidate_chars: Vec<char> = candidate.chars().collect();
    subsequence_score(&compact_chars, &candidate_chars, true).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Video {
        title: Option<String>,
        author: Option<String>,
    }

    fn videos() -> Vec<Video> {
        vec![
            Video {
                title: Some("city night walking tour".into()),
                author: Some("Example Channel".into()),
            },
            Video {
                title: Some("Another video".into()),
                author: Some("Other creator".into()),
            },
            Video {
                title: Some("city river walking tour".into()),
                author: Some("Example Channel".into()),
            },
        ]
    }

    fn extract(video: &Video) -> Vec<FieldValue> {
        vec![
            video
                .title
                .clone()
                .map(FieldValue::Text)
                .unwrap_or_default(),
            video
                .author
                .clone()
                .map(FieldValue::Text)
                .unwrap_or_default(),
        ]
    }

    fn search<'a>(items: &'a [Video], query: &str) -> Vec<&'a Video> {
        filter_by_search(
            items,
            query,
            &VIDEO_SEARCH_FIELDS,
            &LocalSearchOptions::default(),
            extract,
        )
    }

    fn search_options<'a>(
        items: &'a [Video],
        query: &str,
        options: &LocalSearchOptions,
    ) -> Vec<&'a Video> {
        filter_by_search(items, query, &VIDEO_SEARCH_FIELDS, options, extract)
    }

    #[test]
    fn search_matches_separated_and_reordered_terms_while_preserving_order() {
        let videos = videos();
        assert_eq!(search(&videos, "city tour"), vec![&videos[0], &videos[2]]);
        assert_eq!(
            search(&videos, " tour   city "),
            vec![&videos[0], &videos[2]]
        );
    }

    #[test]
    fn search_matches_every_term_across_fields_and_tolerates_typos() {
        let videos = videos();
        assert_eq!(search(&videos, "night exmaple"), vec![&videos[0]]);
        assert!(search(&videos, "night zzzzzz").is_empty());
    }

    #[test]
    fn search_handles_missing_metadata_and_empty_queries() {
        let missing = vec![
            Video {
                title: None,
                author: None,
            },
            Video {
                title: None,
                author: None,
            },
        ];
        assert!(search(&missing, "night").is_empty());
        let videos = videos();
        assert_eq!(search(&videos, "   ").len(), videos.len());
        assert_eq!(search(&videos, "\"\"").len(), videos.len());
    }

    #[test]
    fn search_retains_case_sensitive_matching_without_fuzzy_terms() {
        let videos = videos();
        let options = LocalSearchOptions {
            case_sensitive: true,
            ..Default::default()
        };
        assert!(search_options(&videos, "City tour", &options).is_empty());
        assert_eq!(
            search_options(&videos, "city tour", &options),
            vec![&videos[0], &videos[2]]
        );
        assert!(search_options(&videos, "exmaple", &options).is_empty());
    }

    #[test]
    fn search_normalizes_case_and_accents_for_the_default_search() {
        let records = vec![Video {
            title: Some("Résumé vidéo".into()),
            author: Some("Créateur".into()),
        }];
        assert_eq!(search(&records, "VIDEO resume"), vec![&records[0]]);
        let options = LocalSearchOptions {
            case_sensitive: true,
            ..Default::default()
        };
        assert!(search_options(&records, "resume", &options).is_empty());
    }

    #[test]
    fn quoted_phrases_match_only_as_typed() {
        let videos = videos();
        assert_eq!(search(&videos, "\"walking tour\" river"), vec![&videos[2]]);
        assert!(search(&videos, "\"tour walking\"").is_empty());
        assert!(search(&videos, "\"exmaple\"").is_empty());
        // An unclosed quote doesn't become part of the term.
        assert_eq!(search(&videos, "\"river"), vec![&videos[2]]);
    }

    #[test]
    fn exact_fields_only_match_terms_as_typed_and_identifiers_the_whole_query() {
        // title fuzzy, description exact, id identifier.
        let fields = define_search_fields(1, 1, 1);
        let records = vec![
            vec![
                FieldValue::Text("Morning show".into()),
                FieldValue::Text("Cooking pasta at home".into()),
                FieldValue::Text("UCzq81ab".into()),
            ],
            vec![
                FieldValue::Text("Evening show".into()),
                FieldValue::Text("A walk in the park".into()),
                FieldValue::Text("UCxy22cd".into()),
            ],
        ];
        let run = |query: &str| {
            filter_by_search(
                &records,
                query,
                &fields,
                &LocalSearchOptions::default(),
                |r| r.clone(),
            )
        };
        assert_eq!(run("mornign pasta"), vec![&records[0]]);
        assert!(run("pastaa").is_empty());
        assert_eq!(run("UCzq81"), vec![&records[0]]);
        assert!(run("uczq18").is_empty());
        // Short terms don't match parts of identifiers.
        assert!(run("show 22").is_empty());
    }

    #[test]
    fn computed_and_list_fields_are_searched_and_edited_records_are_searched_again() {
        let fields = define_search_fields(1, 0, 0);
        let record = vec![FieldValue::List(vec![
            "First part".into(),
            "Second part".into(),
        ])];
        let records = vec![record];
        assert_eq!(
            filter_by_search(
                &records,
                "secnod",
                &fields,
                &LocalSearchOptions::default(),
                |r| r.clone()
            ),
            vec![&records[0]]
        );
        let mut video = vec![Video {
            title: Some("Morning show".into()),
            author: Some("Example".into()),
        }];
        assert!(search(&video, "evening").is_empty());
        video[0].title = Some("Evening show".into());
        assert_eq!(search(&video, "evening"), vec![&video[0]]);
    }

    #[test]
    fn batched_search_preserves_matches_and_order_for_a_large_library() {
        let library: Vec<Video> = (0..5000)
            .map(|index| Video {
                title: Some(format!("Night city tour {index}")),
                author: Some(
                    if index % 2 == 1 {
                        "Example Channel"
                    } else {
                        "Other Channel"
                    }
                    .into(),
                ),
            })
            .collect();
        for (query, case_sensitive, locale) in [
            ("night exmaple", false, "en-US"),
            ("Night", true, "en-US"),
            ("tour", false, "de-DE"),
        ] {
            let options = LocalSearchOptions {
                case_sensitive,
                locale: locale.to_string(),
            };
            let batched = filter_by_search_async(
                &library,
                query,
                &VIDEO_SEARCH_FIELDS,
                &options,
                extract,
                &mut || false,
            );
            assert_eq!(batched, Some(search_options(&library, query, &options)));
        }
        let mut cancellation_checks = 0;
        let cancelled = filter_by_search_async(
            &library,
            "exmaple",
            &VIDEO_SEARCH_FIELDS,
            &LocalSearchOptions::default(),
            extract,
            &mut || {
                cancellation_checks += 1;
                cancellation_checks > 1
            },
        );
        assert_eq!(cancelled, None);
    }

    #[test]
    fn playlists_match_by_name_or_by_their_videos_when_asked() {
        let playlists = vec![
            PlaylistSearchInput {
                playlist_name: Some("Road trip songs".into()),
                videos: Some(vec![(Some("Evening drive".into()), Some("Example".into()))]),
            },
            PlaylistSearchInput {
                playlist_name: Some("Cooking".into()),
                videos: Some(vec![(
                    Some("Pasta at home".into()),
                    Some("Example Kitchen".into()),
                )]),
            },
            PlaylistSearchInput {
                playlist_name: None,
                videos: Some(vec![(Some("Pasta again".into()), Some("Example".into()))]),
            },
        ];
        let extract = |playlist: &PlaylistSearchInput| playlist.clone();
        assert_eq!(
            filter_playlists_by_search(&playlists, "raod trip", None, extract),
            vec![&playlists[0]]
        );
        assert_eq!(
            filter_playlists_by_search_async(
                &playlists,
                "psata",
                false,
                None,
                extract,
                &mut || false
            ),
            Some(Vec::new())
        );
        assert_eq!(
            filter_playlists_by_search_async(&playlists, "psata", true, None, extract, &mut || {
                false
            }),
            Some(vec![&playlists[1]])
        );
        assert_eq!(
            filter_playlists_by_search_async(&playlists, "  ", true, None, extract, &mut || false),
            Some(playlists.iter().collect())
        );
    }
}
