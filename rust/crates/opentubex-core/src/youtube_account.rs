//! Port of `src/renderer/helpers/api/youtube-account.js`.
//!
//! Pure account rules: endpoint and client constants, token expiry and
//! refresh decisions, sign-in polling outcomes, and request shaping.
//! Fetching, the store, youtubei.js sessions, and toasts stay with the
//! caller. No credential values live here.

pub const TOKEN_URL: &str = "https://www.youtube.com/o/oauth2/token";
pub const REVOKE_URL: &str = "https://www.youtube.com/o/oauth2/revoke";
pub const TV_PAGE_URL: &str = "https://www.youtube.com/tv";
/// YouTube's TV activation page lets the user pick a brand account's
/// channel too, and it can fill in the code.
pub const ACTIVATION_URL: &str = "https://www.youtube.com/tv/activate";
pub const SHORT_ACTIVATION_URL: &str = "https://yt.be/activate";
/// Refresh a minute early, so a token cannot expire on its way.
pub const TOKEN_EXPIRY_MARGIN_MS: i64 = 60_000;
pub const DEFAULT_TOKEN_LIFETIME_SECONDS: f64 = 3600.0;
pub const DEVICE_GRANT_TYPE: &str = "http://oauth.net/grant_type/device/1.0";
pub const SLOW_DOWN_EXTRA_MS: i64 = 5_000;
/// Any video works; the dialog only marks the playlists that already have it.
pub const ADD_TO_PLAYLIST_VIDEO_ID: &str = "jNQXAC9IVRw";
pub const PAGE_ID_HEADER: &str = "X-Goog-PageId";

/// The signed-in TV player only answers playable to a Samsung TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIdentity {
    pub client_name: &'static str,
    pub client_version: &'static str,
    pub device_make: Option<&'static str>,
    pub device_model: Option<&'static str>,
    pub os_name: Option<&'static str>,
    pub os_version: Option<&'static str>,
}

pub const TIZEN_CLIENT: ClientIdentity = ClientIdentity {
    client_name: "TVHTML5",
    client_version: "5.20260707",
    device_make: Some("Samsung"),
    device_model: Some("SmartTV"),
    os_name: Some("Tizen"),
    os_version: Some("2.4.0"),
};

/// The TV client may not create or delete playlists, but the TV's embedded
/// player may, with the same sign-in.
pub const PLAYLIST_WRITE_CLIENT: ClientIdentity = ClientIdentity {
    client_name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
    client_version: "2.0",
    device_make: None,
    device_model: None,
    os_name: None,
    os_version: None,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInErrorReason {
    Denied,
    Expired,
}

pub fn sign_in_error_message(reason: SignInErrorReason) -> &'static str {
    match reason {
        SignInErrorReason::Denied => "YouTube sign-in denied",
        SignInErrorReason::Expired => "YouTube sign-in expired",
    }
}

/// How an account fetch treats a URL: the TV page gets the TV user agent,
/// InnerTube requests get the chosen user agent and page ID, and anything
/// else goes out plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountFetchKind {
    TvPage,
    Innertube,
    Plain,
}

pub fn account_fetch_kind(url: &str) -> AccountFetchKind {
    if url == TV_PAGE_URL {
        AccountFetchKind::TvPage
    } else if url.starts_with("https://www.youtube.com/youtubei/") {
        AccountFetchKind::Innertube
    } else {
        AccountFetchKind::Plain
    }
}

/// The token lifetime in milliseconds; a missing or non-positive
/// `expires_in` counts as an hour.
pub fn expiry_offset_ms(expires_in_seconds: Option<f64>) -> f64 {
    let seconds = match expires_in_seconds {
        Some(seconds) if seconds > 0.0 => seconds,
        _ => DEFAULT_TOKEN_LIFETIME_SECONDS,
    };
    seconds * 1000.0
}

/// A token is reused only while it outlives the refresh margin.
pub fn token_still_valid(expiry_ms: i64, now_ms: i64) -> bool {
    expiry_ms - TOKEN_EXPIRY_MARGIN_MS > now_ms
}

/// The activation page with the code filled in; the caller percent-encodes
/// the code as the source does.
pub fn sign_in_url(encoded_user_code: &str) -> String {
    format!("{ACTIVATION_URL}?user_code={encoded_user_code}")
}

/// The first polling interval, at least a second.
pub fn initial_poll_interval_ms(interval_seconds: f64) -> f64 {
    interval_seconds.max(1.0) * 1000.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollOutcome {
    KeepPolling,
    SlowDown,
    Denied,
    Expired,
    Failed,
    Approved,
}

/// One device-code poll response. Approval needs an ok response with a
/// refresh token; the caller reads the tokens themselves.
pub fn poll_outcome(error: Option<&str>, ok: bool, has_refresh_token: bool) -> PollOutcome {
    match error {
        Some("authorization_pending") => PollOutcome::KeepPolling,
        Some("slow_down") => PollOutcome::SlowDown,
        Some("access_denied") => PollOutcome::Denied,
        Some("expired_token") => PollOutcome::Expired,
        _ if ok && has_refresh_token => PollOutcome::Approved,
        _ => PollOutcome::Failed,
    }
}

/// The user removed the app from their Google account or changed the
/// password: the sign-in is dropped instead of retried.
pub fn refresh_is_invalid_grant(error: Option<&str>, status: u16) -> bool {
    error == Some("invalid_grant") || status == 401
}

/// A refresh counts only with an ok response and an access token.
pub fn refresh_succeeded(ok: bool, has_access_token: bool) -> bool {
    ok && has_access_token
}

/// A channel ID from a resolved handle must look like one.
pub fn resolved_channel_id(browse_id: Option<&str>) -> Option<&str> {
    browse_id.filter(|id| id.starts_with("UC"))
}

/// The profile a sign-in lands on: the selected one, else the first.
pub fn selected_profile_index(page_ids: &[Option<&str>], selected_page_id: Option<&str>) -> usize {
    page_ids
        .iter()
        .position(|page_id| *page_id == selected_page_id)
        .unwrap_or(0)
}

/// After refreshing profiles, the channel in use is kept when it is still
/// there and falls back to the account's own channel otherwise.
pub fn kept_page_id<'a>(
    profile_page_ids: &[Option<&'a str>],
    current_page_id: Option<&'a str>,
) -> Option<&'a str> {
    if profile_page_ids.contains(&current_page_id) {
        current_page_id
    } else {
        profile_page_ids.first().copied().flatten()
    }
}

/// The revoke request URL; the caller percent-encodes the token.
pub fn revoke_url(encoded_refresh_token: &str) -> String {
    format!("{REVOKE_URL}?token={encoded_refresh_token}")
}

/// `removelike` also removes dislikes; there is no `removedislike`.
pub fn rating_endpoint(rating: &str) -> &'static str {
    match rating {
        "LIKE" => "/like/like",
        "DISLIKE" => "/like/dislike",
        _ => "/like/removelike",
    }
}

pub fn playlist_browse_id(playlist_id: &str) -> String {
    format!("VL{playlist_id}")
}

/// A created playlist counts only with a non-empty ID back.
pub fn created_playlist_id(playlist_id: Option<&str>) -> Option<&str> {
    playlist_id.filter(|id| !id.is_empty())
}

/// Playlist edits and comment edits succeed on `STATUS_SUCCEEDED`.
pub fn status_succeeded(status: Option<&str>) -> bool {
    status == Some("STATUS_SUCCEEDED")
}

/// Search continues by continuation, else starts from the query, with
/// filter params only when given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchRequest<'a> {
    Continuation(&'a str),
    Query {
        query: &'a str,
        params: Option<&'a str>,
    },
}

pub fn search_request<'a>(
    query: &'a str,
    params: &'a str,
    continuation: Option<&'a str>,
) -> SearchRequest<'a> {
    match continuation {
        Some(continuation) => SearchRequest::Continuation(continuation),
        None => SearchRequest::Query {
            query,
            params: (!params.is_empty()).then_some(params),
        },
    }
}

/// Comment endpoints: replies and top-level comments differ for posting
/// and editing alike.
pub fn comment_endpoint(reply: bool, editing: bool) -> &'static str {
    match (editing, reply) {
        (false, false) => "/comment/create_comment",
        (false, true) => "/comment/create_comment_reply",
        (true, false) => "/comment/update_comment",
        (true, true) => "/comment/update_comment_reply",
    }
}

pub fn watch_history_pause_endpoint(paused: bool) -> &'static str {
    if paused {
        "/history/pause_watch_history"
    } else {
        "/history/resume_watch_history"
    }
}

/// The tracking ping goes to the main host, not the stats host.
pub fn watch_history_ping_url(tracking_url: &str) -> String {
    tracking_url.replace("https://s.youtube.com/", "https://www.youtube.com/")
}

pub const CPN_ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The client playback nonce: each random byte's low six bits pick a
/// character.
pub fn cpn_from_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| CPN_ALPHABET.as_bytes()[(byte & 63) as usize] as char)
        .collect()
}

/// The fixed tracking parameters, with the Tizen client identity.
pub fn watch_history_ping_params(cpn: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ver", "2".to_string()),
        ("c", TIZEN_CLIENT.client_name.to_string()),
        ("cver", TIZEN_CLIENT.client_version.to_string()),
        ("cpn", cpn.to_string()),
        ("fmt", "251".to_string()),
        ("rtn", "0".to_string()),
        ("rt", "0".to_string()),
    ]
}

/// A page of playlists stops the walk when it adds none, as further pages
/// can repeat the first.
pub fn playlist_page_continues(
    has_continuation: bool,
    known_before: usize,
    known_after: usize,
) -> bool {
    has_continuation && known_after > known_before
}

/// A repeated history continuation would only lead to itself again.
pub fn history_page_continues(continuation: Option<&str>, already_read: &[&str]) -> bool {
    match continuation {
        Some(token) => !already_read.contains(&token),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_kinds_and_clients() {
        assert_eq!(account_fetch_kind(TV_PAGE_URL), AccountFetchKind::TvPage);
        assert_eq!(
            account_fetch_kind("https://www.youtube.com/youtubei/v1/browse"),
            AccountFetchKind::Innertube
        );
        assert_eq!(
            account_fetch_kind("https://example.test/x"),
            AccountFetchKind::Plain
        );
        assert_eq!(TIZEN_CLIENT.device_make, Some("Samsung"));
        assert_eq!(PLAYLIST_WRITE_CLIENT.client_version, "2.0");
        assert_eq!(
            sign_in_error_message(SignInErrorReason::Denied),
            "YouTube sign-in denied"
        );
    }

    #[test]
    fn token_timing() {
        assert_eq!(expiry_offset_ms(Some(60.0)), 60_000.0);
        assert_eq!(expiry_offset_ms(None), 3_600_000.0);
        assert_eq!(expiry_offset_ms(Some(0.0)), 3_600_000.0);
        assert!(token_still_valid(1_000_000, 900_000));
        assert!(!token_still_valid(1_000_000, 940_000));
        assert_eq!(
            sign_in_url("AB%20CD"),
            "https://www.youtube.com/tv/activate?user_code=AB%20CD"
        );
        assert_eq!(initial_poll_interval_ms(0.2), 1000.0);
        assert_eq!(initial_poll_interval_ms(5.0), 5000.0);
    }

    #[test]
    fn polling_and_refresh_outcomes() {
        assert_eq!(
            poll_outcome(Some("authorization_pending"), false, false),
            PollOutcome::KeepPolling
        );
        assert_eq!(
            poll_outcome(Some("slow_down"), false, false),
            PollOutcome::SlowDown
        );
        assert_eq!(
            poll_outcome(Some("access_denied"), false, false),
            PollOutcome::Denied
        );
        assert_eq!(poll_outcome(None, true, true), PollOutcome::Approved);
        assert_eq!(poll_outcome(None, true, false), PollOutcome::Failed);
        assert!(refresh_is_invalid_grant(Some("invalid_grant"), 400));
        assert!(refresh_is_invalid_grant(None, 401));
        assert!(!refresh_is_invalid_grant(Some("other"), 500));
        assert!(refresh_succeeded(true, true));
        assert!(!refresh_succeeded(true, false));
    }

    #[test]
    fn profiles_and_endpoints() {
        assert_eq!(resolved_channel_id(Some("UCabc")), Some("UCabc"));
        assert_eq!(resolved_channel_id(Some("PLabc")), None);
        assert_eq!(selected_profile_index(&[None, Some("p1")], Some("p1")), 1);
        assert_eq!(selected_profile_index(&[None], Some("gone")), 0);
        assert_eq!(kept_page_id(&[None, Some("p1")], Some("p1")), Some("p1"));
        assert_eq!(kept_page_id(&[None, Some("p2")], Some("p1")), None);
        assert_eq!(
            revoke_url("tok"),
            "https://www.youtube.com/o/oauth2/revoke?token=tok"
        );
        assert_eq!(rating_endpoint("LIKE"), "/like/like");
        assert_eq!(rating_endpoint("INDIFFERENT"), "/like/removelike");
        assert_eq!(playlist_browse_id("PLx"), "VLPLx");
        assert_eq!(created_playlist_id(Some("")), None);
        assert!(status_succeeded(Some("STATUS_SUCCEEDED")));
        assert!(!status_succeeded(None));
    }

    #[test]
    fn requests_and_tracking() {
        assert_eq!(
            search_request("q", "", None),
            SearchRequest::Query {
                query: "q",
                params: None
            }
        );
        assert_eq!(
            search_request("q", "p", Some("tok")),
            SearchRequest::Continuation("tok")
        );
        assert_eq!(
            comment_endpoint(true, false),
            "/comment/create_comment_reply"
        );
        assert_eq!(comment_endpoint(false, true), "/comment/update_comment");
        assert_eq!(
            watch_history_pause_endpoint(false),
            "/history/resume_watch_history"
        );
        assert_eq!(
            watch_history_ping_url("https://s.youtube.com/api/stats/watchtime"),
            "https://www.youtube.com/api/stats/watchtime"
        );
        assert_eq!(cpn_from_bytes(&[0, 63, 64, 255]), "A_A_");
        let params = watch_history_ping_params("cpn");
        assert_eq!(params[1].1, "TVHTML5");
        assert_eq!(params.len(), 7);
        assert!(playlist_page_continues(true, 2, 3));
        assert!(!playlist_page_continues(true, 3, 3));
        assert!(history_page_continues(Some("b"), &["a"]));
        assert!(!history_page_continues(Some("a"), &["a"]));
        assert!(!history_page_continues(None, &[]));
    }
}
