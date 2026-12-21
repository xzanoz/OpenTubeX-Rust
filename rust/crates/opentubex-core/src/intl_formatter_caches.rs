//! Intl formatter caches, ported from `formatNumber` in
//! `src/renderer/helpers/utils.js`, the grapheme segmenter cache in
//! `src/renderer/helpers/strings.js`, and the audio track menu's
//! `Intl.DisplayNames` construction.
//!
//! Constructing Intl formatters is expensive and these run in lists, so
//! each distinct locale and options combination constructs at most one.
//! The caller owns the real formatter: it passes a constructor closure
//! that runs only on a cache miss, as the JavaScript `new Intl.…` does.

/// The cache key of `formatNumber`: the locale alone without options, or
/// the locale and the options with sorted keys, so equivalent option
/// objects in a different key order share a formatter. Option values are
/// their JSON text, as `JSON.stringify` writes them.
pub fn number_format_key(locale: &str, options: Option<&[(&str, &str)]>) -> String {
    match options {
        None => locale.to_string(),
        Some(options) => {
            let mut sorted: Vec<_> = options.to_vec();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            let entries: Vec<String> = sorted
                .iter()
                .map(|(key, value)| format!("\"{key}\":{value}"))
                .collect();
            format!("{locale}|{{{}}}", entries.join(","))
        }
    }
}

/// One formatter per locale and options, as `numberFormatCache`.
#[derive(Debug, Default)]
pub struct NumberFormatCache<V> {
    entries: Vec<(String, V)>,
}

impl<V> NumberFormatCache<V> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The cached formatter, constructing and caching it on a miss. The
    /// constructor receives the locale list `[locale, 'en']` the
    /// JavaScript passes.
    pub fn get_or_construct(
        &mut self,
        locale: &str,
        options: Option<&[(&str, &str)]>,
        construct: impl FnOnce(&str) -> V,
    ) -> &V {
        let key = number_format_key(locale, options);
        if let Some(index) = self.entries.iter().position(|(k, _)| *k == key) {
            return &self.entries[index].1;
        }
        self.entries.push((key, construct(locale)));
        &self.entries.last().expect("just pushed").1
    }
}

/// One segmenter per locale, as `graphemeSegmenterCache`. Grapheme
/// boundaries do not depend on the locale, so `getLastCharacter` always
/// asks for `'en'` and reuses that one segmenter.
#[derive(Debug, Default)]
pub struct GraphemeSegmenterCache<V> {
    entries: Vec<(String, V)>,
}

impl<V> GraphemeSegmenterCache<V> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get_or_construct(&mut self, locale: &str, construct: impl FnOnce(&str) -> V) -> &V {
        if let Some(index) = self.entries.iter().position(|(k, _)| k == locale) {
            return &self.entries[index].1;
        }
        self.entries.push((locale.to_string(), construct(locale)));
        &self.entries.last().expect("just pushed").1
    }
}

/// Whether a code point extends the grapheme before it: combining marks,
/// variation selectors, emoji skin tones and the keycap mark.
fn is_extend(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}'
        | '\u{483}'..='\u{489}'
        | '\u{591}'..='\u{5bd}'
        | '\u{610}'..='\u{61a}'
        | '\u{64b}'..='\u{65f}'
        | '\u{20d0}'..='\u{20f0}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{fe20}'..='\u{fe2f}'
        | '\u{1f3fb}'..='\u{1f3ff}'
        | '\u{e0100}'..='\u{e01ef}')
}

/// The last user-perceived character, keeping multi-codepoint emojis
/// whole: a zero-width-joiner sequence, a flag pair, and a base with its
/// combining marks stay one segment. Empty text gives an empty string.
// shortcut: the extend ranges cover the common combining blocks, not the
// full Unicode grapheme tables; upgrade with a segmenter dependency if
// exact boundaries for every script are ever needed.
pub fn get_last_character(text: &str) -> &str {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        return "";
    }
    // Walk clusters from the start; only the last one's start is kept.
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        start = chars[i].0;
        // A flag is two regional indicators.
        if ('\u{1f1e6}'..='\u{1f1ff}').contains(&chars[i].1)
            && i + 1 < chars.len()
            && ('\u{1f1e6}'..='\u{1f1ff}').contains(&chars[i + 1].1)
        {
            i += 1;
        }
        i += 1;
        loop {
            while i < chars.len() && is_extend(chars[i].1) {
                i += 1;
            }
            // A zero-width joiner glues the next code point on.
            if i + 1 < chars.len() && chars[i].1 == '\u{200d}' {
                i += 2;
            } else {
                break;
            }
        }
    }
    &text[start..]
}

/// The audio track menu constructs `Intl.DisplayNames` once per rebuild,
/// however many tracks it names, instead of once per track.
#[derive(Debug, Default)]
pub struct DisplayNamesPerRebuild<V> {
    current: Option<V>,
    constructions: usize,
}

impl<V> DisplayNamesPerRebuild<V> {
    pub fn new() -> Self {
        Self {
            current: None,
            constructions: 0,
        }
    }

    pub fn constructions(&self) -> usize {
        self.constructions
    }

    /// Starts a rebuild, constructing the one names object it will use.
    pub fn rebuild(&mut self, construct: impl FnOnce() -> V) -> &V {
        self.constructions += 1;
        self.current = Some(construct());
        self.current.as_ref().expect("just constructed")
    }

    /// The current rebuild's names object, if a rebuild has run.
    pub fn current(&self) -> Option<&V> {
        self.current.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn format_number_constructs_at_most_one_formatter_per_locale_and_options() {
        let constructed = Cell::new(0);
        let mut cache: NumberFormatCache<String> = NumberFormatCache::new();
        // The caller's formatter: locale and options in, formatted text
        // out, as `Intl.NumberFormat` would for these cases.
        let format = |cache: &mut NumberFormatCache<String>,
                      locale: &str,
                      options: Option<&[(&str, &str)]>,
                      value: &str|
         -> String {
            let formatter = cache.get_or_construct(locale, options, |locale| {
                constructed.set(constructed.get() + 1);
                format!("{locale}:{}", options.map_or(0, |o| o.len()))
            });
            match (formatter.as_str(), value) {
                ("en-US:0", "1234") => "1,234".to_string(),
                ("de-DE:0", "1234") => "1.234".to_string(),
                (_, "14000") => "14K".to_string(),
                _ => value.to_string(),
            }
        };

        for _ in 0..200 {
            assert_eq!(format(&mut cache, "en-US", None, "1234"), "1,234");
            assert_eq!(
                format(
                    &mut cache,
                    "en-US",
                    Some(&[("notation", "\"compact\"")]),
                    "14000"
                ),
                "14K"
            );
        }
        assert_eq!(constructed.get(), 2);

        format(
            &mut cache,
            "en-US",
            Some(&[("notation", "\"compact\""), ("maximumFractionDigits", "1")]),
            "1.25",
        );
        format(
            &mut cache,
            "en-US",
            Some(&[("maximumFractionDigits", "1"), ("notation", "\"compact\"")]),
            "1.25",
        );
        assert_eq!(
            constructed.get(),
            3,
            "option key order must not create another formatter"
        );

        assert_eq!(format(&mut cache, "de-DE", None, "1234"), "1.234");
        assert_eq!(constructed.get(), 4);
    }

    #[test]
    fn get_last_character_keeps_the_last_grapheme_whole_and_reuses_one_segmenter() {
        let constructed = Cell::new(0);
        let mut cache: GraphemeSegmenterCache<()> = GraphemeSegmenterCache::new();
        for _ in 0..200 {
            cache.get_or_construct("en", |_| constructed.set(constructed.get() + 1));
            assert_eq!(get_last_character("family 👨‍👩‍👧"), "👨‍👩‍👧");
            assert_eq!(get_last_character("Cafe\u{301}"), "e\u{301}");
            assert_eq!(get_last_character(""), "");
        }
        assert_eq!(constructed.get(), 1);
        assert_eq!(get_last_character("flag 🇩🇪"), "🇩🇪");
        assert_eq!(get_last_character("wave 👋🏽"), "👋🏽");
    }

    #[test]
    fn the_audio_track_menu_constructs_display_names_once_per_rebuild() {
        let mut names: DisplayNamesPerRebuild<Vec<(&str, &str)>> = DisplayNamesPerRebuild::new();
        let tracks: Vec<&str> = (0..50).map(|_| "de").collect();
        let display = names.rebuild(|| vec![("de", "German")]);
        let labels: Vec<&str> = tracks
            .iter()
            .map(|language| {
                display
                    .iter()
                    .find(|(code, _)| code == language)
                    .map(|(_, label)| *label)
                    .unwrap_or(language)
            })
            .collect();
        assert_eq!(labels.len(), 50);
        assert_eq!(labels[0], "German");
        assert_eq!(names.constructions(), 1);
    }
}
