//! Text search, ported from `src/renderer/helpers/textSearch.js`.
//! Tests mirror `tests/unit/text-search.test.mjs`.
//!
//! Caller boundary: lengths, indexes, and scores count UTF-16 code units,
//! exactly as JS `length`/`charCodeAt` do, so astral characters occupy two
//! positions. Normalization lowercases (with Turkish/Azeri casing for
//! `tr`/`az` locales), strips combining marks after decomposition, and
//! folds the Latin letters that have no decomposition; decomposition
//! covers Latin-1 and common Latin Extended letters plus compatibility
//! ligatures, which is where the JS NFKD pass changes search text.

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

    #[test]
    fn normalization_preserves_unicode_casing_across_locales() {
        // Expected values are the JS formula: locale lowercase, NFKD, strip
        // marks, ß to ss, collapse spaces.
        let cases: [(&str, &str, &str); 9] = [
            ("en-US", "  Résumé  VIDÉO ", "resume video"),
            ("de-DE", "Straße ÜBER GROẞARTIG", "strasse uber grossartig"),
            ("en-US", "ΟΣ ΟΣΟΣ ΣΑΣ", "ος οσος σας"),
            ("tr", "I İ ı i", "ı i ı i"),
            ("en-US", "I İ ı i", "i i ı i"),
            ("en-US", "I\u{0301} J\u{0300}", "i j"),
            ("en-US", "K ﬃ ÅÄÖ", "k ffi aao"),
            ("en-US", "日本語の字幕 😀", "日本語の字幕 😀"),
            (
                "en-US",
                "Straße Øresund Łódź Æsir Þór",
                "strasse oresund lodz aesir thor",
            ),
        ];
        for (locale, text, expected) in cases {
            assert_eq!(
                normalize_search_text(text, locale),
                expected,
                "{locale}: {text}"
            );
        }
    }

    fn reference_distance(first: &[u16], second: &[u16]) -> usize {
        let mut rows: Vec<Vec<usize>> = (0..=first.len())
            .map(|row| {
                let mut cells = vec![row; second.len() + 1];
                cells[0] = row;
                cells
            })
            .collect();
        for column in 0..=second.len() {
            rows[0][column] = column;
        }
        for row in 1..=first.len() {
            for column in 1..=second.len() {
                rows[row][column] = (rows[row - 1][column] + 1)
                    .min(rows[row][column - 1] + 1)
                    .min(
                        rows[row - 1][column - 1]
                            + usize::from(first[row - 1] != second[column - 1]),
                    );
                if row > 1
                    && column > 1
                    && first[row - 1] == second[column - 2]
                    && first[row - 2] == second[column - 1]
                {
                    rows[row][column] = rows[row][column].min(rows[row - 2][column - 2] + 1);
                }
            }
        }
        rows[first.len()][second.len()]
    }

    fn reference_subsequence_score(query: &str, candidate: &str) -> f64 {
        match find_subsequence_indexes(query, candidate) {
            None => f64::INFINITY,
            Some(indexes) => {
                let gaps: usize = indexes.windows(2).map(|pair| pair[1] - pair[0] - 1).sum();
                12.0 + indexes[0] as f64 / 4.0 + gaps as f64
            }
        }
    }

    fn reference_score(query: &str, candidate: &str) -> f64 {
        let query_units = code_units(query);
        let candidate_units = code_units(candidate);
        let edits = allowed_edits(&query_units);
        if edits > 0 && query_units.len().abs_diff(candidate_units.len()) <= edits {
            let distance = reference_distance(&query_units, &candidate_units);
            if distance <= edits {
                return 8.0
                    + distance as f64 * 2.0
                    + query_units.len().abs_diff(candidate_units.len()) as f64 / 4.0;
            }
        }
        reference_subsequence_score(query, candidate)
    }

    #[test]
    fn fuzzy_scoring_preserves_edits_swaps_and_subsequences() {
        let words = [
            "",
            "a",
            "abc",
            "abcd",
            "abdc",
            "acbd",
            "acb",
            "cabd",
            "abcdefg",
            "abcedfg",
            "bacdefg",
            "abdefg",
            "aabcdefg",
            "abxdeyg",
            "axbyczd",
            "übertragung",
            "ubetragung",
            "日本語の字幕",
            "日本語字幕",
            "😀abcdefg",
            "abcdef😀g",
        ];
        for query in words {
            for candidate in words {
                assert_eq!(
                    fuzzy_word_score(query, candidate),
                    reference_score(query, candidate),
                    "{query} / {candidate}"
                );
            }
        }
        // The JS test's seeded random words, same generator.
        let mut seed: u32 = 123;
        let mut random = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f64 / 2f64.powi(32)
        };
        for sample in 0..2000 {
            let word = |random: &mut dyn FnMut() -> f64| -> String {
                (0..3 + (random() * 10.0) as usize)
                    .map(|_| "abcd".chars().nth((random() * 4.0) as usize).unwrap())
                    .collect()
            };
            let query = word(&mut random);
            let mut candidate = word(&mut random);
            if sample % 2 == 0 {
                let mut characters: Vec<char> = query.chars().collect();
                for _ in 0..1 + sample % 3 {
                    let index = (random() * characters.len() as f64) as usize;
                    match (random() * 4.0) as usize {
                        0 => characters.insert(
                            index,
                            "abcd".chars().nth((random() * 4.0) as usize).unwrap(),
                        ),
                        1 => {
                            characters.remove(index);
                        }
                        2 => {
                            characters[index] =
                                "abcd".chars().nth((random() * 4.0) as usize).unwrap()
                        }
                        _ if index + 1 < characters.len() => characters.swap(index, index + 1),
                        _ => {}
                    }
                }
                candidate = characters.into_iter().collect();
            }
            assert_eq!(
                fuzzy_word_score(&query, &candidate),
                reference_score(&query, &candidate),
                "{query} / {candidate}"
            );
        }
    }

    fn reference_text_score(query: &str, candidate: &str) -> f64 {
        if candidate == query {
            return 0.0;
        }
        if candidate.starts_with(query) {
            return 1.0
                + (candidate.encode_utf16().count() - query.encode_utf16().count()) as f64 / 100.0;
        }
        let words: Vec<&str> = candidate.split(' ').collect();
        let mut best = f64::INFINITY;
        for (index, word) in words.iter().enumerate() {
            if *word == query {
                return 2.0 + index as f64 / 100.0;
            }
            if word.starts_with(query) {
                best = best.min(3.0 + index as f64 / 100.0);
            }
        }
        if let Some(position) = candidate.find(query) {
            let position = candidate[..position].encode_utf16().count();
            best = best.min(4.0 + position as f64 / 100.0);
        }
        for (index, word) in words.iter().enumerate() {
            best = best.min(reference_score(query, word) + index as f64 / 100.0);
        }
        best.min(
            reference_subsequence_score(&query.replace(' ', ""), &candidate.replace(' ', "")) + 4.0,
        )
    }

    #[test]
    fn text_scoring_finds_the_best_match() {
        // Only the text without its spaces matches a query with more spaces than edits
        assert_eq!(fuzzy_text_score("a b c d", "abcd", None), 16.0);
        assert_eq!(reference_text_score("a b c d", "abcd"), 16.0);
        let mut seed: u32 = 321;
        let mut random = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f64 / 2f64.powi(32)
        };
        let alphabet: Vec<char> = "abcd  ü😀".chars().collect();
        for sample in 0..20000 {
            let text = |random: &mut dyn FnMut() -> f64, length: usize| -> String {
                (0..length)
                    .map(|_| alphabet[((random() * 9.0) as usize) % alphabet.len()])
                    .collect()
            };
            let candidate_len = (random() * 24.0) as usize;
            let candidate = text(&mut random, candidate_len);
            let candidate_chars: Vec<char> = candidate.chars().collect();
            let start = (random() * candidate_chars.len() as f64) as usize;
            let query = if sample % 3 == 0 {
                {
                    let len = 1 + (random() * 9.0) as usize;
                    text(&mut random, len)
                }
            } else {
                let length = 1 + (random() * 9.0) as usize;
                candidate_chars[start..(start + length).min(candidate_chars.len())]
                    .iter()
                    .collect()
            };
            assert_eq!(
                fuzzy_text_score(&query, &candidate, None),
                reference_text_score(&query, &candidate),
                "{query} / {candidate}"
            );
        }
    }

    #[test]
    fn find_bar_matches_keep_offsets_when_lowercase_is_longer() {
        // 'İ' lowercases to 'i' and a combining dot, two code units for one.
        let text = "İx İX";
        assert_eq!(find_text_matches(text, "x"), [(1, 2), (4, 5)]);
        assert_eq!(find_text_matches(text, "İX"), [(0, 2), (3, 5)]);
        // Lowercasing keeps its context in such text: a final 'Σ' still becomes 'ς'
        assert_eq!(find_text_matches("ΟΣ İ", "ος"), [(0, 2)]);
    }
}
