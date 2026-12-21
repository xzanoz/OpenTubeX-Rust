//! Port of `getCommentPlainText` in
//! `src/renderer/components/CommentSection/CommentSection.vue`.
//!
//! The DOM stays with the caller: it passes the comment's identity (the raw
//! object behind Vue's reactive proxy, which is the `WeakMap` key) and a
//! parser that returns an HTML string's text content.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct CommentPlainTextCache {
    entries: HashMap<usize, (String, String)>,
}

impl CommentPlainTextCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_comment_plain_text(
        &mut self,
        comment_id: usize,
        text: Option<&str>,
        parse_html: impl Fn(&str) -> String,
    ) -> String {
        let text = text.unwrap_or("");
        if !text.contains(['<', '&', '\r']) {
            return text.to_string();
        }
        if let Some((cached_text, plain_text)) = self.entries.get(&comment_id) {
            if cached_text == text {
                return plain_text.clone();
            }
        }
        let plain_text = parse_html(text);
        self.entries
            .insert(comment_id, (text.to_string(), plain_text.clone()));
        plain_text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    // Parity with tests/unit/comment-plain-text-cache.test.mjs; the stub
    // DOMParser marks its output with `parsed:`.
    fn parser(parses: &Cell<usize>) -> impl Fn(&str) -> String + '_ {
        move |html| {
            parses.set(parses.get() + 1);
            format!("parsed:{html}")
        }
    }

    #[test]
    fn parses_each_html_comment_once_while_its_text_is_unchanged() {
        let parses = Cell::new(0);
        let mut cache = CommentPlainTextCache::new();
        // Raw and reactive views of a comment share one identity, hence one entry.
        assert_eq!(
            cache.get_comment_plain_text(1, Some("see <a>1:23</a>"), parser(&parses)),
            "parsed:see <a>1:23</a>"
        );
        assert_eq!(
            cache.get_comment_plain_text(2, Some("a &amp; b"), parser(&parses)),
            "parsed:a &amp; b"
        );
        assert_eq!(
            cache.get_comment_plain_text(1, Some("see <a>1:23</a>"), parser(&parses)),
            "parsed:see <a>1:23</a>"
        );
        assert_eq!(parses.get(), 2);
    }

    #[test]
    fn skips_the_parser_for_plain_text_and_missing_text() {
        let parses = Cell::new(0);
        let mut cache = CommentPlainTextCache::new();
        assert_eq!(
            cache.get_comment_plain_text(1, Some("see 1:23"), parser(&parses)),
            "see 1:23"
        );
        assert_eq!(cache.get_comment_plain_text(2, None, parser(&parses)), "");
        assert_eq!(parses.get(), 0);
    }

    #[test]
    fn reparses_a_comment_when_its_text_changes() {
        let parses = Cell::new(0);
        let mut cache = CommentPlainTextCache::new();
        assert_eq!(
            cache.get_comment_plain_text(1, Some("<b>before</b>"), parser(&parses)),
            "parsed:<b>before</b>"
        );
        assert_eq!(
            cache.get_comment_plain_text(1, Some("<b>after</b>"), parser(&parses)),
            "parsed:<b>after</b>"
        );
        assert_eq!(parses.get(), 2);
    }
}
