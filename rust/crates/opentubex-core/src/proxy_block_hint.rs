//! Port of `src/renderer/helpers/proxyBlockHint.js`.
//! Callers pass the error as `Some(text)` only where the JavaScript value is
//! a string (`None` for any other `unknown`), and supply the translation
//! lookup for the hint sentence.
//! No direct JavaScript unit test covers this module; the tests below
//! follow the source branches.

/// Whether a yt-dlp error may come from a site that blocks the proxy yt-dlp
/// used. Sites answer requests from IP addresses they block, such as those
/// of VPN servers and Tor exits, with one of these statuses; yt-dlp reports
/// them as `HTTP Error <status>` and ffmpeg, which downloads some formats
/// such as live HLS, as `HTTP error <status>`.
pub fn may_be_blocked_proxy(error: Option<&str>, use_proxy: bool) -> bool {
    use_proxy && error.is_some_and(has_blocked_status)
}

/// Adds a hint to a message that ends with a yt-dlp error the proxy may
/// cause.
pub fn append_proxy_block_hint(
    message: &str,
    error: Option<&str>,
    use_proxy: bool,
    translate: impl Fn(&str) -> String,
) -> String {
    if !may_be_blocked_proxy(error, use_proxy) {
        return message.to_string();
    }
    // The messages end with yt-dlp's English error, which often lacks a
    // full stop.
    let sentence = if message.ends_with(['.', '!', '?']) {
        message.to_string()
    } else {
        format!("{message}.")
    };
    format!(
        "{sentence} {}",
        translate("Settings.Proxy Settings.Proxy May Be Blocked")
    )
}

/// The JavaScript `/\bHTTP error (?:403|412|429)\b/i`: the literal phrase
/// with one space, case-insensitive, on word boundaries at both ends.
fn has_blocked_status(error: &str) -> bool {
    let bytes = error.as_bytes();
    // "HTTP error " is 11 bytes, then the three status digits.
    if bytes.len() < 14 {
        return false;
    }
    (0..=bytes.len() - 14).any(|start| {
        let window = &bytes[start..start + 14];
        window[..11].eq_ignore_ascii_case(b"HTTP error ")
            && matches!(&window[11..], b"403" | b"412" | b"429")
            && (start == 0 || !is_word_byte(bytes[start - 1]))
            && (start + 14 == bytes.len() || !is_word_byte(bytes[start + 14]))
    })
}

/// A JavaScript regex word character (`\w` without the unicode flag).
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn translate(key: &str) -> String {
        assert_eq!(key, "Settings.Proxy Settings.Proxy May Be Blocked");
        "The proxy may be blocked.".to_string()
    }

    #[test]
    fn blocked_statuses_match_only_through_a_proxy() {
        for error in [
            "ERROR: HTTP Error 403: Forbidden",
            "HTTP error 412",
            "ffmpeg: HTTP Error 429 Too Many Requests",
        ] {
            assert!(may_be_blocked_proxy(Some(error), true), "{error}");
            assert!(!may_be_blocked_proxy(Some(error), false), "{error}");
        }
        assert!(!may_be_blocked_proxy(None, true));
    }

    #[test]
    fn other_statuses_and_embedded_matches_do_not_count() {
        for error in [
            "HTTP Error 404: Not Found",
            "HTTP Error 4030",
            "xHTTP Error 403",
            "HTTP  Error 403",
            "HTTP Error403",
        ] {
            assert!(!may_be_blocked_proxy(Some(error), true), "{error}");
        }
        assert!(may_be_blocked_proxy(Some("HTTP Error 403."), true));
    }

    #[test]
    fn hint_is_appended_as_its_own_sentence() {
        assert_eq!(
            append_proxy_block_hint(
                "Download failed: HTTP Error 403",
                Some("HTTP Error 403"),
                true,
                translate
            ),
            "Download failed: HTTP Error 403. The proxy may be blocked."
        );
        assert_eq!(
            append_proxy_block_hint("Download failed!", Some("HTTP Error 429"), true, translate),
            "Download failed! The proxy may be blocked."
        );
        assert_eq!(
            append_proxy_block_hint("Download failed", Some("HTTP Error 404"), true, translate),
            "Download failed"
        );
        assert_eq!(
            append_proxy_block_hint("Download failed", Some("HTTP Error 403"), false, translate),
            "Download failed"
        );
    }
}
