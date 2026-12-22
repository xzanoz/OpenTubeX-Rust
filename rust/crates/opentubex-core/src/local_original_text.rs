//! Port of `isOriginalLocalText` from
//! `src/renderer/helpers/api/local-feed-parsers.js`: whether text runs
//! show the original text rather than YouTube's translation of it.
//!
//! Caller boundary: youtubei.js runs arrive as plain text plus whether
//! the run carries a truthy `endpoint`; rendering and translation stay
//! with the caller. Only letters and digits are compared, as in the
//! source. Rust `char::is_alphanumeric` and `char::is_whitespace` stand
//! in for the JavaScript `\p{L}\p{N}` and `\s` classes, and positions
//! count Unicode scalar values instead of UTF-16 code units. The tests
//! mirror the `isOriginalLocalText` cases in
//! `tests/unit/local-watch-metadata.test.mjs`, plus branches it misses.

/// One text or emoji run, as far as this check reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRun<'a> {
    pub text: &'a str,
    /// `'endpoint' in run && run.endpoint` in the source.
    pub has_endpoint: bool,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

/// Whether the original text up to `end` can be the `links` link runs
/// seen since `position`: 2 if it can, 1 if it can but the text after
/// it does not start after whitespace like after a link, 0 if only a
/// later end can, -1 if no later end can.
fn fit_links(
    end: usize,
    position: usize,
    links: usize,
    text_len: usize,
    offsets: &[usize],
    original: &[char],
) -> i8 {
    if links == 0 {
        return if end == position { 2 } else { -1 };
    }
    if end == position {
        return 0;
    }
    let slice = &original[offsets[position]..=offsets[end - 1]];
    let words = slice
        .split(|c: &char| c.is_whitespace())
        .filter(|word| word.iter().any(|c| is_word_char(*c)))
        .count();
    if words > links {
        return -1;
    }
    if end == text_len
        || original[offsets[end - 1] + 1..offsets[end]]
            .iter()
            .any(|c| c.is_whitespace())
    {
        2
    } else {
        1
    }
}

fn index_of(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || from > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|index| from + index)
}

/// Whether `runs` show `original` rather than a translation of it.
/// Links can show a label instead of their URL, handle, hashtag or
/// time, so the original only needs one word for each of them.
pub fn is_original_local_text(runs: &[TextRun<'_>], original: &str) -> bool {
    let original: Vec<char> = original.chars().collect();
    // The letters and digits of the original, and the position of each
    // of them in the original.
    let mut text: Vec<char> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    for (index, c) in original.iter().enumerate() {
        if is_word_char(*c) {
            text.push(*c);
            offsets.push(index);
        }
    }

    let mut position = 0usize;
    let mut links = 0usize;
    for run in runs {
        if run.has_endpoint {
            links += 1;
            continue;
        }

        let segment: Vec<char> = run.text.chars().filter(|c| is_word_char(*c)).collect();
        if segment.is_empty() {
            continue;
        }
        // Prefer a match after whitespace, as the text can also appear
        // inside a link, like `ATN Bangla` in `@ATNBanglaClips`.
        let mut search_from = position;
        let mut fallback: Option<usize> = None;
        let mut found: Option<usize>;
        loop {
            let index = index_of(&text, &segment, search_from);
            let fit = match index {
                None => -1,
                Some(index) => fit_links(index, position, links, text.len(), &offsets, &original),
            };
            if fit == 1 && fallback.is_none() {
                fallback = index;
            }
            found = index;
            if fit != 0 && fit != 1 {
                if fit == -1 {
                    found = fallback;
                }
                break;
            }
            search_from = index.expect("a fit of 0 or 1 has an index") + 1;
        }
        let Some(index) = found else {
            return false;
        };
        position = index + segment.len();
        links = 0;
    }
    fit_links(text.len(), position, links, text.len(), &offsets, &original) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> TextRun<'_> {
        TextRun {
            text: value,
            has_endpoint: false,
        }
    }

    fn link() -> TextRun<'static> {
        TextRun {
            text: "   / example  ",
            has_endpoint: true,
        }
    }

    #[test]
    fn recognizes_original_text_whose_links_show_a_label() {
        assert!(is_original_local_text(
            &[text("See "), link(), text(".")],
            "See https://example.com."
        ));
        assert!(is_original_local_text(&[link()], "https://example.com"));
        assert!(!is_original_local_text(
            &[link()],
            "Read the notes. https://example.com"
        ));
        assert!(!is_original_local_text(
            &[text("Siehe "), link()],
            "See https://example.com"
        ));
        assert!(is_original_local_text(
            &[text("By "), text("Example"), text(":\nGet "), link()],
            "By *Example*:\n- Get https://example.com"
        ));
        assert!(is_original_local_text(
            &[link(), text(" | "), link(), text("'s podcast")],
            "#first | #second's podcast"
        ));
        assert!(is_original_local_text(
            &[link(), text("\nExample: "), link()],
            "https://example.com/@ExampleClips\nExample: https://example.com/@Example"
        ));
        let mut runs = Vec::new();
        for _ in 0..30 {
            runs.push(link());
            runs.push(text(","));
        }
        runs.push(text("Übersetzt"));
        assert!(!is_original_local_text(
            &runs,
            &format!("{}Original", "https://example.com,".repeat(30))
        ));
    }

    #[test]
    fn plain_text_must_match_in_order() {
        assert!(is_original_local_text(
            &[text("Hello world")],
            "Hello, world!"
        ));
        assert!(is_original_local_text(&[], ""));
        assert!(is_original_local_text(&[text("  !  ")], "?!"));
        assert!(!is_original_local_text(
            &[text("world Hello")],
            "Hello world"
        ));
        assert!(!is_original_local_text(&[text("Hello")], "Hello world"));
        assert!(!is_original_local_text(&[text("Hello world")], "Hello"));
        // Digits count, punctuation does not.
        assert!(is_original_local_text(&[text("Track 07")], "Track #07"));
        assert!(!is_original_local_text(&[text("Track 7")], "Track #07"));
    }

    #[test]
    fn a_link_covers_at_most_one_word() {
        assert!(!is_original_local_text(
            &[link(), text(" end")],
            "two words end"
        ));
        assert!(is_original_local_text(
            &[link(), link(), text(" end")],
            "two words end"
        ));
        // A trailing link with nothing after it still needs its word.
        assert!(!is_original_local_text(&[text("See "), link()], "See"));
        assert!(is_original_local_text(
            &[text("See "), link()],
            "See @example"
        ));
    }
}
