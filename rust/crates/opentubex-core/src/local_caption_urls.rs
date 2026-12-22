//! Caption-track URL preparation, ported from `prepareCaptionUrls` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the youtubei.js caption tracks stay with the caller,
//! which hands in each track's `base_url` (already the normalized form
//! `new URL` produces, as an invalid URL would throw in the source) and
//! writes the returned URLs back. Only the query is rewritten here, with
//! `URLSearchParams` set/delete/serialize semantics: setting replaces the
//! first occurrence and drops later duplicates, pairs are decoded and
//! re-encoded as `application/x-www-form-urlencoded`.

/// Rewrites every caption track URL: the PO token parameters when a token
/// is given, the caption client name always, and no `xosf` (it adds
/// `position:63% line:0%` to the subtitle lines, placing them in the top
/// right corner). No captions (`None`) prepare to nothing.
pub fn prepare_caption_urls(
    base_urls: Option<&[&str]>,
    po_token: Option<&str>,
    caption_client_name: &str,
) -> Vec<String> {
    base_urls
        .unwrap_or(&[])
        .iter()
        .map(|url| prepare_caption_url(url, po_token, caption_client_name))
        .collect()
}

fn prepare_caption_url(url: &str, po_token: Option<&str>, caption_client_name: &str) -> String {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (url, None),
    };
    let (base, query) = match before_fragment.split_once('?') {
        Some((base, query)) => (base, query),
        None => (before_fragment, ""),
    };
    let mut pairs: Vec<(String, String)> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (decode(name), decode(value)),
            None => (decode(pair), String::new()),
        })
        .collect();

    if let Some(po_token) = po_token.filter(|token| !token.is_empty()) {
        set(&mut pairs, "potc", "1");
        set(&mut pairs, "pot", po_token);
    }
    set(&mut pairs, "c", caption_client_name);
    pairs.retain(|(name, _)| name != "xosf");

    let query = pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    let mut result = format!("{base}?{query}");
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }
    result
}

fn set(pairs: &mut Vec<(String, String)>, name: &str, value: &str) {
    let mut replaced = false;
    pairs.retain_mut(|pair| {
        if pair.0 != name {
            return true;
        }
        if replaced {
            return false;
        }
        replaced = true;
        pair.1 = value.to_owned();
        true
    });
    if !replaced {
        pairs.push((name.to_owned(), value.to_owned()));
    }
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` a byte; a stray `%`
/// stays literal. Invalid UTF-8 becomes replacement characters, as in JS.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The `application/x-www-form-urlencoded` serializer `URLSearchParams`
/// uses: alphanumerics and `*`, `-`, `.`, `_` stay, space becomes `+`,
/// everything else is percent-encoded.
fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_captions_prepare_to_nothing() {
        assert!(prepare_caption_urls(None, Some("tok"), "WEB").is_empty());
        assert!(prepare_caption_urls(Some(&[]), None, "WEB").is_empty());
    }

    #[test]
    fn token_and_client_are_appended_and_xosf_removed() {
        let urls = prepare_caption_urls(
            Some(&["https://www.youtube.com/api/timedtext?v=abc&xosf=1&lang=en"]),
            Some("tok"),
            "WEB",
        );
        assert_eq!(
            urls,
            ["https://www.youtube.com/api/timedtext?v=abc&lang=en&potc=1&pot=tok&c=WEB"]
        );
    }

    #[test]
    fn without_token_only_the_client_is_set() {
        for token in [None, Some("")] {
            let urls = prepare_caption_urls(Some(&["https://h/p?xosf=1"]), token, "TV");
            assert_eq!(urls, ["https://h/p?c=TV"]);
        }
        // A URL without a query gains one.
        let urls = prepare_caption_urls(Some(&["https://h/p"]), None, "TV");
        assert_eq!(urls, ["https://h/p?c=TV"]);
    }

    #[test]
    fn setting_replaces_first_and_drops_duplicates_in_place() {
        let urls = prepare_caption_urls(
            Some(&["https://h/p?c=OLD&v=1&c=OLDER&pot=stale&xosf=1&xosf=2"]),
            Some("new"),
            "WEB",
        );
        assert_eq!(urls, ["https://h/p?c=WEB&v=1&pot=new&potc=1"]);
    }

    #[test]
    fn existing_pairs_are_decoded_and_reencoded() {
        // `%20` and `+` both serialize as `+`; `~` and `/` are encoded.
        let urls = prepare_caption_urls(
            Some(&["https://h/p?name=a%20b+c&path=%7E%2Fx&flag&bad=%zz"]),
            None,
            "W B",
        );
        assert_eq!(
            urls,
            ["https://h/p?name=a+b+c&path=%7E%2Fx&flag=&bad=%25zz&c=W+B"]
        );
    }

    #[test]
    fn fragment_survives_after_the_query() {
        let urls = prepare_caption_urls(Some(&["https://h/p?v=1#frag"]), Some("t+k"), "WEB");
        assert_eq!(urls, ["https://h/p?v=1&potc=1&pot=t%2Bk&c=WEB#frag"]);
    }
}
