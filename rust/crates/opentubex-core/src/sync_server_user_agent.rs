//! Sync server user agent, ported from `src/syncServerUserAgent.js`.
//!
//! Caller boundary: the caller owns the outgoing request and passes its
//! headers as ordered name/value pairs, keeping the JavaScript object's
//! key order and its string-or-string-array values. This module mutates
//! the list in place, as the JavaScript mutates the headers object.
//! `tests/unit/sync-server-request.test.mjs` exercises this indirectly:
//! requests carry `User-Agent: OpenTubeX/<version>` and no version
//! marker header. That case is mirrored below; the remaining tests are
//! derived from the branches of the source.

pub const SYNC_SERVER_VERSION_HEADER: &str = "OpenTubeX-Client-Version";

/// A header value as the JavaScript holds it: one string, or the array
/// of strings a repeated header arrives as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderValue {
    Single(String),
    Multiple(Vec<String>),
}

/// Move the internal sync version marker into the outgoing user agent:
/// the first marker header (matched case-insensitively) is removed, and
/// a non-empty version becomes `User-Agent: OpenTubeX/<version>`,
/// replacing an existing exact `User-Agent` entry in place or appended
/// at the end, as a JavaScript property assignment would.
pub fn apply_sync_server_user_agent(headers: &mut Vec<(String, HeaderValue)>) {
    let Some(marker_index) = headers
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case(SYNC_SERVER_VERSION_HEADER))
    else {
        return;
    };

    let (_, marker_value) = headers.remove(marker_index);
    let version = match &marker_value {
        HeaderValue::Single(value) => Some(value.as_str()),
        HeaderValue::Multiple(values) => values.first().map(String::as_str),
    };
    if let Some(version) = version.filter(|version| !version.is_empty()) {
        let user_agent = HeaderValue::Single(format!("OpenTubeX/{version}"));
        match headers.iter_mut().find(|(name, _)| name == "User-Agent") {
            Some((_, value)) => *value = user_agent,
            None => headers.push(("User-Agent".to_string(), user_agent)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single(value: &str) -> HeaderValue {
        HeaderValue::Single(value.to_string())
    }

    #[test]
    fn marker_becomes_the_user_agent() {
        // Mirrors tests/unit/sync-server-request.test.mjs: the request
        // carries the versioned user agent and no marker header.
        let mut headers = vec![
            ("Accept".to_string(), single("application/json")),
            (SYNC_SERVER_VERSION_HEADER.to_string(), single("0.35.0")),
        ];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(
            headers,
            [
                ("Accept".to_string(), single("application/json")),
                ("User-Agent".to_string(), single("OpenTubeX/0.35.0")),
            ]
        );
    }

    #[test]
    fn marker_match_ignores_case_and_only_the_first_is_moved() {
        let mut headers = vec![
            ("opentubex-client-version".to_string(), single("1.0")),
            (SYNC_SERVER_VERSION_HEADER.to_string(), single("2.0")),
        ];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(
            headers,
            [
                (SYNC_SERVER_VERSION_HEADER.to_string(), single("2.0")),
                ("User-Agent".to_string(), single("OpenTubeX/1.0")),
            ]
        );
    }

    #[test]
    fn repeated_marker_uses_its_first_value() {
        let mut headers = vec![(
            SYNC_SERVER_VERSION_HEADER.to_string(),
            HeaderValue::Multiple(vec!["1.2.3".to_string(), "4.5.6".to_string()]),
        )];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(
            headers,
            [("User-Agent".to_string(), single("OpenTubeX/1.2.3"))]
        );
    }

    #[test]
    fn empty_version_only_removes_the_marker() {
        for marker in [
            single(""),
            HeaderValue::Multiple(Vec::new()),
            HeaderValue::Multiple(vec![String::new()]),
        ] {
            let mut headers = vec![
                (SYNC_SERVER_VERSION_HEADER.to_string(), marker),
                ("Accept".to_string(), single("application/json")),
            ];
            apply_sync_server_user_agent(&mut headers);
            assert_eq!(
                headers,
                [("Accept".to_string(), single("application/json"))]
            );
        }
    }

    #[test]
    fn without_a_marker_headers_are_untouched() {
        let mut headers = vec![("User-Agent".to_string(), single("Other/1"))];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(headers, [("User-Agent".to_string(), single("Other/1"))]);
    }

    #[test]
    fn existing_user_agent_is_replaced_in_place() {
        let mut headers = vec![
            ("User-Agent".to_string(), single("Other/1")),
            (SYNC_SERVER_VERSION_HEADER.to_string(), single("9.9")),
            ("Accept".to_string(), single("application/json")),
        ];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(
            headers,
            [
                ("User-Agent".to_string(), single("OpenTubeX/9.9")),
                ("Accept".to_string(), single("application/json")),
            ]
        );
    }

    #[test]
    fn differently_cased_user_agent_is_kept_alongside() {
        // JavaScript keys are case-sensitive, so assigning `User-Agent`
        // does not replace a `user-agent` entry.
        let mut headers = vec![
            ("user-agent".to_string(), single("Other/1")),
            (SYNC_SERVER_VERSION_HEADER.to_string(), single("9.9")),
        ];
        apply_sync_server_user_agent(&mut headers);
        assert_eq!(
            headers,
            [
                ("user-agent".to_string(), single("Other/1")),
                ("User-Agent".to_string(), single("OpenTubeX/9.9")),
            ]
        );
    }
}
