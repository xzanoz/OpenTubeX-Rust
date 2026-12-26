//! Transferable settings, ported from `src/nonTransferableSettings.js`.
//!
//! Caller boundary: the setting traits and the separate-profile
//! seen-marks rule stay with the caller, which answers
//! `is_non_transferable` (the JS `NON_TRANSFERABLE_SETTINGS` set) and
//! `is_separate_profile_seen_marks` for a setting ID, and wraps each
//! value as text or other so only a string instance URL is rewritten.
//! The tests mirror the JS cases in
//! `tests/unit/setting-traits.test.mjs` (secrets are not exported)
//! and `tests/unit/scheduled-backups.test.mjs` (instance credentials
//! are dropped however the URL is written), plus the filter branches.

/// A setting value: only text can be the instance URL the JS
/// rewrites; everything else passes through untouched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingValue<V> {
    Text(String),
    Other(V),
}

/// The settings that exports and backups include: everything except
/// the non-transferable ones, separate profiles' seen marks (which
/// stay on this device like the shared ones), and profiles' own
/// settings, saved under their profile. Entry order is kept, as
/// `Object.fromEntries` keeps it.
pub fn transferable_settings<V>(
    settings: Vec<(String, SettingValue<V>)>,
    is_non_transferable: impl Fn(&str) -> bool,
    is_separate_profile_seen_marks: impl Fn(&str) -> bool,
) -> Vec<(String, SettingValue<V>)> {
    settings
        .into_iter()
        .filter(|(key, _)| {
            !is_non_transferable(key)
                && !is_separate_profile_seen_marks(key)
                && !key.starts_with("profileSettings-")
        })
        .map(|(key, value)| {
            // Saving splits credentials off, but not off a URL that
            // does not parse, such as one with an invalid port; the
            // JS rewrites the string either way it can.
            let value = match value {
                SettingValue::Text(text)
                    if matches!(
                        key.as_str(),
                        "defaultInvidiousInstance"
                            | "sponsorBlockUrl"
                            | "deArrowThumbnailGeneratorUrl"
                            | "returnYouTubeDislikesUrl"
                            | "peerTubeSearchServer"
                            | "rssHubInstance"
                    ) =>
                {
                    SettingValue::Text(sanitize_default_invidious_instance(&text))
                }
                value => value,
            };
            (key, value)
        })
        .collect()
}

/// JavaScript `String.prototype.trim`: WhiteSpace plus line
/// terminators, which is wider than Rust's `char::is_whitespace`.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// Trims the instance URL, removes the tabs and line breaks URLs
/// ignore, and splits any credentials off the authority: the JS
/// `/^([a-z][\w+.-]*:[/\\]*)[^/\\?#]*@/i` replacement, whose greedy
/// middle takes the last `@` before the path, query or fragment.
pub fn sanitize_default_invidious_instance(instance: &str) -> String {
    let cleaned: String = js_trim(instance)
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();

    let bytes = cleaned.as_bytes();
    // Protocol-relative `//user:pass@host`: no scheme, but the
    // authority still carries credentials to split off.
    if bytes.len() >= 2 && matches!(bytes[0], b'/' | b'\\') && matches!(bytes[1], b'/' | b'\\') {
        let mut index = 0;
        while index < bytes.len() && matches!(bytes[index], b'/' | b'\\') {
            index += 1;
        }
        let mut at = None;
        let mut scan = index;
        while scan < bytes.len() && !matches!(bytes[scan], b'/' | b'\\' | b'?' | b'#') {
            if bytes[scan] == b'@' {
                at = Some(scan);
            }
            scan += 1;
        }
        return match at {
            Some(at) => format!("{}{}", &cleaned[..index], &cleaned[at + 1..]),
            None => cleaned,
        };
    }
    // Scheme: `[a-z]` then `[\w+.-]*`, case-insensitive, ASCII `\w`.
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return cleaned;
    }
    let mut index = 1;
    while index < bytes.len()
        && (bytes[index].is_ascii_alphanumeric()
            || matches!(bytes[index], b'_' | b'+' | b'.' | b'-'))
    {
        index += 1;
    }
    if index >= bytes.len() || bytes[index] != b':' {
        return cleaned;
    }
    index += 1;
    while index < bytes.len() && matches!(bytes[index], b'/' | b'\\') {
        index += 1;
    }
    // `[^/\\?#]*@`: the last `@` before a delimiter ends the credentials.
    let mut at = None;
    let mut scan = index;
    while scan < bytes.len() && !matches!(bytes[scan], b'/' | b'\\' | b'?' | b'#') {
        if bytes[scan] == b'@' {
            at = Some(scan);
        }
        scan += 1;
    }
    match at {
        Some(at) => format!("{}{}", &cleaned[..index], &cleaned[at + 1..]),
        None => cleaned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> SettingValue<i64> {
        SettingValue::Text(value.to_string())
    }

    #[test]
    fn secrets_are_not_exported() {
        // Mirrors tests/unit/setting-traits.test.mjs, with the traits
        // set answered by the caller.
        let settings = vec![
            ("syncServerToken".to_string(), text("token")),
            ("uiScale".to_string(), SettingValue::Other(110)),
        ];
        let transferable =
            transferable_settings(settings, |key| key == "syncServerToken", |_| false);
        assert_eq!(
            transferable,
            vec![("uiScale".to_string(), SettingValue::Other(110))]
        );
    }

    #[test]
    fn profile_and_seen_marks_settings_stay_on_the_device() {
        let settings = vec![
            ("profileSettings-abc".to_string(), text("x")),
            ("seenMarks-abc".to_string(), text("x")),
            ("uiScale".to_string(), SettingValue::Other(110)),
        ];
        let transferable =
            transferable_settings(settings, |_| false, |key| key.starts_with("seenMarks-"));
        assert_eq!(
            transferable,
            vec![("uiScale".to_string(), SettingValue::Other(110))]
        );
    }

    #[test]
    fn instance_credentials_are_dropped_however_the_url_is_written() {
        // Mirrors tests/unit/scheduled-backups.test.mjs.
        for (instance, expected) in [
            (
                "https:user:pass@invidious.example",
                "https:invidious.example",
            ),
            (
                "https:\\\\user:pass@invidious.example/",
                "https:\\\\invidious.example/",
            ),
            (
                "https:\t//user:pass@invidious.example:84433",
                "https://invidious.example:84433",
            ),
            (
                "https://invidious.example/watch@later",
                "https://invidious.example/watch@later",
            ),
        ] {
            let settings = vec![("defaultInvidiousInstance".to_string(), text(instance))];
            let transferable = transferable_settings(settings, |_| false, |_| false);
            assert_eq!(
                transferable,
                vec![("defaultInvidiousInstance".to_string(), text(expected))],
                "{instance}"
            );
        }
    }

    #[test]
    fn sanitize_branches() {
        // Trimmed, with tabs and line breaks removed everywhere.
        assert_eq!(
            sanitize_default_invidious_instance("  https://invidi\nous.example\r\n"),
            "https://invidious.example"
        );
        // No scheme, or no credentials: unchanged.
        assert_eq!(
            sanitize_default_invidious_instance("invidious.example"),
            "invidious.example"
        );
        assert_eq!(
            sanitize_default_invidious_instance("https://invidious.example"),
            "https://invidious.example"
        );
        // An `@` only in the query or fragment is not credentials.
        assert_eq!(
            sanitize_default_invidious_instance("https://invidious.example?next=@x"),
            "https://invidious.example?next=@x"
        );
        // The greedy middle takes the last `@` in the authority.
        assert_eq!(
            sanitize_default_invidious_instance("https://user@host@invidious.example"),
            "https://invidious.example"
        );
        // Scheme characters and case follow the JS pattern.
        assert_eq!(
            sanitize_default_invidious_instance("HTTPS://user:pass@invidious.example"),
            "HTTPS://invidious.example"
        );
        // Protocol-relative authorities carry credentials too.
        assert_eq!(
            sanitize_default_invidious_instance("//user:pass@host.example/x"),
            "//host.example/x"
        );
        assert_eq!(
            sanitize_default_invidious_instance("\\\\user:pass@host.example"),
            "\\\\host.example"
        );
        // A BOM prefix does not hide the scheme.
        assert_eq!(
            sanitize_default_invidious_instance("\u{feff}https://user:pass@host.example"),
            "https://host.example"
        );
        // A non-string instance value passes through.
        let settings = vec![(
            "defaultInvidiousInstance".to_string(),
            SettingValue::Other(42),
        )];
        assert_eq!(
            transferable_settings(settings, |_| false, |_| false),
            vec![(
                "defaultInvidiousInstance".to_string(),
                SettingValue::Other(42)
            )]
        );
    }
}
