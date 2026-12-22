//! Settings-search text matching, ported from
//! `src/renderer/helpers/settingsSearch.js`
//! (`normalizeSettingsSearchText`, `settingsSearchDetailsMatch`,
//! `rankSettingsSearchMatch`, `searchSettings`,
//! `splitSettingsSearchLabel`, `findSettingsSearchTarget`).
//!
//! Caller boundary: building the search index (sections, visibility
//! rules, locale messages), locale-specific casing beyond Unicode
//! lowercase, and full NFKD decomposition stay with the caller;
//! this module lowercases, decomposes the common Latin-1 accented
//! letters to base plus combining mark as NFKD does, and collapses
//! whitespace. Preserved quirks: ranks run 0 (exact label) to 6
//! (mid-word label), details/keywords only match at word starts
//! except in unspaced scripts, and equal ranks keep input order.

/// Lowercase, decompose common accents, collapse whitespace, trim.
pub fn normalize_text(value: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in value.chars() {
        for lower in ch.to_lowercase() {
            if lower.is_whitespace() {
                pending_space = !out.is_empty();
                continue;
            }
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            push_decomposed(&mut out, lower);
        }
    }
    out
}

fn push_decomposed(out: &mut String, ch: char) {
    // NFKD for the Latin-1 letters: base letter plus combining mark.
    let (base, mark) = match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => (
            'a',
            [
                '\u{300}', '\u{301}', '\u{302}', '\u{303}', '\u{308}', '\u{30a}',
            ][ch as usize - 'à' as usize],
        ),
        'è' | 'é' | 'ê' | 'ë' => (
            'e',
            ['\u{300}', '\u{301}', '\u{302}', '\u{308}'][ch as usize - 'è' as usize],
        ),
        'ì' | 'í' | 'î' | 'ï' => (
            'i',
            ['\u{300}', '\u{301}', '\u{302}', '\u{308}'][ch as usize - 'ì' as usize],
        ),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => (
            'o',
            ['\u{300}', '\u{301}', '\u{302}', '\u{303}', '\u{308}'][ch as usize - 'ò' as usize],
        ),
        'ù' | 'ú' | 'û' | 'ü' => (
            'u',
            ['\u{300}', '\u{301}', '\u{302}', '\u{308}'][ch as usize - 'ù' as usize],
        ),
        'ý' | 'ÿ' => ('y', if ch == 'ý' { '\u{301}' } else { '\u{308}' }),
        'ñ' => ('n', '\u{303}'),
        'ç' => ('c', '\u{327}'),
        _ => {
            out.push(ch);
            return;
        }
    };
    out.push(base);
    out.push(mark);
}

fn is_unspaced_script(ch: char) -> bool {
    // Han, Hiragana, Katakana, Thai, Lao, Khmer, Myanmar ranges.
    matches!(ch,
        '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}'
        | '\u{3040}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}'
        | '\u{0e00}'..='\u{0e7f}' | '\u{0e80}'..='\u{0eff}'
        | '\u{1780}'..='\u{17ff}' | '\u{1000}'..='\u{109f}')
}

fn words(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&ch) {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// Whether a normalized query starts one of the words of normalized
/// details; unspaced-script queries match anywhere.
pub fn details_match(normalized_details: &str, normalized_query: &str) -> bool {
    if normalized_query.chars().any(is_unspaced_script) {
        return normalized_details.contains(normalized_query);
    }
    let query = words(normalized_query);
    !query.is_empty() && format!(" {}", words(normalized_details)).contains(&format!(" {query}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchMatch {
    pub label: String,
    pub details: Option<String>,
    pub keywords: Vec<String>,
    pub setting_key: Option<String>,
}

/// How well a setting matches a normalized query, 0 to 6, or `None`.
pub fn rank_match(entry: &SearchMatch, query: &str) -> Option<u8> {
    let label = normalize_text(&entry.label);
    if label == query {
        return Some(0);
    }
    if label.starts_with(query) {
        return Some(1);
    }
    if details_match(&label, query) {
        return Some(2);
    }
    let query_words: Vec<&str> = query.split(' ').collect();
    if query_words.len() > 1 && query_words.iter().all(|word| details_match(&label, word)) {
        return Some(3);
    }
    if entry
        .keywords
        .iter()
        .any(|keyword| details_match(&normalize_text(keyword), query))
    {
        return Some(4);
    }
    if let Some(details) = &entry.details {
        if details_match(&normalize_text(details), query) {
            return Some(5);
        }
    }
    if label.contains(query) {
        return Some(6);
    }
    None
}

/// Indices into `entries` (already in section/menu order) that match
/// `query`, best first, stable for equal ranks, capped at `limit`.
pub fn search(entries: &[SearchMatch], query: &str, limit: usize) -> Vec<usize> {
    let normalized = normalize_text(query);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(u8, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| rank_match(entry, &normalized).map(|rank| (rank, i)))
        .collect();
    ranked.sort_by_key(|&(rank, _)| rank);
    ranked.truncate(limit);
    ranked.into_iter().map(|(_, i)| i).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct LabelPart {
    pub text: String,
    pub matched: bool,
}

/// Split a label into matched and unmatched parts for emphasis,
/// preferring a match at a word start and marking each query word
/// when the whole query is not in the label.
pub fn split_label(label: &str, query: &str) -> Vec<LabelPart> {
    // Normalized form plus, per normalized char, the byte range of
    // the label character it came from.
    let mut normalized = String::new();
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    for (offset, ch) in label.char_indices() {
        let mut piece = String::new();
        for lower in ch.to_lowercase() {
            if lower.is_whitespace() {
                piece.push(' ');
            } else {
                push_decomposed(&mut piece, lower);
            }
        }
        for _ in piece.chars() {
            starts.push(offset);
            ends.push(offset + ch.len_utf8());
        }
        normalized.push_str(&piece);
    }
    let normalized_chars: Vec<char> = normalized.chars().collect();
    let is_word_start = |index: usize| index == 0 || !normalized_chars[index - 1].is_alphanumeric();
    let find = |text: &str| -> Option<usize> {
        let needle: Vec<char> = text.chars().collect();
        if needle.is_empty() || needle.len() > normalized_chars.len() {
            return None;
        }
        let mut first = None;
        for index in 0..=normalized_chars.len() - needle.len() {
            if normalized_chars[index..index + needle.len()] == needle[..] {
                if is_word_start(index) {
                    return Some(index);
                }
                if first.is_none() {
                    first = Some(index);
                }
            }
        }
        first
    };
    let normalized_query = normalize_text(query);
    if normalized_query.is_empty() {
        return vec![LabelPart {
            text: label.to_string(),
            matched: false,
        }];
    }
    let terms: Vec<&str> = if find(&normalized_query).is_none() {
        normalized_query.split(' ').collect()
    } else {
        vec![normalized_query.as_str()]
    };
    let mut ranges: Vec<(usize, usize)> = terms
        .iter()
        .filter_map(|term| {
            find(term).map(|index| (starts[index], ends[index + term.chars().count() - 1]))
        })
        .collect();
    ranges.sort_unstable();
    let mut parts = Vec::new();
    let mut position = 0;
    for (start, end) in ranges {
        if end <= position {
            continue;
        }
        let from = start.max(position);
        if from > position {
            parts.push(LabelPart {
                text: label[position..from].to_string(),
                matched: false,
            });
        }
        parts.push(LabelPart {
            text: label[from..end].to_string(),
            matched: true,
        });
        position = end;
    }
    if position < label.len() {
        parts.push(LabelPart {
            text: label[position..].to_string(),
            matched: false,
        });
    }
    parts
}

/// The unique entry a navigation label (or, failing that, a setting
/// key) identifies, as `(section, index)`; `None` when ambiguous.
pub fn find_target(
    sections: &[(&str, &[SearchMatch])],
    labels: &[&str],
    setting_key: Option<&str>,
) -> Option<(String, usize)> {
    for label in labels {
        let targets: Vec<(String, usize)> = sections
            .iter()
            .flat_map(|(section, matches)| {
                matches
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.label == *label)
                    .map(|(i, _)| (section.to_string(), i))
                    .collect::<Vec<_>>()
            })
            .collect();
        if targets.len() == 1 {
            return targets.into_iter().next();
        }
    }
    let targets: Vec<(String, usize)> = match setting_key {
        Some(key) => sections
            .iter()
            .flat_map(|(section, matches)| {
                matches
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.setting_key.as_deref() == Some(key))
                    .map(|(i, _)| (section.to_string(), i))
                    .collect::<Vec<_>>()
            })
            .collect(),
        None => Vec::new(),
    };
    if targets.len() == 1 {
        targets.into_iter().next()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str) -> SearchMatch {
        SearchMatch {
            label: label.to_string(),
            details: None,
            keywords: Vec::new(),
            setting_key: None,
        }
    }

    #[test]
    fn normalize_collapses_and_decomposes() {
        assert_eq!(normalize_text("  Café   AU\nLait "), "cafe\u{301} au lait");
        assert_eq!(normalize_text(""), "");
    }

    #[test]
    fn details_match_word_starts_only() {
        assert!(details_match("download ads here", "ads"));
        assert!(!details_match("downloads", "ads"));
        assert!(details_match("設定画面", "定画"));
        assert!(!details_match("anything", "  "));
    }

    #[test]
    fn ranks_follow_label_keyword_details_order() {
        assert_eq!(rank_match(&entry("Ads"), "ads"), Some(0));
        assert_eq!(rank_match(&entry("Ads blocker"), "ads"), Some(1));
        assert_eq!(rank_match(&entry("Block ads"), "ads"), Some(2));
        assert_eq!(rank_match(&entry("Block all ads"), "ads block"), Some(3));
        let mut kw = entry("Downloads");
        kw.keywords = vec!["ads".to_string()];
        assert_eq!(rank_match(&kw, "ads"), Some(4));
        let mut det = entry("Downloads");
        det.details = Some("ads included".to_string());
        assert_eq!(rank_match(&det, "ads"), Some(5));
        assert_eq!(rank_match(&entry("Downloads"), "ads"), Some(6));
        assert_eq!(rank_match(&entry("Downloads"), "xyz"), None);
    }

    #[test]
    fn search_is_stable_and_limited() {
        let entries = vec![entry("Block ads"), entry("Ads"), entry("Ads blocker")];
        assert_eq!(search(&entries, "ads", usize::MAX), vec![1, 2, 0]);
        assert_eq!(search(&entries, "ads", 1), vec![1]);
        assert!(search(&entries, "  ", usize::MAX).is_empty());
    }

    #[test]
    fn split_prefers_word_start_and_marks_query_words() {
        let parts = split_label("Downloads and Ads", "ads");
        assert_eq!(
            parts,
            vec![
                LabelPart {
                    text: "Downloads and ".into(),
                    matched: false
                },
                LabelPart {
                    text: "Ads".into(),
                    matched: true
                },
            ]
        );
        let parts = split_label("Block all ads", "ads block");
        assert_eq!(parts.iter().filter(|p| p.matched).count(), 2);
        assert!(!split_label("Ads", "")[0].matched);
    }

    #[test]
    fn find_target_needs_uniqueness() {
        let a = vec![entry("Ads")];
        let b = vec![entry("Ads"), entry("Other")];
        let sections: Vec<(&str, &[SearchMatch])> = vec![("one", &a), ("two", &b)];
        assert_eq!(
            find_target(&sections, &["Other"], None),
            Some(("two".into(), 1))
        );
        assert_eq!(find_target(&sections, &["Ads"], None), None);
    }
}
