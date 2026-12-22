//! String helpers, ported from `src/renderer/helpers/strings.js`.
//!
//! Caller boundary: translation stays with the caller. The JavaScript
//! `translateWindowTitle` reads the i18n instance; here the caller passes
//! whether a key exists in the current locale and how to translate it, and
//! [`window_title_translation_key`] exposes the key table on its own. The
//! grapheme segmenter cache from the same file is already ported in
//! `intl_formatter_caches.rs`; what remains here is the segmentation
//! itself. With no dependencies, grapheme clusters and the Unicode emoji
//! properties (`Emoji_Presentation`, `Extended_Pictographic`) are
//! approximated with range tables covering combining marks, variation
//! selectors, emoji modifiers, ZWJ sequences, keycaps, flags
//! (regional-indicator pairs), CRLF, and the common emoji blocks. Rare
//! script-specific clusters and newly assigned emoji may segment or
//! classify differently from `Intl.Segmenter` and the JavaScript regexes.
//! No JavaScript unit test covers these functions (only the segmenter
//! cache), so the tests below cover the branches of the source directly.

/// Window titles that translate through a locale key, in the JavaScript
/// object's order.
pub const WINDOW_TITLE_TRANSLATION_KEYS: [(&str, &str); 11] = [
    ("Home", "Home Page.Home"),
    ("Subscriptions", "Subscriptions.Subscriptions"),
    ("Channel List", "Channels.Title"),
    ("Trending", "Trending.Trending"),
    ("Most Popular", "Most Popular"),
    ("Playlists", "Playlists"),
    ("History", "History.History"),
    ("Stats", "Stats.Stats"),
    ("Removed Videos", "Removed Videos.Removed Videos"),
    ("Notes", "Timestamp Notes.Notes"),
    ("Twitch", "Twitch Page.Twitch"),
];

/// Whether a string is null, undefined or empty.
pub fn is_null_or_empty(string: Option<&str>) -> bool {
    matches!(string, None | Some(""))
}

/// Whether `event_key` (a `KeyboardEvent.key`) is a printable char.
pub fn is_keyboard_event_key_printable_char(event_key: &str) -> bool {
    // Most printable chars are all strings with length 1 (except Unicode).
    // JavaScript `length` counts UTF-16 code units.
    if event_key.encode_utf16().count() == 1 {
        return true;
    }
    // Emoji
    event_key.chars().any(is_emoji_presentation)
}

/// The locale key a window title translates through, if it has one.
pub fn window_title_translation_key(title: &str) -> Option<&'static str> {
    WINDOW_TITLE_TRANSLATION_KEYS
        .iter()
        .find(|(name, _)| *name == title)
        .map(|(_, key)| *key)
}

/// The translated window title, or `None` when the title has no key or the
/// key is not in the current locale yet. Locale messages load
/// asynchronously during startup; returning `None` keeps the restored tab
/// title intact until its translation is available.
pub fn translate_window_title(
    title: &str,
    key_exists: impl Fn(&str) -> bool,
    translate: impl Fn(&str) -> String,
) -> Option<String> {
    let translation_key = window_title_translation_key(title)?;
    if !key_exists(translation_key) {
        return None;
    }
    Some(translate(translation_key))
}

/// Returns the first user-perceived character, respecting emojis made up of
/// multiple codepoints like flags, families and skin tone modifiers. The
/// JavaScript original builds its segmenter for `locale`; grapheme
/// boundaries do not depend on the locale, so it is accepted and unused.
pub fn get_first_character<'a>(text: &'a str, locale: &str) -> &'a str {
    let _ = locale;
    graphemes(text).first().copied().unwrap_or("")
}

/// Whether the text contains an emoji, including flags and keycaps.
fn is_emoji(text: &str) -> bool {
    text.chars().any(|c| {
        is_extended_pictographic(c)
            || is_regional_indicator(c)
            || c == '\u{fe0f}'
            || c == '\u{20e3}'
    })
}

/// Picks the emoji a single-emoji field keeps after an edit: the first emoji
/// that differs from the current one, so a newly typed or pasted emoji
/// replaces it wherever the caret was. Text without a new emoji keeps the
/// current emoji, and empty text clears it. `max_length` is in UTF-16 code
/// units, like the JavaScript `segment.length`; longer emojis are ignored,
/// and `None` is the original's `Infinity` default.
pub fn pick_emoji<'a>(
    text: &'a str,
    current: &'a str,
    locale: &str,
    max_length: Option<usize>,
) -> &'a str {
    let _ = locale;
    for segment in graphemes(text) {
        if segment != current
            && max_length.is_none_or(|max| segment.encode_utf16().count() <= max)
            && is_emoji(segment)
        {
            return segment;
        }
    }
    if text.is_empty() {
        ""
    } else {
        current
    }
}

/// Returns the last user-perceived character, keeping multi-codepoint
/// emojis whole.
pub fn get_last_character(text: &str) -> &str {
    graphemes(text).last().copied().unwrap_or("")
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

/// Approximation of the Unicode `Emoji_Presentation` property: code points
/// that render as emoji without a variation selector.
fn is_emoji_presentation(c: char) -> bool {
    matches!(c,
        '\u{231a}'..='\u{231b}'
        | '\u{23e9}'..='\u{23ec}'
        | '\u{23f0}' | '\u{23f3}'
        | '\u{25fd}'..='\u{25fe}'
        | '\u{2614}'..='\u{2615}'
        | '\u{2648}'..='\u{2653}'
        | '\u{267f}' | '\u{2693}' | '\u{26a1}'
        | '\u{26aa}'..='\u{26ab}'
        | '\u{26bd}'..='\u{26be}'
        | '\u{26c4}'..='\u{26c5}'
        | '\u{26ce}' | '\u{26d4}' | '\u{26ea}'
        | '\u{26f2}'..='\u{26f3}'
        | '\u{26f5}' | '\u{26fa}' | '\u{26fd}'
        | '\u{2705}'
        | '\u{270a}'..='\u{270b}'
        | '\u{2728}' | '\u{274c}' | '\u{274e}'
        | '\u{2753}'..='\u{2755}'
        | '\u{2757}'
        | '\u{2795}'..='\u{2797}'
        | '\u{27b0}' | '\u{27bf}'
        | '\u{2b1b}'..='\u{2b1c}'
        | '\u{2b50}' | '\u{2b55}'
        | '\u{1f004}' | '\u{1f0cf}' | '\u{1f18e}'
        | '\u{1f191}'..='\u{1f19a}'
        | '\u{1f201}'..='\u{1f202}'
        | '\u{1f21a}' | '\u{1f22f}'
        | '\u{1f232}'..='\u{1f23a}'
        | '\u{1f250}'..='\u{1f251}'
        | '\u{1f300}'..='\u{1f64f}'
        | '\u{1f680}'..='\u{1f6ff}'
        | '\u{1f900}'..='\u{1f9ff}'
        | '\u{1fa70}'..='\u{1faff}'
    )
}

/// Approximation of the Unicode `Extended_Pictographic` property, which
/// also covers pictographs that default to text presentation.
fn is_extended_pictographic(c: char) -> bool {
    is_emoji_presentation(c)
        || matches!(c,
            '\u{00a9}' | '\u{00ae}'
            | '\u{203c}' | '\u{2049}'
            | '\u{2122}' | '\u{2139}'
            | '\u{2194}'..='\u{2199}'
            | '\u{21a9}'..='\u{21aa}'
            | '\u{231a}'..='\u{231b}'
            | '\u{2328}' | '\u{2388}'
            | '\u{23cf}'
            | '\u{23e9}'..='\u{23f3}'
            | '\u{23f8}'..='\u{23fa}'
            | '\u{24c2}'
            | '\u{25aa}'..='\u{25ab}'
            | '\u{25b6}' | '\u{25c0}'
            | '\u{25fb}'..='\u{25fe}'
            | '\u{2600}'..='\u{27bf}'
            | '\u{2934}'..='\u{2935}'
            | '\u{2b05}'..='\u{2b07}'
            | '\u{2b1b}'..='\u{2b1c}'
            | '\u{2b50}' | '\u{2b55}'
            | '\u{3030}' | '\u{303d}'
            | '\u{3297}' | '\u{3299}'
            | '\u{1f000}'..='\u{1faff}'
        )
}

/// Whether a code point extends the grapheme before it: combining marks,
/// variation selectors, emoji skin tones and the keycap mark.
fn is_extend(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036f}'
        | '\u{0483}'..='\u{0489}'
        | '\u{0591}'..='\u{05bd}' | '\u{05bf}'
        | '\u{05c1}'..='\u{05c2}' | '\u{05c4}'..='\u{05c7}'
        | '\u{0610}'..='\u{061a}'
        | '\u{064b}'..='\u{065f}'
        | '\u{0670}'
        | '\u{06d6}'..='\u{06dc}'
        | '\u{06df}'..='\u{06e4}'
        | '\u{06e7}'..='\u{06e8}'
        | '\u{06ea}'..='\u{06ed}'
        | '\u{0711}'
        | '\u{0730}'..='\u{074a}'
        | '\u{07a6}'..='\u{07b0}'
        | '\u{07eb}'..='\u{07f3}'
        | '\u{0816}'..='\u{0819}'
        | '\u{081b}'..='\u{0823}'
        | '\u{0825}'..='\u{0827}'
        | '\u{0829}'..='\u{082d}'
        | '\u{0859}'..='\u{085b}'
        | '\u{08e3}'..='\u{0902}'
        | '\u{093a}' | '\u{093c}'
        | '\u{0941}'..='\u{0948}'
        | '\u{094d}'
        | '\u{0951}'..='\u{0957}'
        | '\u{0962}'..='\u{0963}'
        | '\u{0981}'
        | '\u{09bc}'
        | '\u{09c1}'..='\u{09c4}'
        | '\u{09cd}'
        | '\u{09e2}'..='\u{09e3}'
        | '\u{0a01}'..='\u{0a02}'
        | '\u{0a3c}'
        | '\u{0a41}'..='\u{0a42}'
        | '\u{0a47}'..='\u{0a48}'
        | '\u{0a4b}'..='\u{0a4d}'
        | '\u{0a51}'
        | '\u{0a70}'..='\u{0a71}'
        | '\u{0a75}'
        | '\u{0a81}'..='\u{0a82}'
        | '\u{0abc}'
        | '\u{0ac1}'..='\u{0ac5}'
        | '\u{0ac7}'..='\u{0ac8}'
        | '\u{0acd}'
        | '\u{0ae2}'..='\u{0ae3}'
        | '\u{0b01}'
        | '\u{0b3c}'
        | '\u{0b3f}'
        | '\u{0b41}'..='\u{0b44}'
        | '\u{0b4d}'
        | '\u{0b56}'
        | '\u{0b62}'..='\u{0b63}'
        | '\u{0b82}'
        | '\u{0bc0}'
        | '\u{0bcd}'
        | '\u{0c3e}'..='\u{0c40}'
        | '\u{0c46}'..='\u{0c48}'
        | '\u{0c4a}'..='\u{0c4d}'
        | '\u{0c55}'..='\u{0c56}'
        | '\u{0c62}'..='\u{0c63}'
        | '\u{0c81}'
        | '\u{0cbc}'
        | '\u{0cbf}'
        | '\u{0cc6}'
        | '\u{0ccc}'..='\u{0ccd}'
        | '\u{0ce2}'..='\u{0ce3}'
        | '\u{0d01}'
        | '\u{0d41}'..='\u{0d44}'
        | '\u{0d4d}'
        | '\u{0d62}'..='\u{0d63}'
        | '\u{0dca}'
        | '\u{0dd2}'..='\u{0dd4}'
        | '\u{0dd6}'
        | '\u{0e31}'
        | '\u{0e34}'..='\u{0e3a}'
        | '\u{0e47}'..='\u{0e4e}'
        | '\u{0eb1}'
        | '\u{0eb4}'..='\u{0eb9}'
        | '\u{0ebb}'..='\u{0ebc}'
        | '\u{0ec8}'..='\u{0ecd}'
        | '\u{0f18}'..='\u{0f19}'
        | '\u{0f35}'
        | '\u{0f37}'
        | '\u{0f39}'
        | '\u{0f71}'..='\u{0f7e}'
        | '\u{0f80}'..='\u{0f84}'
        | '\u{0f86}'..='\u{0f87}'
        | '\u{0f8d}'..='\u{0f97}'
        | '\u{0f99}'..='\u{0fbc}'
        | '\u{0fc6}'
        | '\u{102d}'..='\u{1030}'
        | '\u{1032}'..='\u{1037}'
        | '\u{1039}'..='\u{103a}'
        | '\u{103d}'..='\u{103e}'
        | '\u{1058}'..='\u{1059}'
        | '\u{105e}'..='\u{1060}'
        | '\u{1071}'..='\u{1074}'
        | '\u{1082}'
        | '\u{1085}'..='\u{1086}'
        | '\u{108d}'
        | '\u{109d}'
        | '\u{1160}'..='\u{11ff}'
        | '\u{135d}'..='\u{135f}'
        | '\u{1712}'..='\u{1714}'
        | '\u{1732}'..='\u{1734}'
        | '\u{1752}'..='\u{1753}'
        | '\u{1772}'..='\u{1773}'
        | '\u{17b4}'..='\u{17b5}'
        | '\u{17b7}'..='\u{17bd}'
        | '\u{17c6}'
        | '\u{17c9}'..='\u{17d3}'
        | '\u{17dd}'
        | '\u{180b}'..='\u{180e}'
        | '\u{18a9}'
        | '\u{1920}'..='\u{1922}'
        | '\u{1927}'..='\u{1928}'
        | '\u{1932}'
        | '\u{1939}'..='\u{193b}'
        | '\u{1a17}'..='\u{1a18}'
        | '\u{1a1b}'
        | '\u{1a56}'
        | '\u{1a58}'..='\u{1a5e}'
        | '\u{1a60}'
        | '\u{1a62}'
        | '\u{1a65}'..='\u{1a6c}'
        | '\u{1a73}'..='\u{1a7c}'
        | '\u{1a7f}'
        | '\u{1ab0}'..='\u{1abe}'
        | '\u{1b00}'..='\u{1b03}'
        | '\u{1b34}'
        | '\u{1b36}'..='\u{1b3a}'
        | '\u{1b3c}'
        | '\u{1b42}'
        | '\u{1b6b}'..='\u{1b73}'
        | '\u{1b80}'..='\u{1b81}'
        | '\u{1ba2}'..='\u{1ba5}'
        | '\u{1ba8}'..='\u{1ba9}'
        | '\u{1bab}'
        | '\u{1be6}'
        | '\u{1be8}'..='\u{1be9}'
        | '\u{1bed}'
        | '\u{1bef}'..='\u{1bf1}'
        | '\u{1c2c}'..='\u{1c33}'
        | '\u{1c36}'..='\u{1c37}'
        | '\u{1cd0}'..='\u{1cd2}'
        | '\u{1cd4}'..='\u{1ce0}'
        | '\u{1ce2}'..='\u{1ce8}'
        | '\u{1ced}'
        | '\u{1cf4}'
        | '\u{1cf8}'..='\u{1cf9}'
        | '\u{1dc0}'..='\u{1df5}'
        | '\u{1dfc}'..='\u{1dff}'
        | '\u{200c}'..='\u{200d}'
        | '\u{20d0}'..='\u{20f0}'
        | '\u{2cef}'..='\u{2cf1}'
        | '\u{2d7f}'
        | '\u{2de0}'..='\u{2dff}'
        | '\u{302a}'..='\u{302d}'
        | '\u{3099}'..='\u{309a}'
        | '\u{a66f}'..='\u{a672}'
        | '\u{a674}'..='\u{a67d}'
        | '\u{a69e}'..='\u{a69f}'
        | '\u{a6f0}'..='\u{a6f1}'
        | '\u{a802}'
        | '\u{a806}'
        | '\u{a80b}'
        | '\u{a825}'..='\u{a826}'
        | '\u{a8c4}'
        | '\u{a8e0}'..='\u{a8f1}'
        | '\u{a926}'..='\u{a92d}'
        | '\u{a947}'..='\u{a951}'
        | '\u{a980}'..='\u{a982}'
        | '\u{a9b3}'
        | '\u{a9b6}'..='\u{a9b9}'
        | '\u{a9bc}'
        | '\u{a9e5}'
        | '\u{aa29}'..='\u{aa2e}'
        | '\u{aa31}'..='\u{aa32}'
        | '\u{aa35}'..='\u{aa36}'
        | '\u{aa43}'
        | '\u{aa4c}'
        | '\u{aa7c}'
        | '\u{aab0}'
        | '\u{aab2}'..='\u{aab4}'
        | '\u{aab7}'..='\u{aab8}'
        | '\u{aabe}'..='\u{aabf}'
        | '\u{aac1}'
        | '\u{aaec}'..='\u{aaed}'
        | '\u{aaf6}'
        | '\u{abe5}'
        | '\u{abe8}'
        | '\u{abed}'
        | '\u{fb1e}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{fe20}'..='\u{fe2f}'
        | '\u{101fd}'
        | '\u{102e0}'
        | '\u{10376}'..='\u{1037a}'
        | '\u{10a01}'..='\u{10a03}'
        | '\u{10a05}'..='\u{10a06}'
        | '\u{10a0c}'..='\u{10a0f}'
        | '\u{10a38}'..='\u{10a3a}'
        | '\u{10a3f}'
        | '\u{10ae5}'..='\u{10ae6}'
        | '\u{11001}'
        | '\u{11038}'..='\u{11046}'
        | '\u{1107f}'..='\u{11081}'
        | '\u{110b3}'..='\u{110b6}'
        | '\u{110b9}'..='\u{110ba}'
        | '\u{11100}'..='\u{11102}'
        | '\u{11127}'..='\u{1112b}'
        | '\u{1112d}'..='\u{11134}'
        | '\u{11173}'
        | '\u{11180}'..='\u{11181}'
        | '\u{111b6}'..='\u{111be}'
        | '\u{111ca}'..='\u{111cc}'
        | '\u{1122f}'..='\u{11231}'
        | '\u{11234}'
        | '\u{112e3}'..='\u{112ea}'
        | '\u{11300}'..='\u{11301}'
        | '\u{1133c}'
        | '\u{11340}'
        | '\u{11366}'..='\u{1136c}'
        | '\u{11370}'..='\u{11374}'
        | '\u{11438}'..='\u{1143f}'
        | '\u{11442}'..='\u{11444}'
        | '\u{11446}'
        | '\u{114b3}'..='\u{114b8}'
        | '\u{114ba}'
        | '\u{114bf}'..='\u{114c0}'
        | '\u{114c2}'..='\u{114c3}'
        | '\u{115b2}'..='\u{115b5}'
        | '\u{115bc}'..='\u{115bd}'
        | '\u{115bf}'..='\u{115c0}'
        | '\u{115dc}'..='\u{115dd}'
        | '\u{11633}'..='\u{1163a}'
        | '\u{1163d}'
        | '\u{1163f}'..='\u{11640}'
        | '\u{116ab}'
        | '\u{116ad}'
        | '\u{116b0}'..='\u{116b5}'
        | '\u{116b7}'
        | '\u{1171d}'..='\u{1171f}'
        | '\u{11722}'..='\u{11725}'
        | '\u{11727}'..='\u{1172b}'
        | '\u{11c30}'..='\u{11c36}'
        | '\u{11c38}'..='\u{11c3d}'
        | '\u{11c3f}'
        | '\u{11c92}'..='\u{11ca7}'
        | '\u{11caa}'..='\u{11cb0}'
        | '\u{11cb2}'..='\u{11cb3}'
        | '\u{11cb5}'..='\u{11cb6}'
        | '\u{16af0}'..='\u{16af4}'
        | '\u{16b30}'..='\u{16b36}'
        | '\u{16f8f}'..='\u{16f92}'
        | '\u{1bc9d}'..='\u{1bc9e}'
        | '\u{1d167}'..='\u{1d169}'
        | '\u{1d173}'..='\u{1d182}'
        | '\u{1d185}'..='\u{1d18b}'
        | '\u{1d1aa}'..='\u{1d1ad}'
        | '\u{1d242}'..='\u{1d244}'
        | '\u{1da00}'..='\u{1da36}'
        | '\u{1da3b}'..='\u{1da6c}'
        | '\u{1da75}'
        | '\u{1da84}'
        | '\u{1da9b}'..='\u{1da9f}'
        | '\u{1daa1}'..='\u{1daaf}'
        | '\u{1e8d0}'..='\u{1e8d6}'
        | '\u{1f3fb}'..='\u{1f3ff}'
        | '\u{e0100}'..='\u{e01ef}'
    )
}

/// The grapheme clusters of `text`, as far as this port segments them.
fn graphemes(text: &str) -> Vec<&str> {
    let mut clusters = Vec::new();
    let mut start = 0;
    let mut previous: Option<char> = None;
    let mut regional_indicators = 0usize;
    for (index, c) in text.char_indices() {
        if let Some(prev) = previous {
            let joins = is_extend(c)
                || prev == '\u{200d}'
                || (prev == '\r' && c == '\n')
                || (is_regional_indicator(c)
                    && is_regional_indicator(prev)
                    && regional_indicators % 2 == 1);
            if !joins {
                clusters.push(&text[start..index]);
                start = index;
                regional_indicators = 0;
            }
        }
        if is_regional_indicator(c) {
            regional_indicators += 1;
        }
        previous = Some(c);
    }
    if start < text.len() {
        clusters.push(&text[start..]);
    }
    clusters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_or_empty_matches_the_original() {
        assert!(is_null_or_empty(None));
        assert!(is_null_or_empty(Some("")));
        assert!(!is_null_or_empty(Some(" ")));
        assert!(!is_null_or_empty(Some("a")));
    }

    #[test]
    fn printable_keys_are_single_units_or_emoji() {
        assert!(is_keyboard_event_key_printable_char("a"));
        assert!(is_keyboard_event_key_printable_char("é"));
        assert!(is_keyboard_event_key_printable_char(" "));
        // Surrogate pair, but Emoji_Presentation.
        assert!(is_keyboard_event_key_printable_char("😀"));
        assert!(is_keyboard_event_key_printable_char("👍"));
        assert!(!is_keyboard_event_key_printable_char("Enter"));
        assert!(!is_keyboard_event_key_printable_char("Shift"));
        assert!(!is_keyboard_event_key_printable_char(""));
        // Text-presentation pictographs are not Emoji_Presentation.
        assert!(!is_keyboard_event_key_printable_char("✈️"));
    }

    #[test]
    fn window_titles_translate_through_their_keys() {
        assert_eq!(window_title_translation_key("Home"), Some("Home Page.Home"));
        assert_eq!(window_title_translation_key("Settings"), None);
        assert_eq!(
            translate_window_title("History", |_| true, |key| format!("[{key}]")),
            Some("[History.History]".to_string())
        );
        // Not loaded yet: keep the restored title.
        assert_eq!(
            translate_window_title("History", |_| false, |_| String::new()),
            None
        );
        assert_eq!(
            translate_window_title("Nope", |_| true, |_| String::new()),
            None
        );
    }

    #[test]
    fn first_and_last_characters_keep_clusters_whole() {
        assert_eq!(get_first_character("", "en"), "");
        assert_eq!(get_first_character("abc", "en"), "a");
        assert_eq!(get_first_character("🇮🇩x", "en"), "🇮🇩");
        assert_eq!(get_first_character("👨‍👩‍👧x", "en"), "👨‍👩‍👧");
        assert_eq!(get_first_character("e\u{301}x", "en"), "e\u{301}");
        assert_eq!(get_last_character(""), "");
        assert_eq!(get_last_character("abc"), "c");
        assert_eq!(get_last_character("x👍🏽"), "👍🏽");
        assert_eq!(get_last_character("x1️⃣"), "1️⃣");
        assert_eq!(get_last_character("a\r\n"), "\r\n");
    }

    #[test]
    fn pick_emoji_keeps_the_new_emoji() {
        // Newly typed or pasted emoji replaces the current one wherever the
        // caret was.
        assert_eq!(pick_emoji("😀", "👍", "en", None), "😀");
        assert_eq!(pick_emoji("👍😀", "👍", "en", None), "😀");
        assert_eq!(pick_emoji("😀👍", "👍", "en", None), "😀");
        // Text without a new emoji keeps the current one.
        assert_eq!(pick_emoji("abc", "👍", "en", None), "👍");
        assert_eq!(pick_emoji("👍", "👍", "en", None), "👍");
        // Empty text clears it.
        assert_eq!(pick_emoji("", "👍", "en", None), "");
        // Flags and keycaps count as emoji.
        assert_eq!(pick_emoji("🇮🇩", "", "en", None), "🇮🇩");
        assert_eq!(pick_emoji("1️⃣", "", "en", None), "1️⃣");
        // Longer emojis are ignored: the family is 8 UTF-16 units.
        assert_eq!(pick_emoji("👨‍👩‍👧", "👍", "en", Some(4)), "👍");
        assert_eq!(pick_emoji("👨‍👩‍👧😀", "👍", "en", Some(4)), "😀");
    }
}
