//! Port of `src/renderer/helpers/search-correction.js`.
//! The unit tests below mirror `tests/unit/search-correction.test.mjs`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchCorrectionType {
    ShowingResultsFor,
    IncludingResultsFor,
    DidYouMean,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchCorrection {
    pub correction_type: SearchCorrectionType,
    pub corrected_query: String,
    /// YouTube offers no uncorrected search for some queries, such as
    /// hashtags, and ignores the request to turn correction off.
    pub can_search_original: bool,
}

/// One search result node; `corrected_query` is its `toString()` text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResultNode<'a> {
    pub node_type: &'a str,
    pub corrected_query: Option<&'a str>,
    pub has_original_query_endpoint: bool,
}

pub fn parse_search_correction(
    results: Option<&[SearchResultNode<'_>]>,
) -> Option<SearchCorrection> {
    let node = results?.iter().find(|item| {
        matches!(
            item.node_type,
            "ShowingResultsFor" | "IncludingResultsFor" | "DidYouMean"
        )
    })?;
    let corrected_query = node.corrected_query?.trim();
    if corrected_query.is_empty() {
        return None;
    }
    Some(SearchCorrection {
        correction_type: match node.node_type {
            "ShowingResultsFor" => SearchCorrectionType::ShowingResultsFor,
            "IncludingResultsFor" => SearchCorrectionType::IncludingResultsFor,
            _ => SearchCorrectionType::DidYouMean,
        },
        corrected_query: corrected_query.to_string(),
        can_search_original: node.has_original_query_endpoint,
    })
}

// Protobuf field 8 ({ 1: 1 }), which YouTube adds to the params of its
// "Search instead for" link to turn off spelling correction.
const NO_SPELL_CORRECTION_BYTES: [u8; 4] = [0x42, 0x02, 0x08, 0x01];

/// Appending a field to encoded protobuf params merges it with the existing
/// filters, so the user's filters still apply. `params` is URL-encoded
/// base64; `None` where JavaScript's `atob`/`decodeURIComponent` would throw.
pub fn disable_search_spell_correction(params: &str) -> Option<String> {
    let mut bytes = base64_decode(&percent_decode(params)?)?;
    bytes.extend_from_slice(&NO_SPELL_CORRECTION_BYTES);
    Some(percent_encode(&base64_encode(&bytes)))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// JavaScript's `encodeURIComponent`.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n =
            chunk.iter().fold(0u32, |acc, &b| (acc << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 == 1 {
        return None;
    }
    let value = |b: u8| BASE64.iter().position(|&c| c == b).map(|p| p as u32);
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        let padding = chunk.iter().filter(|&&b| b == b'=').count();
        let mut n = 0u32;
        for &b in chunk {
            n = (n << 6) | if b == b'=' { 0 } else { value(b)? };
        }
        n <<= 6 * (4 - chunk.len());
        out.push((n >> 16) as u8);
        if chunk.len() > 2 && padding < 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 && padding < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node<'a>(
        node_type: &'a str,
        corrected_query: Option<&'a str>,
        has_original_query_endpoint: bool,
    ) -> SearchResultNode<'a> {
        SearchResultNode {
            node_type,
            corrected_query,
            has_original_query_endpoint,
        }
    }

    #[test]
    fn parses_an_automatic_search_correction() {
        let results = [
            node("ShowingResultsFor", Some("minecraft speedrun"), true),
            node("Video", None, false),
        ];
        assert_eq!(
            parse_search_correction(Some(&results)),
            Some(SearchCorrection {
                correction_type: SearchCorrectionType::ShowingResultsFor,
                corrected_query: "minecraft speedrun".to_string(),
                can_search_original: true,
            })
        );
    }

    #[test]
    fn parses_search_suggestions_without_automatic_correction() {
        let results = [
            node("Video", None, false),
            node("DidYouMean", Some("how to tie a tie"), false),
        ];
        assert_eq!(
            parse_search_correction(Some(&results)),
            Some(SearchCorrection {
                correction_type: SearchCorrectionType::DidYouMean,
                corrected_query: "how to tie a tie".to_string(),
                can_search_original: false,
            })
        );
        let results = [node("IncludingResultsFor", Some("lofi"), true)];
        assert_eq!(
            parse_search_correction(Some(&results)),
            Some(SearchCorrection {
                correction_type: SearchCorrectionType::IncludingResultsFor,
                corrected_query: "lofi".to_string(),
                can_search_original: true,
            })
        );
    }

    #[test]
    fn marks_corrections_that_youtube_offers_no_uncorrected_search_for() {
        // YouTube omits the "Search only for" link for hashtag searches.
        let results = [node("IncludingResultsFor", Some("cooking"), false)];
        assert_eq!(
            parse_search_correction(Some(&results)),
            Some(SearchCorrection {
                correction_type: SearchCorrectionType::IncludingResultsFor,
                corrected_query: "cooking".to_string(),
                can_search_original: false,
            })
        );
    }

    #[test]
    fn ignores_searches_without_a_usable_correction() {
        assert_eq!(parse_search_correction(None), None);
        assert_eq!(
            parse_search_correction(Some(&[node("Video", None, false)])),
            None
        );
        assert_eq!(
            parse_search_correction(Some(&[node("DidYouMean", Some(" "), false)])),
            None
        );
    }

    #[test]
    fn turns_off_spelling_correction_without_dropping_the_encoded_filters() {
        // YouTube.js' params for the default filters, and YouTube's
        // "Search instead for" params.
        assert_eq!(
            disable_search_spell_correction("EgA%3D").as_deref(),
            Some("EgBCAggB")
        );
        assert_eq!(
            disable_search_spell_correction("").as_deref(),
            Some("QgIIAQ%3D%3D")
        );
        // Popularity, this year, videos, HD
        assert_eq!(
            disable_search_spell_correction("CAMSBggFEAEgAQ%3D%3D").as_deref(),
            Some("CAMSBggFEAEgAUICCAE%3D")
        );
    }
}
