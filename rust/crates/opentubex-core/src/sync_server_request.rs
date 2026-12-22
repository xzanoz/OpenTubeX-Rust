//! Headers shared by every sync-server request, ported from
//! `src/renderer/helpers/sync-server-request.js` (with the version
//! header name from `src/syncServerUserAgent.js`).
//!
//! Caller boundary: sending the request stays with the caller; this
//! only builds the header list. Header names are lowercased and
//! duplicate input names combine with `, `, as the JavaScript
//! `Headers` object does; the order here is first-seen order, where
//! `Headers` iteration is sorted. No JavaScript test covers this
//! function directly, so the tests below follow the source branches
//! (the request tests in `tests/unit/sync-server-request.test.mjs`
//! assert the resulting `Accept`, `Content-Type`, and version
//! headers on sent requests).

/// The client version header, `SYNC_SERVER_VERSION_HEADER` in
/// `src/syncServerUserAgent.js`.
pub const SYNC_SERVER_VERSION_HEADER: &str = "OpenTubeX-Client-Version";

fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    let name = name.to_ascii_lowercase();
    // Header values lose leading and trailing HTTP whitespace.
    let value = value.trim_matches([' ', '\t']);
    match headers.iter_mut().find(|(existing, _)| *existing == name) {
        Some((_, existing)) => *existing = value.to_string(),
        None => headers.push((name, value.to_string())),
    }
}

/// Builds the headers shared by every sync-server request from the
/// caller's own `headers`: a JSON `Accept` unless the caller set
/// one, the client `version` when non-empty, a JSON `Content-Type`
/// when the request `has_body`, and the `token` as `Authorization`
/// when non-empty.
pub fn create_sync_server_request_headers(
    headers: &[(String, String)],
    has_body: bool,
    token: &str,
    version: &str,
) -> Vec<(String, String)> {
    let mut request_headers: Vec<(String, String)> = Vec::new();
    for (name, value) in headers {
        let name = name.to_ascii_lowercase();
        let value = value.trim_matches([' ', '\t']);
        match request_headers
            .iter_mut()
            .find(|(existing, _)| *existing == name)
        {
            Some((_, existing)) => {
                existing.push_str(", ");
                existing.push_str(value);
            }
            None => request_headers.push((name, value.to_string())),
        }
    }

    if !request_headers.iter().any(|(name, _)| name == "accept") {
        set_header(&mut request_headers, "Accept", "application/json");
    }
    if !version.is_empty() {
        set_header(&mut request_headers, SYNC_SERVER_VERSION_HEADER, version);
    }
    if has_body {
        set_header(&mut request_headers, "Content-Type", "application/json");
    }
    if !token.is_empty() {
        set_header(&mut request_headers, "Authorization", token);
    }
    request_headers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn defaults_to_json_accept_without_version_or_token() {
        assert_eq!(
            create_sync_server_request_headers(&[], false, "", ""),
            headers(&[("accept", "application/json")])
        );
    }

    #[test]
    fn keeps_a_caller_accept_and_combines_duplicates() {
        let built = create_sync_server_request_headers(
            &headers(&[("Accept", "text/plain"), ("accept", "text/html")]),
            false,
            "",
            "",
        );
        assert_eq!(built, headers(&[("accept", "text/plain, text/html")]));
    }

    #[test]
    fn sets_version_content_type_and_authorization() {
        let built = create_sync_server_request_headers(
            &headers(&[("content-type", "text/plain")]),
            true,
            "Bearer token",
            "1.2.3",
        );
        assert_eq!(
            built,
            headers(&[
                ("content-type", "application/json"),
                ("accept", "application/json"),
                ("opentubex-client-version", "1.2.3"),
                ("authorization", "Bearer token"),
            ])
        );
    }

    #[test]
    fn no_body_keeps_a_caller_content_type() {
        let built = create_sync_server_request_headers(
            &headers(&[("Content-Type", " text/plain ")]),
            false,
            "",
            "",
        );
        assert_eq!(
            built,
            headers(&[
                ("content-type", "text/plain"),
                ("accept", "application/json"),
            ])
        );
    }
}
