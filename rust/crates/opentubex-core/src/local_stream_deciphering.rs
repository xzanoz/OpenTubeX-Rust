//! Deciphering a load's stream URLs, ported from
//! `decipherFormats` and the deciphering and legacy-format
//! blocks of `loadLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`. The manifest URL
//! rewriting itself is ported in `local_manifest_decipher`.
//!
//! Caller boundary: the player script and its deciphering (the
//! documented JS bridge), requesting the WEB legacy formats,
//! and every timer stay with the caller, which performs the
//! steps in the order this module names. Format URLs handed to
//! [`append_po_token`] are already the normalized form
//! `new URL` produces, as an invalid URL would throw in the
//! source; only the query is rewritten here, with
//! `URLSearchParams` set/serialize semantics. No JavaScript
//! unit test covers this deciphering directly, so the tests
//! follow the source branches.

/// One format, reduced to the deciphered URL the load writes
/// back. The original URL is never overwritten: `toDash`
/// deciphers the format again, and an overwritten URL would
/// have its `n` parameter deciphered twice and break.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormatUrl {
    pub free_tube_url: Option<String>,
}

/// Decipher every format in order, writing each result to its
/// `freeTubeUrl`. `decipher` is one format's
/// `format.decipher(player)`, by index. A failure stops the
/// loop, as the source's `await` does: earlier formats keep
/// their deciphered URLs, the failing and later ones stay
/// untouched.
pub fn decipher_formats<E>(
    formats: &mut [FormatUrl],
    mut decipher: impl FnMut(usize) -> Result<String, E>,
) -> Result<(), E> {
    for (index, format) in formats.iter_mut().enumerate() {
        format.free_tube_url = Some(decipher(index)?);
    }
    Ok(())
}

/// One deciphering step of a load's streaming data, in the
/// order the source performs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecipherStep {
    Formats,
    SabrUrl,
    DashManifest,
    HlsManifest,
}

/// The deciphering steps for one load. VisionOS streams are
/// already direct URLs and need no deciphering, and without
/// streaming data there is nothing to decipher; each manifest
/// and the SABR URL are only deciphered when present. The
/// manifests take the stream PO token, DASH as DASH and HLS
/// as HLS.
pub fn decipher_steps(
    has_streaming_data: bool,
    uses_vision_os_streams: bool,
    has_sabr_url: bool,
    has_dash_manifest: bool,
    has_hls_manifest: bool,
) -> Vec<DecipherStep> {
    if !has_streaming_data || uses_vision_os_streams {
        return Vec::new();
    }
    let mut steps = vec![DecipherStep::Formats];
    if has_sabr_url {
        steps.push(DecipherStep::SabrUrl);
    }
    if has_dash_manifest {
        steps.push(DecipherStep::DashManifest);
    }
    if has_hls_manifest {
        steps.push(DecipherStep::HlsManifest);
    }
    steps
}

/// Where the WEB legacy formats behind visionOS streams come
/// from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyFormatsSource {
    /// The formats the load already holds, held back by the WEB
    /// streams' preroll.
    HeldFormats,
    /// A fresh `/player` request for the player script loaded
    /// here, held back by its own response's preroll.
    RequestFormats,
}

/// Decide the legacy formats source. The page's own formats
/// need its variant of the player script: a response the load
/// executed itself, or a page whose streams fit the script,
/// serves the held formats.
pub fn legacy_formats_source(
    response_is_page_response: bool,
    page_streams_fit_player: bool,
) -> LegacyFormatsSource {
    if !response_is_page_response || page_streams_fit_player {
        LegacyFormatsSource::HeldFormats
    } else {
        LegacyFormatsSource::RequestFormats
    }
}

/// The legacy formats request cache: concurrent callers share
/// one request, and a failed token or decipher can be retried
/// because the failure clears the cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacyFormatsCache {
    pub request_in_flight_or_done: bool,
}

impl LegacyFormatsCache {
    /// Whether a call must start the request, rather than
    /// return the cached one. Starting marks the cache.
    pub fn begin(&mut self) -> bool {
        if self.request_in_flight_or_done {
            false
        } else {
            self.request_in_flight_or_done = true;
            true
        }
    }

    /// A failed request clears the cache for the next call.
    pub fn fail(&mut self) {
        self.request_in_flight_or_done = false;
    }
}

/// How long the legacy formats wait out their preroll once
/// deciphered; a preroll already over waits nothing, as a
/// negative `setTimeout` delay does.
pub fn preroll_wait_ms(ad_end_time_unix_ms: i64, now_ms: i64) -> i64 {
    ad_end_time_unix_ms.saturating_sub(now_ms).max(0)
}

/// Percent-decode one query component the way `URLSearchParams`
/// does: `+` is a space, invalid escapes stay literal, and
/// invalid UTF-8 becomes replacement characters.
fn decode_component(component: &str) -> String {
    let bytes = component.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Encode one query component as `application/x-www-form-urlencoded`,
/// the `URLSearchParams` serialization.
fn encode_component(component: &str) -> String {
    let mut encoded = String::new();
    for byte in component.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push('%');
                encoded.push_str(&format!("{byte:02X}"));
            }
        }
    }
    encoded
}

/// Set the `pot` query parameter of a deciphered format URL,
/// as the legacy formats do once their preroll is over.
/// Setting replaces the first `pot` and drops later duplicates,
/// and every pair is decoded and re-encoded, as
/// `URLSearchParams` serializes them.
pub fn append_po_token(url: &str, po_token: &str) -> String {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (url, None),
    };
    let (base, query) = match before_fragment.split_once('?') {
        Some((base, query)) => (base, query),
        None => (before_fragment, ""),
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut pot_set = false;
    if !query.is_empty() {
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode_component(key);
            if key == "pot" {
                if pot_set {
                    continue;
                }
                pot_set = true;
                pairs.push((key, po_token.to_string()));
            } else {
                pairs.push((key, decode_component(value)));
            }
        }
    }
    if !pot_set {
        pairs.push(("pot".to_string(), po_token.to_string()));
    }
    let mut result = String::from(base);
    result.push('?');
    for (index, (key, value)) in pairs.iter().enumerate() {
        if index > 0 {
            result.push('&');
        }
        result.push_str(&encode_component(key));
        result.push('=');
        result.push_str(&encode_component(value));
    }
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_decipher_in_order_into_free_tube_url() {
        let mut formats = vec![FormatUrl::default(); 3];
        let mut order = Vec::new();
        decipher_formats(&mut formats, |index| {
            order.push(index);
            Ok::<_, &str>(format!("https://example.com/{index}"))
        })
        .unwrap();
        assert_eq!(order, [0, 1, 2]);
        assert_eq!(
            formats[1].free_tube_url.as_deref(),
            Some("https://example.com/1")
        );
    }

    #[test]
    fn a_decipher_failure_stops_the_loop() {
        let mut formats = vec![FormatUrl::default(); 3];
        let result = decipher_formats(&mut formats, |index| {
            if index == 1 {
                Err("bad signature")
            } else {
                Ok(format!("url{index}"))
            }
        });
        assert_eq!(result, Err("bad signature"));
        assert_eq!(formats[0].free_tube_url.as_deref(), Some("url0"));
        assert_eq!(formats[1].free_tube_url, None);
        assert_eq!(formats[2].free_tube_url, None);
    }

    #[test]
    fn decipher_steps_skip_vision_os_and_missing_urls() {
        assert_eq!(
            decipher_steps(true, false, true, true, true),
            [
                DecipherStep::Formats,
                DecipherStep::SabrUrl,
                DecipherStep::DashManifest,
                DecipherStep::HlsManifest
            ]
        );
        assert_eq!(
            decipher_steps(true, false, false, false, true),
            [DecipherStep::Formats, DecipherStep::HlsManifest]
        );
        assert!(decipher_steps(true, true, true, true, true).is_empty());
        assert!(decipher_steps(false, false, true, true, true).is_empty());
    }

    #[test]
    fn legacy_formats_come_from_the_page_only_when_it_fits() {
        assert_eq!(
            legacy_formats_source(true, true),
            LegacyFormatsSource::HeldFormats
        );
        assert_eq!(
            legacy_formats_source(true, false),
            LegacyFormatsSource::RequestFormats
        );
        // An executed response's formats fit by construction.
        assert_eq!(
            legacy_formats_source(false, false),
            LegacyFormatsSource::HeldFormats
        );
    }

    #[test]
    fn the_legacy_request_is_shared_and_retried_after_failure() {
        let mut cache = LegacyFormatsCache::default();
        assert!(cache.begin());
        assert!(!cache.begin());
        cache.fail();
        assert!(cache.begin());
        assert!(!cache.begin());
    }

    #[test]
    fn preroll_waits_never_go_negative() {
        assert_eq!(preroll_wait_ms(31_000, 1_000), 30_000);
        assert_eq!(preroll_wait_ms(1_000, 1_000), 0);
        assert_eq!(preroll_wait_ms(1_000, 2_000), 0);
    }

    #[test]
    fn the_po_token_is_set_on_the_query() {
        assert_eq!(
            append_po_token("https://example.com/videoplayback?expire=1&itag=18", "tok"),
            "https://example.com/videoplayback?expire=1&itag=18&pot=tok"
        );
        assert_eq!(
            append_po_token("https://example.com/videoplayback", "tok"),
            "https://example.com/videoplayback?pot=tok"
        );
        // The fragment stays last.
        assert_eq!(
            append_po_token("https://example.com/v?a=1#t=5", "tok"),
            "https://example.com/v?a=1&pot=tok#t=5"
        );
    }

    #[test]
    fn setting_pot_replaces_the_first_and_drops_duplicates() {
        assert_eq!(
            append_po_token("https://example.com/v?pot=old&a=1&pot=older", "new"),
            "https://example.com/v?pot=new&a=1"
        );
        // An encoded key still names the parameter.
        assert_eq!(
            append_po_token("https://example.com/v?p%6Ft=old", "new"),
            "https://example.com/v?pot=new"
        );
    }

    #[test]
    fn pairs_are_decoded_and_reencoded_like_url_search_params() {
        // `%20` serializes back as `+`, a bare key gains its `=`,
        // and the token itself is form-encoded.
        assert_eq!(
            append_po_token("https://example.com/v?q=a%20b&flag", "a+b/c="),
            "https://example.com/v?q=a+b&flag=&pot=a%2Bb%2Fc%3D"
        );
        // An invalid escape stays literal, then encodes its `%`.
        assert_eq!(
            append_po_token("https://example.com/v?q=%zz", "tok"),
            "https://example.com/v?q=%25zz&pot=tok"
        );
    }
}
