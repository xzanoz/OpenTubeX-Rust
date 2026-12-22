//! Community post text cache, ported from
//! `src/renderer/components/FtCommunityPost/postText.js`.
//!
//! Caller boundary: Autolinker and `getDescriptionText` stay with the
//! caller, passed in as the `link` and `source_text` closures. This
//! module owns only the least-recently-used cache around them: which
//! texts are kept, in which order, and when the oldest goes. A
//! non-string text (`None` here, `undefined` in the JavaScript) is
//! never cached and its source text is computed from `""`, matching
//! `getDescriptionText(text ?? '')`. No JavaScript unit test covers
//! this file, so the tests below cover the branches of the source
//! directly.

/// `MAX_CACHED_TEXTS` in the JavaScript.
pub const MAX_CACHED_TEXTS: usize = 200;

/// The post's text with its links, and the unlinked text that
/// translations use, as Autolinker shortens link labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostText {
    pub linked: String,
    pub source: String,
}

/// Posts mount again when their feed or tab does, and linking or
/// parsing their text each time is costly in long feeds. Least
/// recently used texts go first. Entries are kept oldest first, so a
/// hit moves its entry to the end, as the JavaScript `Map` delete and
/// re-set does; with at most [`MAX_CACHED_TEXTS`] entries the linear
/// scan is the smallest complete structure.
#[derive(Debug, Default)]
pub struct PostTextCache {
    entries: Vec<(String, PostText)>,
}

impl PostTextCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `getPostText`: the cached entry for a string text, computed and
    /// cached on a miss; a non-string text bypasses the cache.
    pub fn get_post_text(
        &mut self,
        text: Option<&str>,
        mut link: impl FnMut(Option<&str>) -> String,
        mut source_text: impl FnMut(&str) -> String,
    ) -> PostText {
        let Some(text) = text else {
            return PostText {
                linked: link(None),
                source: source_text(""),
            };
        };
        if let Some(index) = self.entries.iter().position(|(key, _)| key == text) {
            let entry = self.entries.remove(index);
            let result = entry.1.clone();
            self.entries.push(entry);
            return result;
        }
        let entry = PostText {
            linked: link(Some(text)),
            source: source_text(text),
        };
        if self.entries.len() >= MAX_CACHED_TEXTS {
            self.entries.remove(0);
        }
        self.entries.push((text.to_string(), entry.clone()));
        entry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn miss_computes_and_hit_reuses_without_recomputing() {
        let mut cache = PostTextCache::new();
        let links = Cell::new(0);
        let first = cache.get_post_text(
            Some("hello https://example.test"),
            |text| {
                links.set(links.get() + 1);
                format!("<a>{}</a>", text.unwrap())
            },
            |text| format!("src:{text}"),
        );
        assert_eq!(first.linked, "<a>hello https://example.test</a>");
        assert_eq!(first.source, "src:hello https://example.test");
        let second = cache.get_post_text(
            Some("hello https://example.test"),
            |_| panic!("hit must not recompute"),
            |_| panic!("hit must not recompute"),
        );
        assert_eq!(second, first);
        assert_eq!(links.get(), 1);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn non_string_text_bypasses_the_cache() {
        let mut cache = PostTextCache::new();
        let result = cache.get_post_text(
            None,
            |text| {
                assert_eq!(text, None);
                "linked".to_string()
            },
            |text| {
                assert_eq!(text, "");
                "source".to_string()
            },
        );
        assert_eq!(result.linked, "linked");
        assert_eq!(result.source, "source");
        assert!(cache.is_empty());
    }

    #[test]
    fn least_recently_used_text_is_evicted_first() {
        let mut cache = PostTextCache::new();
        let fill = |cache: &mut PostTextCache, text: &str| {
            cache.get_post_text(
                Some(text),
                |text| format!("linked:{}", text.unwrap()),
                |text| text.to_string(),
            )
        };
        for index in 0..MAX_CACHED_TEXTS {
            fill(&mut cache, &format!("post-{index}"));
        }
        assert_eq!(cache.len(), MAX_CACHED_TEXTS);
        // Touching post-0 makes post-1 the least recently used.
        fill(&mut cache, "post-0");
        fill(&mut cache, "post-new");
        assert_eq!(cache.len(), MAX_CACHED_TEXTS);
        let recomputed = Cell::new(false);
        cache.get_post_text(
            Some("post-0"),
            |_| {
                recomputed.set(true);
                String::new()
            },
            |text| text.to_string(),
        );
        assert!(!recomputed.get(), "post-0 was refreshed and must stay");
        cache.get_post_text(
            Some("post-1"),
            |text| {
                recomputed.set(true);
                format!("linked:{}", text.unwrap())
            },
            |text| text.to_string(),
        );
        assert!(recomputed.get(), "post-1 was evicted and must recompute");
    }
}
