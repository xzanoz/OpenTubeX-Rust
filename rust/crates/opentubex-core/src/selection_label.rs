//! Selection label truncation, ported from
//! `src/renderer/helpers/selectionLabel.js`.
//!
//! Caller boundary: the caller passes the selected text and interpolates
//! the result into the surrounding translated label. The JavaScript counts
//! grapheme clusters with `Intl.Segmenter`; with no dependencies this port
//! approximates that segmentation for combining marks, spacing marks,
//! variation selectors, emoji modifiers, ZWJ sequences, keycaps, flags
//! (regional-indicator pairs), and CRLF. Rare script-specific clusters may
//! segment differently from `Intl.Segmenter`. No JavaScript unit test
//! covers this module, so the tests below are derived from the branches
//! of the source.

// Keep the interpolated selection short, so that the surrounding translated
// text (e.g. the trailing "in a New Tab") stays readable instead of being
// cut off.
const SELECTION_LABEL_MAX_LENGTH: usize = 30;

fn is_extend(c: char) -> bool {
    // Combining marks, spacing marks, variation selectors, and emoji
    // modifiers: no grapheme break before these.
    matches!(c,
        '\u{0300}'..='\u{036f}'
        | '\u{0483}'..='\u{0489}'
        | '\u{0591}'..='\u{05bd}'
        | '\u{05bf}'
        | '\u{05c1}'..='\u{05c2}'
        | '\u{05c4}'..='\u{05c7}'
        | '\u{0610}'..='\u{061a}'
        | '\u{064b}'..='\u{065f}'
        | '\u{0670}'
        | '\u{06d6}'..='\u{06dc}'
        | '\u{06df}'..='\u{06e4}'
        | '\u{06e7}'..='\u{06e8}'
        | '\u{06ea}'..='\u{06ed}'
        | '\u{0900}'..='\u{0902}'
        | '\u{093a}'..='\u{093c}'
        | '\u{093e}'..='\u{094f}'
        | '\u{0951}'..='\u{0957}'
        | '\u{0962}'..='\u{0963}'
        | '\u{0981}'
        | '\u{09bc}'
        | '\u{09be}'..='\u{09c4}'
        | '\u{09c7}'..='\u{09c8}'
        | '\u{09cb}'..='\u{09cd}'
        | '\u{09d7}'
        | '\u{09e2}'..='\u{09e3}'
        | '\u{0a01}'..='\u{0a02}'
        | '\u{0a3c}'
        | '\u{0a3e}'..='\u{0a42}'
        | '\u{0a47}'..='\u{0a48}'
        | '\u{0a4b}'..='\u{0a4d}'
        | '\u{0a51}'
        | '\u{0a70}'..='\u{0a71}'
        | '\u{0a75}'
        | '\u{0a81}'..='\u{0a82}'
        | '\u{0abc}'
        | '\u{0abe}'..='\u{0ac5}'
        | '\u{0ac7}'..='\u{0ac9}'
        | '\u{0acb}'..='\u{0acd}'
        | '\u{0ae2}'..='\u{0ae3}'
        | '\u{0b01}'
        | '\u{0b3c}'
        | '\u{0b3e}'..='\u{0b44}'
        | '\u{0b47}'..='\u{0b48}'
        | '\u{0b4b}'..='\u{0b4d}'
        | '\u{0b56}'..='\u{0b57}'
        | '\u{0b62}'..='\u{0b63}'
        | '\u{0b82}'
        | '\u{0bbe}'..='\u{0bc2}'
        | '\u{0bc6}'..='\u{0bc8}'
        | '\u{0bca}'..='\u{0bcd}'
        | '\u{0bd7}'
        | '\u{0c00}'..='\u{0c01}'
        | '\u{0c3e}'..='\u{0c44}'
        | '\u{0c46}'..='\u{0c48}'
        | '\u{0c4a}'..='\u{0c4d}'
        | '\u{0c55}'..='\u{0c56}'
        | '\u{0c62}'..='\u{0c63}'
        | '\u{0c81}'
        | '\u{0cbc}'
        | '\u{0cbe}'..='\u{0cc4}'
        | '\u{0cc6}'..='\u{0cc8}'
        | '\u{0cca}'..='\u{0ccd}'
        | '\u{0cd5}'..='\u{0cd6}'
        | '\u{0ce2}'..='\u{0ce3}'
        | '\u{0d01}'
        | '\u{0d3e}'..='\u{0d44}'
        | '\u{0d46}'..='\u{0d48}'
        | '\u{0d4a}'..='\u{0d4d}'
        | '\u{0d57}'
        | '\u{0d62}'..='\u{0d63}'
        | '\u{0dca}'
        | '\u{0dcf}'..='\u{0dd4}'
        | '\u{0dd6}'
        | '\u{0dd8}'..='\u{0ddf}'
        | '\u{0df2}'..='\u{0df3}'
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
        | '\u{0f3e}'..='\u{0f3f}'
        | '\u{0f71}'..='\u{0f84}'
        | '\u{0f86}'..='\u{0f87}'
        | '\u{0f8d}'..='\u{0f97}'
        | '\u{0f99}'..='\u{0fbc}'
        | '\u{0fc6}'
        | '\u{102b}'..='\u{103e}'
        | '\u{1056}'..='\u{1059}'
        | '\u{105e}'..='\u{1060}'
        | '\u{1062}'..='\u{1064}'
        | '\u{1067}'..='\u{106d}'
        | '\u{1071}'..='\u{1074}'
        | '\u{1082}'..='\u{108d}'
        | '\u{109d}'
        | '\u{1160}'..='\u{11ff}'
        | '\u{135d}'..='\u{135f}'
        | '\u{1712}'..='\u{1714}'
        | '\u{1732}'..='\u{1734}'
        | '\u{1752}'..='\u{1753}'
        | '\u{1772}'..='\u{1773}'
        | '\u{17b4}'..='\u{17d3}'
        | '\u{17dd}'
        | '\u{180b}'..='\u{180e}'
        | '\u{18a9}'
        | '\u{1920}'..='\u{192b}'
        | '\u{1930}'..='\u{193b}'
        | '\u{1a17}'..='\u{1a1b}'
        | '\u{1a55}'..='\u{1a5e}'
        | '\u{1a60}'..='\u{1a7c}'
        | '\u{1a7f}'
        | '\u{1ab0}'..='\u{1ac0}'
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
        | '\u{11236}'..='\u{11237}'
        | '\u{112df}'
        | '\u{112e3}'..='\u{112ea}'
        | '\u{11300}'..='\u{11301}'
        | '\u{1133c}'
        | '\u{1133e}'..='\u{11344}'
        | '\u{11347}'..='\u{11348}'
        | '\u{1134b}'..='\u{1134d}'
        | '\u{11357}'
        | '\u{11362}'..='\u{11363}'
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

fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}

fn is_virama(c: char) -> bool {
    // Linkers: no break after these, so Indic conjuncts stay one cluster.
    matches!(
        c,
        '\u{094d}'
            | '\u{09cd}'
            | '\u{0a4d}'
            | '\u{0acd}'
            | '\u{0b4d}'
            | '\u{0bcd}'
            | '\u{0c4d}'
            | '\u{0ccd}'
            | '\u{0d4d}'
            | '\u{0dca}'
            | '\u{17d2}'
            | '\u{1b45}'
            | '\u{a98b}'
            | '\u{a9c0}'
            | '\u{11046}'
            | '\u{110b9}'
            | '\u{11133}'
            | '\u{11241}'
            | '\u{11722}'
    )
}

/// The grapheme clusters of `text`, as far as this port segments them.
fn graphemes(text: &str) -> Vec<&str> {
    let mut clusters = Vec::new();
    let mut start = 0;
    let mut previous: Option<char> = None;
    let mut regional_run = 0usize;
    for (index, c) in text.char_indices() {
        if let Some(prev) = previous {
            let break_here = !(is_extend(c)
                || prev == '\u{200d}'
                || is_virama(prev)
                || (prev == '\r' && c == '\n')
                || (is_regional_indicator(prev)
                    && is_regional_indicator(c)
                    && regional_run % 2 == 1));
            if break_here {
                clusters.push(&text[start..index]);
                start = index;
                regional_run = 0;
            }
        }
        if is_regional_indicator(c) {
            regional_run += 1;
        } else {
            regional_run = 0;
        }
        previous = Some(c);
    }
    if start < text.len() {
        clusters.push(&text[start..]);
    }
    clusters
}

/// Truncates `text` to 30 grapheme clusters plus an ellipsis, trimming
/// trailing whitespace before the ellipsis. Text of 30 clusters or fewer
/// is returned unchanged.
pub fn truncate_selection_for_label(text: &str) -> String {
    // Counting grapheme clusters rather than UTF-16 code units, so that
    // the cut never lands inside an emoji or a combining character
    // sequence.
    let clusters = graphemes(text);
    if clusters.len() > SELECTION_LABEL_MAX_LENGTH {
        let kept: String = clusters[..SELECTION_LABEL_MAX_LENGTH].concat();
        return format!("{}…", kept.trim_end());
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_unchanged() {
        assert_eq!(truncate_selection_for_label(""), "");
        assert_eq!(truncate_selection_for_label("hello"), "hello");
        assert_eq!(
            truncate_selection_for_label(&"a".repeat(30)),
            "a".repeat(30)
        );
        // Exactly 30 clusters keep even trailing whitespace.
        let text = format!("{} ", "a".repeat(29));
        assert_eq!(truncate_selection_for_label(&text), text);
    }

    #[test]
    fn long_text_is_cut_at_thirty_clusters() {
        assert_eq!(
            truncate_selection_for_label(&"a".repeat(31)),
            format!("{}…", "a".repeat(30))
        );
        assert_eq!(
            truncate_selection_for_label(&"a".repeat(100)),
            format!("{}…", "a".repeat(30))
        );
    }

    #[test]
    fn trailing_whitespace_is_trimmed_before_the_ellipsis() {
        let text = format!("{}   more", "a".repeat(27));
        assert_eq!(
            truncate_selection_for_label(&text),
            format!("{}…", "a".repeat(27))
        );
    }

    #[test]
    fn combining_marks_stay_with_their_base() {
        // e + combining acute is one cluster, so 31 of them cut to 30.
        let cluster = "e\u{0301}";
        assert_eq!(
            truncate_selection_for_label(&cluster.repeat(31)),
            format!("{}…", cluster.repeat(30))
        );
        assert_eq!(
            truncate_selection_for_label(&cluster.repeat(30)),
            cluster.repeat(30)
        );
    }

    #[test]
    fn emoji_sequences_are_single_clusters() {
        // ZWJ family, flag, skin tone, and keycap each count once.
        for cluster in ["👨‍👩‍👧", "🇮🇩", "👍🏽", "1️⃣", "✈️"] {
            assert_eq!(
                truncate_selection_for_label(&cluster.repeat(31)),
                format!("{}…", cluster.repeat(30)),
                "{cluster}"
            );
            assert_eq!(
                truncate_selection_for_label(&cluster.repeat(30)),
                cluster.repeat(30),
                "{cluster}"
            );
        }
    }

    #[test]
    fn crlf_is_one_cluster() {
        let text = format!("{}\r\nx", "a".repeat(28));
        assert_eq!(truncate_selection_for_label(&text), text);
        let text = format!("{}\r\nxy", "a".repeat(28));
        assert_eq!(
            truncate_selection_for_label(&text),
            format!("{}\r\nx…", "a".repeat(28))
        );
    }
}
