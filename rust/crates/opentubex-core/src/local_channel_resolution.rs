//! Channel ID resolution decisions, ported from `getLocalChannelId`,
//! `getLocalChannel`, and `isLocalChannelRemovedError` in
//! `src/renderer/helpers/api/local.js`. The post-ID path match of
//! `getLocalPostIdOfVideoId` is already ported in
//! `local_playback_decisions`.
//!
//! Caller boundary: creating the Innertube session and calling
//! `resolveURL` / `getChannel` stay with the caller (the youtubei.js
//! bridge), which feeds each resolved endpoint's fields in and performs
//! the next resolution this module's loop implies. `post_channel_id` is
//! `getPostPageChannelId(payload.params)` precomputed by the caller;
//! the original only reads it for a post-detail endpoint. A missing or
//! non-string field is `None`. There is no direct JavaScript unit test
//! for these helpers, so the tests follow the branches of the source.

/// How many times the original resolves a URL: the first answer plus
/// one redirect, so a redirect loop cannot spin forever.
pub const MAX_RESOLVE_ATTEMPTS: usize = 2;

/// One `resolveURL` answer, reduced to the fields the loop reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResolvedEndpoint<'a> {
    /// `metadata.page_type`, such as `WEB_PAGE_TYPE_CHANNEL`.
    pub page_type: Option<&'a str>,
    /// `payload.browseId`.
    pub browse_id: Option<&'a str>,
    /// `payload.url`, the redirect target of an unknown page.
    pub url: Option<&'a str>,
    /// The channel that owns the post, for a post-detail endpoint.
    pub post_channel_id: Option<&'a str>,
}

/// The channel ID a sequence of resolutions settles on, or `None` when
/// neither attempt names one. The caller resolves again after a
/// redirect (an unknown page pointing at another youtube.com address,
/// such as a handle resolving to a legacy channel name) and also after
/// any other answer, exactly as the original loop does; only the first
/// [`MAX_RESOLVE_ATTEMPTS`] answers are read.
pub fn channel_id_from_resolutions<'a>(endpoints: &[ResolvedEndpoint<'a>]) -> Option<&'a str> {
    for endpoint in endpoints.iter().take(MAX_RESOLVE_ATTEMPTS) {
        if endpoint.page_type == Some("WEB_PAGE_TYPE_CHANNEL") {
            return endpoint.browse_id;
        }
        if endpoint.page_type == Some("WEB_PAGE_TYPE_UNKNOWN")
            && endpoint
                .url
                .is_some_and(|url| url.starts_with("https://www.youtube.com/"))
        {
            continue;
        }
        if endpoint.browse_id == Some("FEpost_detail") {
            return endpoint.post_channel_id;
        }
    }
    None
}

/// Whether a failed resolution throws instead of reading as an address
/// without a channel: an aborted request always throws, and a
/// recoverable network error throws only when the caller asked for it
/// (`throwOnRequestFailure`), since YouTube answers addresses without
/// channels with HTTP errors. `recoverable` is
/// `isRecoverableNetworkError(error)` from `networkRecovery.js`,
/// ported in `network_recovery`.
pub fn channel_id_error_rethrows(
    aborted: bool,
    throw_on_request_failure: bool,
    recoverable: bool,
) -> bool {
    aborted || (throw_on_request_failure && recoverable)
}

/// What a failed `getChannel` becomes: a channel error (YouTube
/// reporting the channel deleted or terminated) becomes the alert
/// result carrying its message, anything else is rethrown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelFailure<'a> {
    /// `{ alert: message }`, the channel termination reason.
    Alert(&'a str),
    /// The error propagates to the caller.
    Rethrow,
}

/// Classify a `getLocalChannel` failure. `is_channel_error` is
/// `error instanceof Utils.ChannelError`, which is also the whole of
/// `isLocalChannelRemovedError`.
pub fn classify_channel_failure(is_channel_error: bool, message: &str) -> ChannelFailure<'_> {
    if is_channel_error {
        ChannelFailure::Alert(message)
    } else {
        ChannelFailure::Rethrow
    }
}

/// Whether YouTube reports the channel as deleted or terminated.
pub fn is_local_channel_removed_error(is_channel_error: bool) -> bool {
    is_channel_error
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint<'a>(
        page_type: Option<&'a str>,
        browse_id: Option<&'a str>,
        url: Option<&'a str>,
    ) -> ResolvedEndpoint<'a> {
        ResolvedEndpoint {
            page_type,
            browse_id,
            url,
            post_channel_id: None,
        }
    }

    #[test]
    fn channel_page_answers_on_the_first_attempt() {
        let endpoints = [endpoint(Some("WEB_PAGE_TYPE_CHANNEL"), Some("UC123"), None)];
        assert_eq!(channel_id_from_resolutions(&endpoints), Some("UC123"));
        assert_eq!(channel_id_from_resolutions(&[]), None);
    }

    #[test]
    fn redirect_is_followed_once() {
        let redirect = endpoint(
            Some("WEB_PAGE_TYPE_UNKNOWN"),
            None,
            Some("https://www.youtube.com/Wanderbots"),
        );
        let channel = endpoint(Some("WEB_PAGE_TYPE_CHANNEL"), Some("UC9"), None);
        assert_eq!(
            channel_id_from_resolutions(&[redirect, channel]),
            Some("UC9")
        );
        // A second redirect exhausts the loop.
        assert_eq!(channel_id_from_resolutions(&[redirect, redirect]), None);
        // A third answer is never read, even a channel.
        assert_eq!(
            channel_id_from_resolutions(&[redirect, redirect, channel]),
            None
        );
    }

    #[test]
    fn post_detail_answers_with_the_post_owner() {
        let post = ResolvedEndpoint {
            page_type: Some("WEB_PAGE_TYPE_UNKNOWN"),
            browse_id: Some("FEpost_detail"),
            url: Some("https://www.youtube.com/post/abc"),
            post_channel_id: Some("UCpost"),
        };
        // The unknown-page redirect wins over the post branch, as in
        // the original else-if chain, so this needs the second answer.
        let post_without_redirect = ResolvedEndpoint { url: None, ..post };
        assert_eq!(
            channel_id_from_resolutions(&[post_without_redirect]),
            Some("UCpost")
        );
        assert_eq!(channel_id_from_resolutions(&[post]), None);
    }

    #[test]
    fn other_answers_resolve_again_then_give_up() {
        let watch = endpoint(Some("WEB_PAGE_TYPE_WATCH"), Some("FEwatch"), None);
        let channel = endpoint(Some("WEB_PAGE_TYPE_CHANNEL"), Some("UC1"), None);
        assert_eq!(channel_id_from_resolutions(&[watch, channel]), Some("UC1"));
        assert_eq!(channel_id_from_resolutions(&[watch, watch]), None);
        // An unknown page redirecting off youtube.com is not followed
        // as a redirect, but the loop still resolves once more.
        let offsite = endpoint(
            Some("WEB_PAGE_TYPE_UNKNOWN"),
            None,
            Some("https://example.com/@handle"),
        );
        assert_eq!(
            channel_id_from_resolutions(&[offsite, channel]),
            Some("UC1")
        );
        assert_eq!(channel_id_from_resolutions(&[offsite]), None);
    }

    #[test]
    fn resolution_errors_rethrow_only_when_asked_or_aborted() {
        assert!(channel_id_error_rethrows(true, false, false));
        assert!(channel_id_error_rethrows(false, true, true));
        assert!(!channel_id_error_rethrows(false, true, false));
        assert!(!channel_id_error_rethrows(false, false, true));
        assert!(!channel_id_error_rethrows(false, false, false));
    }

    #[test]
    fn channel_errors_become_the_alert() {
        assert_eq!(
            classify_channel_failure(true, "This channel was terminated"),
            ChannelFailure::Alert("This channel was terminated")
        );
        assert_eq!(
            classify_channel_failure(false, "boom"),
            ChannelFailure::Rethrow
        );
        assert!(is_local_channel_removed_error(true));
        assert!(!is_local_channel_removed_error(false));
    }
}
