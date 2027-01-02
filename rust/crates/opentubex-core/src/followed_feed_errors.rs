//! Pure logic of upstream `followedFeedErrors.js`,
//! `followedFeedErrorRows.js`, and the refresh-error parts of
//! `platformFeed.js` / `rssFeeds.js` (commit `b51d989c7e`): which
//! followed platform channels and RSS feeds failed their last
//! refresh, why, and retrying or hiding just those.
//!
//! Caller boundary: fetching, browser checks, i18n rendering,
//! routes/links, toasts, and persistence stay with the caller.
//! Reasons are decisions plus locale keys; the one free-text reason
//! is sanitized here (URL details and tokens stripped, capped) by
//! [`crate::request_diagnostics::sanitize_request_error_message`].

use crate::request_diagnostics::{sanitize_request_error_message, ErrorInfo};

/// Locale key: the channel does not exist anymore.
pub const DOES_NOT_EXIST_KEY: &str = "Channel.This channel does not exist";
/// Locale key with a `{platform}` placeholder: pass a browser check.
pub const BROWSER_CHECK_KEY: &str = "Platforms.Browser Check";
/// Locale key: an RSS feed needs a browser check.
pub const RSS_BROWSER_CHECK_KEY: &str = "Subscriptions.RSS Feeds.Feed Requires Browser Check";
/// A canceled refresh records no errors, so an abort that was
/// recorded came from the request's time limit.
pub const TIMED_OUT_REASON: &str = "The request timed out";

/// Thrown when a platform answers that a followed channel doesn't
/// exist, such as after it was renamed or deleted
/// (`PlatformChannelNotFoundError` in `src/platforms/request.js`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformChannelNotFoundError {
    pub platform: String,
}

impl PlatformChannelNotFoundError {
    pub fn new(platform: &str) -> Self {
        Self {
            platform: platform.to_string(),
        }
    }

    pub fn name(&self) -> &'static str {
        "PlatformChannelNotFoundError"
    }

    pub fn message(&self) -> String {
        format!("{} returned no channel", self.platform)
    }
}

/// What kind of failure a refresh recorded, as the caller classified
/// the thrown error (`instanceof` checks upstream).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedErrorKind {
    /// `PlatformChannelNotFoundError`: retrying can't help.
    ChannelNotFound,
    /// `PlatformBrowserCheckError`: retrying first lets the user
    /// pass a browser check.
    BrowserCheck,
    /// Anything else; the message is described as-is, sanitized.
    Other,
}

/// One source's failure in its last refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedFeedError {
    pub kind: FeedErrorKind,
    /// The thrown error, for describing the reason.
    pub error: ErrorInfo,
    /// Technical details for bug reports: `"<source>: <diagnostic>"`.
    pub trace: String,
}

impl FollowedFeedError {
    /// `toFollowedFeedError`: the caller builds and formats the
    /// request diagnostic; the source names what failed.
    pub fn new(kind: FeedErrorKind, error: ErrorInfo, source: &str, diagnostic: &str) -> Self {
        Self {
            kind,
            error,
            trace: format!("{source}: {diagnostic}"),
        }
    }

    pub fn unavailable(&self) -> bool {
        self.kind == FeedErrorKind::ChannelNotFound
    }

    pub fn needs_check(&self) -> bool {
        self.kind == FeedErrorKind::BrowserCheck
    }
}

/// Trace source for a platform channel: `"<name> (<key>)"`.
pub fn platform_trace_source(name: &str, key: &str) -> String {
    format!("{name} ({key})")
}

/// Trace source for an RSS feed. Feed addresses can hold access
/// tokens, so only the server is named, never the full URL; a title
/// is sanitized like an error message before it is quoted.
pub fn rss_trace_source(title: &str, server: &str) -> String {
    if title.is_empty() {
        server.to_string()
    } else {
        format!(
            "{} ({server})",
            sanitize_request_error_message(&ErrorInfo::message(title))
        )
    }
}

/// The readable reason a row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshErrorReason {
    /// Locale key [`DOES_NOT_EXIST_KEY`]; the channel is unavailable.
    DoesNotExist,
    /// Locale key [`BROWSER_CHECK_KEY`] with this platform name.
    BrowserCheck { platform: String },
    /// Locale key [`RSS_BROWSER_CHECK_KEY`].
    RssBrowserCheck,
    /// [`TIMED_OUT_REASON`].
    TimedOut,
    /// The sanitized error message (no URL details or tokens).
    Message(String),
}

/// `describeError`: timeouts and recorded aborts read as a time
/// limit; everything else is the sanitized message.
pub fn describe_error(error: &ErrorInfo) -> RefreshErrorReason {
    match error.name.as_deref() {
        Some("TimeoutError" | "AbortError") => RefreshErrorReason::TimedOut,
        _ => RefreshErrorReason::Message(sanitize_request_error_message(error)),
    }
}

/// The failures of the last refresh, by key, and whether the user
/// closed the box that lists them. It stays closed until others
/// fail (`createFollowedFeedErrors`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FollowedFeedErrors {
    /// Insertion-ordered, like the upstream `Map`.
    pub errors: Vec<(String, FollowedFeedError)>,
    pub dismissed: bool,
}

impl FollowedFeedErrors {
    pub fn get(&self, key: &str) -> Option<&FollowedFeedError> {
        self.errors
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, error)| error)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Replace the failures; a key that was not failing before
    /// reopens a dismissed box, the same keys again do not.
    pub fn set(&mut self, next: Vec<(String, FollowedFeedError)>) {
        if next.iter().any(|(key, _)| !self.contains(key)) {
            self.dismissed = false;
        }
        self.errors = next;
    }

    pub fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Drop the errors of sources that are no longer followed (or
    /// were forgotten), keeping the rest and the dismissed state
    /// unless a new key appears, which dropping never causes.
    pub fn retain_keys(&mut self, followed: &[&str]) {
        let kept: Vec<_> = self
            .errors
            .iter()
            .filter(|(key, _)| followed.contains(&key.as_str()))
            .cloned()
            .collect();
        self.set(kept);
    }

    /// Merge one refresh's failures into the recorded errors.
    ///
    /// A full refresh (`only_keys: None`) replaces them. A retry of
    /// just `only_keys` keeps the other sources' errors, replaces
    /// the retried ones with their new outcome (absent when they
    /// loaded), and does not count as a refresh of the feed, so the
    /// caller must not move the auto-refresh schedule for it.
    /// Failures of sources no longer followed are dropped either
    /// way. Returns whether this counted as a full refresh.
    pub fn merge_refresh(
        &mut self,
        only_keys: Option<&[&str]>,
        failed: Vec<(String, FollowedFeedError)>,
        still_followed: &[&str],
    ) -> bool {
        let mut next: Vec<(String, FollowedFeedError)> = match only_keys {
            None => Vec::new(),
            Some(only) => self
                .errors
                .iter()
                .filter(|(key, _)| !only.contains(&key.as_str()))
                .cloned()
                .collect(),
        };
        next.extend(
            failed
                .into_iter()
                .filter(|(key, _)| still_followed.contains(&key.as_str())),
        );
        self.set(next);
        only_keys.is_none()
    }
}

/// Changes only when channels are followed or unfollowed, not with
/// their settings, so hiding a channel's errors (or any settings
/// edit) does not refresh the feed (`followedChannelsIdentity`).
pub fn followed_channels_identity(keys: &[&str]) -> String {
    keys.join("\n")
}

/// One row of the refresh-error box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshErrorRow {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub reason: RefreshErrorReason,
    pub trace: String,
    /// The channel does not exist anymore; a retry can't help.
    pub unavailable: bool,
    /// Retrying first lets the user pass a browser check.
    pub needs_check: bool,
}

/// Channels that do not exist anymore come first, as they need the
/// user's action; then by name (`sortErrorRows`).
pub fn sort_error_rows(rows: &mut [RefreshErrorRow]) {
    rows.sort_by(|a, b| {
        b.unavailable
            .cmp(&a.unavailable)
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// A followed platform channel, as the rows read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedChannel {
    /// `getPlatformChannelKey(channel)`.
    pub key: String,
    pub name: String,
    pub avatar: String,
    /// Display name of its platform, for the browser-check reason.
    pub platform_name: String,
    /// `showRefreshErrors !== false`: false once the user hid this
    /// channel's refresh errors.
    pub show_refresh_errors: bool,
}

/// The platform channels whose last refresh failed, except those
/// whose errors the user hid. Errors of channels no longer in
/// `channels` never become rows (`getPlatformErrorRows`).
pub fn platform_error_rows(
    channels: &[FollowedChannel],
    errors: &FollowedFeedErrors,
) -> Vec<RefreshErrorRow> {
    let mut rows: Vec<RefreshErrorRow> = channels
        .iter()
        .filter(|channel| channel.show_refresh_errors)
        .filter_map(|channel| {
            let failure = errors.get(&channel.key)?;
            let reason = if failure.unavailable() {
                RefreshErrorReason::DoesNotExist
            } else if failure.needs_check() {
                RefreshErrorReason::BrowserCheck {
                    platform: channel.platform_name.clone(),
                }
            } else {
                describe_error(&failure.error)
            };
            Some(RefreshErrorRow {
                id: channel.key.clone(),
                name: channel.name.clone(),
                thumbnail: (!channel.avatar.is_empty()).then(|| channel.avatar.clone()),
                reason,
                trace: failure.trace.clone(),
                unavailable: failure.unavailable(),
                needs_check: failure.needs_check(),
            })
        })
        .collect();
    sort_error_rows(&mut rows);
    rows
}

/// A followed RSS feed, as the rows read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedRssFeed {
    pub url: String,
    pub title: String,
    pub avatar: String,
}

/// The RSS feeds whose last refresh failed (`getRssErrorRows`).
/// RSS has no unavailable state and no per-feed hide.
pub fn rss_error_rows(
    feeds: &[FollowedRssFeed],
    errors: &FollowedFeedErrors,
) -> Vec<RefreshErrorRow> {
    let mut rows: Vec<RefreshErrorRow> = feeds
        .iter()
        .filter_map(|feed| {
            let failure = errors.get(&feed.url)?;
            let reason = if failure.needs_check() {
                RefreshErrorReason::RssBrowserCheck
            } else {
                describe_error(&failure.error)
            };
            Some(RefreshErrorRow {
                id: feed.url.clone(),
                name: if feed.title.is_empty() {
                    feed.url.clone()
                } else {
                    feed.title.clone()
                },
                thumbnail: (!feed.avatar.is_empty()).then(|| feed.avatar.clone()),
                reason,
                trace: failure.trace.clone(),
                unavailable: false,
                needs_check: failure.needs_check(),
            })
        })
        .collect();
    sort_error_rows(&mut rows);
    rows
}

/// The keys a retry of these rows loads again: the rows' ids,
/// deduplicated, in row order. Unavailable rows are the caller's
/// to exclude (they get no retry action); every key here failed
/// its last refresh by construction.
pub fn retry_keys(rows: &[RefreshErrorRow]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for row in rows {
        if !keys.contains(&row.id) {
            keys.push(row.id.clone());
        }
    }
    keys
}

/// After a browser check, a refresh that started meanwhile may
/// have loaded some retried channels; only keys still recorded as
/// failed are retried (`retryPlatformChannels`).
pub fn retry_keys_still_failed(keys: &[String], errors: &FollowedFeedErrors) -> Vec<String> {
    keys.iter()
        .filter(|key| errors.contains(key))
        .cloned()
        .collect()
}

/// The first retried row whose failure asked for a browser check,
/// so the caller can let the user pass it before retrying.
pub fn browser_check_retry_key<'a>(
    rows: &'a [RefreshErrorRow],
    errors: &FollowedFeedErrors,
) -> Option<&'a str> {
    rows.iter()
        .find(|row| errors.get(&row.id).is_some_and(|error| error.needs_check()))
        .map(|row| row.id.as_str())
}

/// RSS retry loads only the failed feeds again; the others keep
/// their cached items, so they are the refresh's `cachedUrls`
/// (`retryRssFeeds`). A retry never counts as a refresh of all
/// feeds, even when every feed failed.
pub fn rss_retry_cached_urls(feeds: &[FollowedRssFeed], retry_urls: &[String]) -> Vec<String> {
    feeds
        .iter()
        .map(|feed| feed.url.clone())
        .filter(|url| !retry_urls.contains(url))
        .collect()
}

/// Whether a refresh counts as refreshing every feed, moving the
/// last-refresh time and the auto-refresh schedule: only a full
/// refresh, never a retry of just the failed ones and never a
/// refresh that kept some feeds cached.
pub fn counts_as_full_refresh(only_keys: Option<&[&str]>, cached_count: usize) -> bool {
    only_keys.is_none() && cached_count == 0
}

/// The saved `showRefreshErrors` value for a channel: listing its
/// errors is the default and isn't saved, hiding saves `false`
/// (`updatePlatformChannelRefreshErrors`).
pub fn show_refresh_errors_value(shown: bool) -> Option<bool> {
    if shown {
        None
    } else {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(kind: FeedErrorKind, message: &str) -> FollowedFeedError {
        FollowedFeedError::new(kind, ErrorInfo::message(message), "src", "diag")
    }

    fn channel(key: &str, name: &str, show: bool) -> FollowedChannel {
        FollowedChannel {
            key: key.to_string(),
            name: name.to_string(),
            avatar: String::new(),
            platform_name: "Twitch".to_string(),
            show_refresh_errors: show,
        }
    }

    fn errors(pairs: Vec<(&str, FollowedFeedError)>) -> FollowedFeedErrors {
        FollowedFeedErrors {
            errors: pairs
                .into_iter()
                .map(|(key, error)| (key.to_string(), error))
                .collect(),
            dismissed: false,
        }
    }

    #[test]
    fn unavailable_first_then_name_and_hidden_and_unfollowed_dropped() {
        let channels = vec![
            channel("twitch:beta", "Beta", true),
            channel("twitch:gone", "Zulu", true),
            channel("twitch:alpha", "Alpha", true),
            channel("twitch:quiet", "Quiet", false),
        ];
        let failed = errors(vec![
            ("twitch:beta", failure(FeedErrorKind::Other, "HTTP 500")),
            (
                "twitch:gone",
                failure(FeedErrorKind::ChannelNotFound, "Twitch returned no channel"),
            ),
            (
                "twitch:alpha",
                failure(FeedErrorKind::BrowserCheck, "check"),
            ),
            ("twitch:quiet", failure(FeedErrorKind::Other, "HTTP 500")),
            (
                "twitch:unfollowed",
                failure(FeedErrorKind::Other, "HTTP 500"),
            ),
        ]);
        let rows = platform_error_rows(&channels, &failed);
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, vec!["Zulu", "Alpha", "Beta"]);
        assert!(rows[0].unavailable);
        assert_eq!(rows[0].reason, RefreshErrorReason::DoesNotExist);
        assert_eq!(
            rows[1].reason,
            RefreshErrorReason::BrowserCheck {
                platform: "Twitch".to_string()
            }
        );
        assert!(rows[1].needs_check);
        assert_eq!(
            rows[2].reason,
            RefreshErrorReason::Message("HTTP 500".to_string())
        );
        // Retry keys are exactly the failed, shown rows asked for.
        assert_eq!(retry_keys(&rows[1..]), vec!["twitch:alpha", "twitch:beta"]);
        assert_eq!(
            browser_check_retry_key(&rows, &failed),
            Some("twitch:alpha")
        );
    }

    #[test]
    fn rss_rows_name_fallback_and_browser_check() {
        let feeds = vec![
            FollowedRssFeed {
                url: "https://b.example/feed".to_string(),
                title: String::new(),
                avatar: String::new(),
            },
            FollowedRssFeed {
                url: "https://a.example/feed".to_string(),
                title: "Alpha News".to_string(),
                avatar: "a.png".to_string(),
            },
        ];
        let failed = errors(vec![
            (
                "https://b.example/feed",
                failure(FeedErrorKind::Other, "HTTP 404"),
            ),
            (
                "https://a.example/feed",
                failure(FeedErrorKind::BrowserCheck, "check"),
            ),
        ]);
        let rows = rss_error_rows(&feeds, &failed);
        assert_eq!(rows[0].name, "Alpha News");
        assert_eq!(rows[0].reason, RefreshErrorReason::RssBrowserCheck);
        assert_eq!(rows[0].thumbnail.as_deref(), Some("a.png"));
        assert_eq!(rows[1].name, "https://b.example/feed");
        assert!(!rows.iter().any(|row| row.unavailable));
        // Retry keeps the other feeds cached.
        assert_eq!(
            rss_retry_cached_urls(&feeds, &retry_keys(&rows[..1])),
            vec!["https://b.example/feed"]
        );
    }

    #[test]
    fn retry_merge_keeps_others_drops_unfollowed_and_schedule() {
        let mut state = errors(vec![
            ("a", failure(FeedErrorKind::Other, "500")),
            ("b", failure(FeedErrorKind::Other, "500")),
        ]);
        state.dismiss();
        // Retrying a: it loaded now (no new failure), b stays,
        // and a failure for unfollowed c is dropped.
        let full = state.merge_refresh(
            Some(&["a"]),
            vec![("c".to_string(), failure(FeedErrorKind::Other, "500"))],
            &["a", "b"],
        );
        assert!(!full);
        assert!(!counts_as_full_refresh(Some(&["a"]), 0));
        assert_eq!(state.errors.len(), 1);
        assert!(state.contains("b"));
        // No new key appeared, so the box stays dismissed.
        assert!(state.dismissed);
        // A full refresh replaces, and a new key reopens the box.
        let full = state.merge_refresh(
            None,
            vec![("d".to_string(), failure(FeedErrorKind::Other, "500"))],
            &["b", "d"],
        );
        assert!(full);
        assert!(counts_as_full_refresh(None, 0));
        assert!(!counts_as_full_refresh(None, 2));
        assert!(state.contains("d") && !state.contains("b"));
        assert!(!state.dismissed);
        // Keys still failed after a browser check.
        assert_eq!(
            retry_keys_still_failed(&["d".to_string(), "b".to_string()], &state),
            vec!["d"]
        );
        // Unfollowing drops its error.
        state.retain_keys(&["b"]);
        assert!(state.errors.is_empty());
    }

    #[test]
    fn reasons_are_sanitized_and_capped() {
        let mut info = ErrorInfo::message(
            "GET https://example.com/feed?token=secret123 failed, Authorization: Bearer abc",
        );
        assert_eq!(
            describe_error(&info),
            RefreshErrorReason::Message(sanitize_request_error_message(&info))
        );
        let RefreshErrorReason::Message(text) = describe_error(&info) else {
            panic!("expected a message reason");
        };
        assert!(!text.contains("secret123"), "{text}");
        assert!(!text.contains("Bearer abc"), "{text}");
        info.name = Some("AbortError".to_string());
        assert_eq!(describe_error(&info), RefreshErrorReason::TimedOut);
        info.name = Some("TimeoutError".to_string());
        assert_eq!(describe_error(&info), RefreshErrorReason::TimedOut);
        let long = ErrorInfo::message(&"x".repeat(2000));
        let RefreshErrorReason::Message(text) = describe_error(&long) else {
            panic!("expected a message reason");
        };
        assert_eq!(text.chars().count(), 500);
        // RSS trace source never carries the feed address or token.
        let source = rss_trace_source("News https://x.example/?token=secret123", "x.example");
        assert!(!source.contains("secret123"), "{source}");
        assert!(source.ends_with("(x.example)"), "{source}");
        assert_eq!(rss_trace_source("", "x.example"), "x.example");
    }

    #[test]
    fn not_found_hide_value_and_identity() {
        let gone = PlatformChannelNotFoundError::new("Kick");
        assert_eq!(gone.name(), "PlatformChannelNotFoundError");
        assert_eq!(gone.message(), "Kick returned no channel");
        assert_eq!(show_refresh_errors_value(true), None);
        assert_eq!(show_refresh_errors_value(false), Some(false));
        // Settings edits keep the identity; follow/unfollow changes it.
        assert_eq!(
            followed_channels_identity(&["twitch:a", "kick:b"]),
            "twitch:a\nkick:b"
        );
        assert_eq!(platform_trace_source("Name", "twitch:a"), "Name (twitch:a)");
    }
}
