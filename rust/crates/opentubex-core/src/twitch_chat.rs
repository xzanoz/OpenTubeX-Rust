//! Port of `src/main/twitchChat.js` (with the `TWITCH_ID_PATTERN` of
//! `src/twitchUrls.js` and the `isTwitchAccessToken` check of
//! `src/twitchAccount.js` duplicated in miniature so this module stays
//! standalone; when wired into the crate it should reuse `twitch_urls.rs`
//! and the twitch account port).
//!
//! Caller boundary: Electron IPC, `net.fetch`, and the Twitch requests
//! themselves stay with the caller, passed in as closures. IPC arguments
//! are untyped in the JavaScript, so a non-string argument arrives here
//! as `None` (for the access token, the outer `None` is any value that is
//! neither a string nor `null`, and `Some(None)` is `null`). An invalid
//! argument answers `None` without calling the request, as the handlers
//! return `null`.

/// Whether a value is a Twitch numeric id: 1 to 20 ASCII digits.
pub fn is_twitch_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether a value looks like a Twitch access token, which main process
/// handlers check before sending it to Twitch: 20 to 64 ASCII letters or
/// digits.
pub fn is_twitch_access_token(token: &str) -> bool {
    (20..=64).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// Where in a chat replay to read from, as the IPC caller sent it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TwitchChatPosition<'a> {
    /// A pagination cursor.
    Cursor(&'a str),
    /// A position in seconds into the video.
    Seconds(f64),
    /// Anything else, which the handler rejects.
    Other,
}

fn is_valid_position(position: TwitchChatPosition<'_>) -> bool {
    match position {
        // The JavaScript compares the string length, which counts UTF-16
        // code units.
        TwitchChatPosition::Cursor(cursor) => cursor.encode_utf16().count() < 2048,
        TwitchChatPosition::Seconds(seconds) => {
            seconds.fract() == 0.0 && (0.0..=864_000.0).contains(&seconds)
        }
        TwitchChatPosition::Other => false,
    }
}

/// The sub-only VOD playlist for a video, or `None` for a bad video id.
pub fn handle_twitch_sub_only_vod<T>(
    video_id: Option<&str>,
    fetch: impl FnOnce(&str) -> T,
) -> Option<T> {
    let video_id = video_id.filter(|id| is_twitch_id(id))?;
    Some(fetch(video_id))
}

/// The live VOD for a channel login, or `None` for a non-string login.
/// Any string passes, even an empty one; the request decides from there.
pub fn handle_twitch_live_vod<T>(login: Option<&str>, fetch: impl FnOnce(&str) -> T) -> Option<T> {
    Some(fetch(login?))
}

/// The ad-free live playlist for a channel, or `None` unless the login
/// is a string, `allow_ads` is a boolean, and the access token is `null`
/// or looks like a Twitch access token.
pub fn handle_twitch_ad_free_live_playlist<T>(
    login: Option<&str>,
    allow_ads: Option<bool>,
    access_token: Option<Option<&str>>,
    fetch: impl FnOnce(&str, bool, Option<&str>) -> T,
) -> Option<T> {
    let login = login?;
    let allow_ads = allow_ads?;
    let access_token = match access_token {
        Some(None) => None,
        Some(Some(token)) if is_twitch_access_token(token) => Some(token),
        _ => return None,
    };
    Some(fetch(login, allow_ads, access_token))
}

/// A page of chat replay for a video, or `None` for a bad video id or a
/// position that is neither a short cursor string nor a whole number of
/// seconds within ten days.
pub fn handle_twitch_chat_replay_page<T>(
    video_id: Option<&str>,
    position: TwitchChatPosition<'_>,
    fetch: impl FnOnce(&str, TwitchChatPosition<'_>) -> T,
) -> Option<T> {
    let video_id = video_id.filter(|id| is_twitch_id(id))?;
    if !is_valid_position(position) {
        return None;
    }
    Some(fetch(video_id, position))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn twitch_ids_are_1_to_20_digits() {
        assert!(is_twitch_id("1"));
        assert!(is_twitch_id("12345678901234567890"));
        assert!(!is_twitch_id(""));
        assert!(!is_twitch_id("123456789012345678901"));
        assert!(!is_twitch_id("123a"));
        assert!(!is_twitch_id(" 123"));
    }

    #[test]
    fn access_tokens_are_20_to_64_alphanumerics() {
        assert!(is_twitch_access_token(&"a".repeat(20)));
        assert!(is_twitch_access_token(&"Z9".repeat(32)));
        assert!(!is_twitch_access_token(&"a".repeat(19)));
        assert!(!is_twitch_access_token(&"a".repeat(65)));
        assert!(!is_twitch_access_token(&format!("{}-", "a".repeat(19))));
    }

    #[test]
    fn sub_only_vod_needs_a_valid_id() {
        assert_eq!(
            handle_twitch_sub_only_vod(Some("123"), |id| id.to_string()),
            Some("123".to_string())
        );
        let called = Cell::new(false);
        let result = handle_twitch_sub_only_vod(Some("abc"), |_| {
            called.set(true);
        });
        assert_eq!(result, None);
        assert!(!called.get());
        assert_eq!(handle_twitch_sub_only_vod(None, |_| ()), None);
    }

    #[test]
    fn live_vod_needs_only_a_string_login() {
        assert_eq!(
            handle_twitch_live_vod(Some(""), |login| login.len()),
            Some(0)
        );
        assert_eq!(handle_twitch_live_vod(None, |_| ()), None);
    }

    #[test]
    fn ad_free_playlist_validates_every_argument() {
        let token = "a".repeat(30);
        assert_eq!(
            handle_twitch_ad_free_live_playlist(
                Some("chan"),
                Some(true),
                Some(Some(&token)),
                |login, allow_ads, token| (login.to_string(), allow_ads, token.map(str::to_string)),
            ),
            Some(("chan".to_string(), true, Some(token.clone())))
        );
        assert_eq!(
            handle_twitch_ad_free_live_playlist(
                Some("chan"),
                Some(false),
                Some(None),
                |_, _, token| { token.map(str::to_string) }
            ),
            Some(None)
        );
        // Non-string login, non-boolean allowAds, a token that is neither
        // null nor token-shaped, and a malformed token all answer null.
        assert_eq!(
            handle_twitch_ad_free_live_playlist(None, Some(true), Some(None), |_, _, _| ()),
            None
        );
        assert_eq!(
            handle_twitch_ad_free_live_playlist(Some("chan"), None, Some(None), |_, _, _| ()),
            None
        );
        assert_eq!(
            handle_twitch_ad_free_live_playlist(Some("chan"), Some(true), None, |_, _, _| ()),
            None
        );
        assert_eq!(
            handle_twitch_ad_free_live_playlist(
                Some("chan"),
                Some(true),
                Some(Some("short")),
                |_, _, _| ()
            ),
            None
        );
    }

    #[test]
    fn chat_replay_page_validates_id_and_position() {
        assert_eq!(
            handle_twitch_chat_replay_page(
                Some("123"),
                TwitchChatPosition::Cursor("next"),
                |id, position| (id.to_string(), format!("{position:?}")),
            ),
            Some(("123".to_string(), "Cursor(\"next\")".to_string()))
        );
        for seconds in [0.0, 3600.0, 864_000.0] {
            assert!(
                handle_twitch_chat_replay_page(
                    Some("123"),
                    TwitchChatPosition::Seconds(seconds),
                    |_, _| ()
                )
                .is_some(),
                "{seconds} should pass"
            );
        }
        let long_cursor = "a".repeat(2048);
        for position in [
            TwitchChatPosition::Cursor(&long_cursor),
            TwitchChatPosition::Seconds(-1.0),
            TwitchChatPosition::Seconds(864_001.0),
            TwitchChatPosition::Seconds(1.5),
            TwitchChatPosition::Seconds(f64::NAN),
            TwitchChatPosition::Other,
        ] {
            assert_eq!(
                handle_twitch_chat_replay_page(Some("123"), position, |_, _| ()),
                None,
                "{position:?} should be rejected"
            );
        }
        // A cursor of 2047 UTF-16 units passes; one more does not.
        let cursor = "a".repeat(2047);
        assert!(handle_twitch_chat_replay_page(
            Some("123"),
            TwitchChatPosition::Cursor(&cursor),
            |_, _| ()
        )
        .is_some());
        assert_eq!(
            handle_twitch_chat_replay_page(
                Some("abc"),
                TwitchChatPosition::Seconds(0.0),
                |_, _| ()
            ),
            None
        );
    }
}
