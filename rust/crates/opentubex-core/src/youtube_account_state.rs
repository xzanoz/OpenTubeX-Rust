//! Port of `src/renderer/helpers/youtube-account-state.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source functions.
//!
//! The caller supplies what the source reads from its environment and
//! the store: the build-time `process.env.IS_NATIVE` boolean, and the
//! account fields as `Option`s, where `None` is a missing, `null`, or
//! non-string JavaScript value. The channel key contains the sign-in
//! token, so the caller keeps it in memory only, as the source warns.

/// Whether native HTTP and Electron can send the requests the YouTube
/// account needs, from the build-time `IS_NATIVE` flag.
pub fn supports_youtube_account(is_native: bool) -> bool {
    is_native
}

/// Whether a YouTube account is signed in: the platform supports it and
/// the stored credentials hold a refresh token string. An empty string
/// still counts, as in the source's `typeof` check.
pub fn is_signed_in_to_youtube(supports_account: bool, refresh_token: Option<&str>) -> bool {
    supports_account && refresh_token.is_some()
}

/// One channel profile of the YouTube account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YouTubeProfile {
    pub name: String,
    pub handle: Option<String>,
    pub thumbnail: Option<String>,
    pub page_id: Option<String>,
}

/// The channel the account uses on YouTube: the profile whose page ID
/// matches the account's, or the first profile when none matches. A
/// missing account arrives as no profiles and no page ID.
pub fn get_selected_youtube_profile<'a>(
    profiles: &'a [YouTubeProfile],
    page_id: Option<&str>,
) -> Option<&'a YouTubeProfile> {
    profiles
        .iter()
        .find(|profile| profile.page_id.as_deref() == page_id)
        .or_else(|| profiles.first())
}

/// Identifies the channel in use and the sign-in it belongs to. Signing
/// in again, even to the same account, changes it, so work started
/// before cannot reach the new sign-in. Keep it in memory, as it
/// contains the sign-in token.
pub fn get_youtube_channel_key(
    page_id: Option<&str>,
    refresh_token: Option<&str>,
) -> Option<String> {
    refresh_token.map(|token| format!("{}\n{token}", page_id.unwrap_or("")))
}

/// Identifies the channel in use and the sign-in it belongs to, without
/// the sign-in token, so data synced from it can keep it.
pub fn get_youtube_sync_key(sign_in_id: Option<&str>, page_id: Option<&str>) -> Option<String> {
    sign_in_id.map(|id| format!("{id}\n{}", page_id.unwrap_or("")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, page_id: Option<&str>) -> YouTubeProfile {
        YouTubeProfile {
            name: name.to_string(),
            handle: None,
            thumbnail: None,
            page_id: page_id.map(str::to_string),
        }
    }

    #[test]
    fn support_follows_the_native_flag() {
        assert!(supports_youtube_account(true));
        assert!(!supports_youtube_account(false));
    }

    #[test]
    fn signed_in_needs_support_and_a_token_string() {
        assert!(is_signed_in_to_youtube(true, Some("token")));
        assert!(is_signed_in_to_youtube(true, Some("")));
        assert!(!is_signed_in_to_youtube(true, None));
        assert!(!is_signed_in_to_youtube(false, Some("token")));
    }

    #[test]
    fn selected_profile_matches_the_page_id() {
        let profiles = vec![profile("Main", None), profile("Brand", Some("page-1"))];
        assert_eq!(
            get_selected_youtube_profile(&profiles, Some("page-1"))
                .map(|profile| profile.name.as_str()),
            Some("Brand")
        );
        assert_eq!(
            get_selected_youtube_profile(&profiles, None).map(|profile| profile.name.as_str()),
            Some("Main")
        );
    }

    #[test]
    fn selected_profile_falls_back_to_the_first() {
        let profiles = vec![
            profile("Main", Some("page-1")),
            profile("Brand", Some("page-2")),
        ];
        assert_eq!(
            get_selected_youtube_profile(&profiles, Some("gone"))
                .map(|profile| profile.name.as_str()),
            Some("Main")
        );
        assert_eq!(get_selected_youtube_profile(&[], None), None);
    }

    #[test]
    fn channel_key_joins_page_id_and_token() {
        assert_eq!(
            get_youtube_channel_key(Some("page-1"), Some("token")).as_deref(),
            Some("page-1\ntoken")
        );
        assert_eq!(
            get_youtube_channel_key(None, Some("token")).as_deref(),
            Some("\ntoken")
        );
        assert_eq!(get_youtube_channel_key(Some("page-1"), None), None);
    }

    #[test]
    fn sync_key_joins_sign_in_id_and_page_id() {
        assert_eq!(
            get_youtube_sync_key(Some("sign-in"), Some("page-1")).as_deref(),
            Some("sign-in\npage-1")
        );
        assert_eq!(
            get_youtube_sync_key(Some("sign-in"), None).as_deref(),
            Some("sign-in\n")
        );
        assert_eq!(get_youtube_sync_key(None, Some("page-1")), None);
    }
}
