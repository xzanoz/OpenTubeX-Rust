//! Manifest URL preparation around the player decipher step, ported
//! from `decipherManifestUrl` and the manifest choice of
//! `getLocalVrHlsManifest` in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the youtubei.js player stays with the caller,
//! which deciphers the URL [`prepare_manifest_for_decipher`] returns
//! and hands the result to [`finish_manifest_decipher`]. URLs arrive
//! in the normalized form `new URL` produces; this module splits
//! origin, path, query, and fragment itself instead of depending on
//! a URL crate, and reproduces the `URLSearchParams` and
//! `encodeURIComponent` encodings the source relies on. A malformed
//! percent escape in a path value is the source's `URIError` from
//! `decodeURIComponent`, reported as [`ManifestError::BadEscape`].

/// How long the panoramic HLS request may take before it is given up
/// on: the `AbortSignal.timeout(10000)` of `getLocalVrHlsManifest`.
pub const VR_HLS_TIMEOUT_MS: u64 = 10_000;

/// The DASH manifest version the source pins, as a path or query
/// value depending on the URL shape.
pub const DASH_MPD_VERSION: &str = "7";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestError {
    /// A path value `decodeURIComponent` would reject.
    BadEscape,
    /// A URL without the `scheme://authority` shape manifest URLs
    /// always carry; `new URL` would throw on it in the source.
    NotAbsolute,
}

/// Which of the source's two branches a manifest URL took, and the
/// URL to hand the player's decipher step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreparedManifest {
    /// The URL already carried query parameters: the PO token and
    /// the DASH version went into the query, and the deciphered URL
    /// is used as it comes back.
    Query(String),
    /// The URL carried its parameters as path pairs: they moved
    /// into the query for deciphering and move back afterwards.
    Path(String),
}

impl PreparedManifest {
    pub fn url_to_decipher(&self) -> &str {
        match self {
            PreparedManifest::Query(url) | PreparedManifest::Path(url) => url,
        }
    }
}

struct SplitUrl<'a> {
    origin: &'a str,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn split_url(url: &str) -> Result<SplitUrl<'_>, ManifestError> {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (url, None),
    };
    let (before_query, query) = match before_fragment.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (before_fragment, None),
    };
    let scheme_end = before_query.find("://").ok_or(ManifestError::NotAbsolute)?;
    let after_scheme = &before_query[scheme_end + 3..];
    let (authority, path) = match after_scheme.find('/') {
        Some(index) => (&after_scheme[..index], &after_scheme[index..]),
        None => (after_scheme, ""),
    };
    if authority.is_empty() {
        return Err(ManifestError::NotAbsolute);
    }
    let origin_len = before_query.len() - path.len();
    Ok(SplitUrl {
        origin: &before_query[..origin_len],
        path,
        query,
        fragment,
    })
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// `decodeURIComponent`, except that a `+` stays a plus, as it does
/// there; query decoding passes `plus_as_space` for the
/// `URLSearchParams` reading of a query string.
fn percent_decode(text: &str, plus_as_space: bool) -> Result<String, ManifestError> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let high = bytes
                    .get(index + 1)
                    .copied()
                    .and_then(hex_value)
                    .ok_or(ManifestError::BadEscape)?;
                let low = bytes
                    .get(index + 2)
                    .copied()
                    .and_then(hex_value)
                    .ok_or(ManifestError::BadEscape)?;
                decoded.push(high * 16 + low);
                index += 3;
            }
            b'+' if plus_as_space => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).map_err(|_| ManifestError::BadEscape)
}

/// `encodeURIComponent`: everything but its unreserved set is
/// percent-encoded, including `/`, `?`, and `&`.
fn encode_component(text: &str) -> String {
    let mut encoded = String::new();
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
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The `application/x-www-form-urlencoded` writing `URLSearchParams`
/// uses when a URL is stringified: space becomes `+`, and only
/// alphanumerics and `*`, `-`, `.`, `_` stay literal.
fn encode_query_value(text: &str) -> String {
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

/// Query pairs in order, decoded the `URLSearchParams` way. A pair
/// without `=` has an empty value, and empty pairs from `&&` or a
/// trailing `&` are dropped, as the parser drops them.
fn query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (
                percent_decode(key, true).unwrap_or_else(|_| key.to_string()),
                percent_decode(value, true).unwrap_or_else(|_| value.to_string()),
            )
        })
        .collect()
}

/// `searchParams.set`: the first pair with the key takes the value,
/// later duplicates go, and a missing key is appended.
fn set_query_pair(pairs: &mut Vec<(String, String)>, key: &str, value: &str) {
    let mut found = false;
    pairs.retain_mut(|pair| {
        if pair.0 != key {
            return true;
        }
        if found {
            return false;
        }
        found = true;
        pair.1 = value.to_string();
        true
    });
    if !found {
        pairs.push((key.to_string(), value.to_string()));
    }
}

fn join_url(
    origin: &str,
    path: &str,
    pairs: &[(String, String)],
    fragment: Option<&str>,
) -> String {
    let mut url = format!("{origin}{path}");
    if !pairs.is_empty() {
        let query: Vec<String> = pairs
            .iter()
            .map(|(key, value)| {
                format!("{}={}", encode_query_value(key), encode_query_value(value))
            })
            .collect();
        url.push('?');
        url.push_str(&query.join("&"));
    }
    if let Some(fragment) = fragment {
        url.push('#');
        url.push_str(fragment);
    }
    url
}

/// The first half of `decipherManifestUrl`. An empty PO token is
/// the source's falsy one and is left out. A URL whose query is
/// present but empty (`...?`) has no parameters and takes the path
/// branch, as `searchParams.size` is 0 there.
pub fn prepare_manifest_for_decipher(
    url: &str,
    po_token: Option<&str>,
    is_dash: bool,
) -> Result<PreparedManifest, ManifestError> {
    let split = split_url(url)?;
    let mut pairs = split.query.map(query_pairs).unwrap_or_default();
    if !pairs.is_empty() {
        if let Some(token) = po_token.filter(|token| !token.is_empty()) {
            set_query_pair(&mut pairs, "pot", token);
        }
        if is_dash {
            set_query_pair(&mut pairs, "mpd_version", DASH_MPD_VERSION);
        }
        return Ok(PreparedManifest::Query(join_url(
            split.origin,
            split.path,
            &pairs,
            split.fragment,
        )));
    }

    let path_prefix = if is_dash {
        "/api/manifest/dash"
    } else {
        "/api/manifest/hls_variant"
    };
    // The source's plain `replace` removes the first occurrence of
    // the prefix wherever it sits in the path, not only at the
    // start.
    let rest = split.path.replacen(path_prefix, "", 1);
    let parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut index = 0;
    while index + 1 < parts.len() {
        let value = percent_decode(parts[index + 1], false)?;
        set_query_pair(&mut pairs, parts[index], &value);
        index += 2;
    }
    Ok(PreparedManifest::Path(join_url(
        split.origin,
        path_prefix,
        &pairs,
        split.fragment,
    )))
}

/// The second half of `decipherManifestUrl`, after the caller has
/// deciphered the prepared URL. The path branch moves every query
/// parameter the deciphered URL carries back into the path, in
/// order, then appends the PO token and the DASH version; the
/// token and version were not part of what was deciphered.
pub fn finish_manifest_decipher(
    prepared: &PreparedManifest,
    deciphered_url: &str,
    po_token: Option<&str>,
    is_dash: bool,
) -> Result<String, ManifestError> {
    if matches!(prepared, PreparedManifest::Query(_)) {
        return Ok(deciphered_url.to_string());
    }
    let split = split_url(deciphered_url)?;
    let mut path = split.path.to_string();
    for (key, value) in split.query.map(query_pairs).unwrap_or_default() {
        path.push('/');
        path.push_str(&key);
        path.push('/');
        path.push_str(&encode_component(&value));
    }
    if let Some(token) = po_token.filter(|token| !token.is_empty()) {
        path.push_str("/pot/");
        path.push_str(&encode_component(token));
    }
    if is_dash {
        path.push_str("/mpd_version/");
        path.push_str(DASH_MPD_VERSION);
    }
    Ok(join_url(split.origin, &path, &[], split.fragment))
}

/// What `getLocalVrHlsManifest` does with a `/player` answer: only
/// a string `hlsManifestUrl` is deciphered, anything else, and any
/// request failure, leaves the panoramic manifest unavailable
/// rather than failing the load. The request itself keeps the
/// metadata session untouched, carries the session player's
/// signature timestamp, and times out after [`VR_HLS_TIMEOUT_MS`].
pub fn vr_hls_manifest_to_decipher(hls_manifest_url: Option<&str>) -> Option<&str> {
    hls_manifest_url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_manifests_gain_token_and_dash_version_in_the_query() {
        let prepared = prepare_manifest_for_decipher(
            "https://manifest.googlevideo.com/api/manifest/dash/id/1?expire=9&pot=old&pot=older",
            Some("tok/en"),
            true,
        )
        .unwrap();
        assert_eq!(
            prepared,
            PreparedManifest::Query(
                "https://manifest.googlevideo.com/api/manifest/dash/id/1?expire=9&pot=tok%2Fen&mpd_version=7"
                    .to_string()
            )
        );
        // The deciphered URL is used exactly as it comes back.
        assert_eq!(
            finish_manifest_decipher(&prepared, "https://x.test/m?sig=abc", Some("tok"), true)
                .unwrap(),
            "https://x.test/m?sig=abc"
        );
    }

    #[test]
    fn query_manifests_without_token_or_dash_are_only_rewritten() {
        for token in [None, Some("")] {
            let prepared =
                prepare_manifest_for_decipher("https://x.test/hls?a=1+2&b", token, false).unwrap();
            assert_eq!(prepared.url_to_decipher(), "https://x.test/hls?a=1+2&b=");
        }
    }

    #[test]
    fn path_manifests_move_pairs_to_the_query_and_back() {
        let prepared = prepare_manifest_for_decipher(
            "https://manifest.googlevideo.com/api/manifest/hls_variant/id/abc%20def/itag/96",
            Some("po token"),
            false,
        )
        .unwrap();
        assert_eq!(
            prepared.url_to_decipher(),
            "https://manifest.googlevideo.com/api/manifest/hls_variant?id=abc+def&itag=96"
        );
        let finished = finish_manifest_decipher(
            &prepared,
            "https://manifest.googlevideo.com/api/manifest/hls_variant?id=abc+def&itag=96&sig=a%2Fb",
            Some("po token"),
            false,
        )
        .unwrap();
        assert_eq!(
            finished,
            "https://manifest.googlevideo.com/api/manifest/hls_variant/id/abc%20def/itag/96/sig/a%2Fb/pot/po%20token"
        );
    }

    #[test]
    fn dash_path_manifests_append_the_version_after_the_token() {
        let prepared =
            prepare_manifest_for_decipher("https://x.test/api/manifest/dash/id/1", None, true)
                .unwrap();
        assert_eq!(
            finish_manifest_decipher(
                &prepared,
                "https://x.test/api/manifest/dash?id=1",
                None,
                true
            )
            .unwrap(),
            "https://x.test/api/manifest/dash/id/1/mpd_version/7"
        );
    }

    #[test]
    fn odd_and_duplicate_path_pairs_follow_the_source() {
        // A trailing key without a value is dropped, a repeated key
        // keeps its first position with the last value, and an
        // empty query still counts as no parameters.
        let prepared = prepare_manifest_for_decipher(
            "https://x.test/api/manifest/hls_variant/id/1/id/2/orphan?",
            None,
            false,
        )
        .unwrap();
        assert_eq!(
            prepared,
            PreparedManifest::Path("https://x.test/api/manifest/hls_variant?id=2".to_string())
        );
    }

    #[test]
    fn a_prefix_later_in_the_path_is_the_one_removed() {
        let prepared = prepare_manifest_for_decipher(
            "https://x.test/other/api/manifest/hls_variant/id/1",
            None,
            false,
        )
        .unwrap();
        // `replace` cuts the prefix out of the middle, leaving the
        // leading segment as the first key.
        assert_eq!(
            prepared.url_to_decipher(),
            "https://x.test/api/manifest/hls_variant?other=id"
        );
    }

    #[test]
    fn malformed_inputs_are_errors_not_panics() {
        assert_eq!(
            prepare_manifest_for_decipher(
                "https://x.test/api/manifest/hls_variant/id/%zz",
                None,
                false
            ),
            Err(ManifestError::BadEscape)
        );
        assert_eq!(
            prepare_manifest_for_decipher("/api/manifest/hls_variant/id/1", None, false),
            Err(ManifestError::NotAbsolute)
        );
    }

    #[test]
    fn only_a_string_vr_manifest_is_deciphered() {
        assert_eq!(
            vr_hls_manifest_to_decipher(Some("https://x.test/m")),
            Some("https://x.test/m")
        );
        assert_eq!(vr_hls_manifest_to_decipher(None), None);
    }
}
