//! Refresh-error box for followed platform channels and RSS
//! feeds: the web caller of
//! `opentubex_core::followed_feed_errors` (upstream
//! `followedFeedErrors.js` / `SubscriptionChannelErrors.vue`).
//!
//! The coordinator owns fetching, the followed lists, and
//! persistence. It keeps one [`RefreshErrorTracker`] per source,
//! records each refresh's failures into it, builds rows with the
//! core `platform_error_rows` / `rss_error_rows`, and mounts
//! [`RefreshErrorBox`]. Retry hands back only the keys that
//! failed (never unavailable channels, whose retry cannot help);
//! hiding a channel hands back its key so the coordinator saves
//! `showRefreshErrors: false` on that channel (see
//! [`hidden_show_refresh_errors_value`]) and the row stops
//! listing because the channel then reads
//! `show_refresh_errors: false`. Reasons and traces are
//! sanitized by the core before they render: no feed URL, token,
//! or authorization detail reaches the box or the copied details.

use leptos::prelude::*;
use opentubex_core::followed_feed_errors::{
    describe_error, platform_trace_source, retry_keys, rss_trace_source, show_refresh_errors_value,
    FeedErrorKind, FollowedFeedError, FollowedFeedErrors, RefreshErrorReason, RefreshErrorRow,
    BROWSER_CHECK_KEY, DOES_NOT_EXIST_KEY, RSS_BROWSER_CHECK_KEY, TIMED_OUT_REASON,
};
use opentubex_core::request_diagnostics::{sanitize_request_error_message, ErrorInfo};

use crate::i18n::{tr, tr_count, tr_format};

/// Rows shown before "Show all", as upstream's
/// `COLLAPSED_ROW_COUNT`.
pub const COLLAPSED_REFRESH_ERROR_ROWS: usize = 3;
/// Hard render cap even expanded, so hundreds of dead
/// subscriptions cannot bury the feed in DOM rows. The summary
/// still counts every failure.
pub const MAX_RENDERED_REFRESH_ERROR_ROWS: usize = 25;

/// Which followed list a box lists; picks the summary copy and
/// whether rows may be hidden (RSS feeds have no per-feed hide).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshErrorSource {
    Platforms,
    Rss,
}

impl RefreshErrorSource {
    fn summary(self, count: usize) -> String {
        match self {
            Self::Platforms => tr_count(
                "Subscriptions.Platforms.Refresh Errors",
                "1 channel could not be refreshed. | {count} channels could not be refreshed.",
                count as i64,
                &count.to_string(),
            ),
            Self::Rss => tr_count(
                "Subscriptions.RSS Feeds.Refresh Errors",
                "1 feed could not be refreshed. | {count} feeds could not be refreshed.",
                count as i64,
                &count.to_string(),
            ),
        }
    }
}

/// One source's recorded failures plus the dismissed state of
/// its box, over the core state. A new failing key reopens a
/// dismissed box; the same keys again do not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefreshErrorTracker {
    pub errors: FollowedFeedErrors,
}

impl RefreshErrorTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one refresh's failures. `only_keys: None` is a
    /// full refresh and replaces the recorded failures; a retry
    /// passes just the retried keys, keeps the other sources'
    /// errors, and returns `false` so the coordinator does not
    /// move the auto-refresh schedule for it. Failures of
    /// sources no longer followed are dropped either way.
    pub fn record_refresh(
        &mut self,
        only_keys: Option<&[&str]>,
        failed: Vec<(String, FollowedFeedError)>,
        still_followed: &[&str],
    ) -> bool {
        self.errors.merge_refresh(only_keys, failed, still_followed)
    }

    /// Drop errors of sources no longer followed.
    pub fn retain_followed(&mut self, followed: &[&str]) {
        self.errors.retain_keys(followed);
    }

    pub fn dismiss(&mut self) {
        self.errors.dismiss();
    }

    pub fn dismissed(&self) -> bool {
        self.errors.dismissed
    }
}

/// One platform channel's failure, keyed for
/// [`RefreshErrorTracker::record_refresh`]. The diagnostic is
/// sanitized here so a caller-built trace cannot carry a URL or
/// token into the copied details.
pub fn platform_refresh_failure(
    key: &str,
    channel_name: &str,
    kind: FeedErrorKind,
    message: &str,
    diagnostic: &str,
) -> (String, FollowedFeedError) {
    (
        key.to_owned(),
        FollowedFeedError::new(
            kind,
            ErrorInfo::message(message),
            &platform_trace_source(channel_name, key),
            &sanitize_request_error_message(&ErrorInfo::message(diagnostic)),
        ),
    )
}

/// One RSS feed's failure, keyed by feed URL. The trace names
/// only the feed's server, never the address, which can hold an
/// access token.
pub fn rss_refresh_failure(
    url: &str,
    title: &str,
    kind: FeedErrorKind,
    message: &str,
    diagnostic: &str,
) -> (String, FollowedFeedError) {
    (
        url.to_owned(),
        FollowedFeedError::new(
            kind,
            ErrorInfo::message(message),
            &rss_trace_source(title, &feed_server(url)),
            &sanitize_request_error_message(&ErrorInfo::message(diagnostic)),
        ),
    )
}

/// Host of a feed address, without userinfo or port; empty when
/// the address names none.
fn feed_server(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or("").to_owned()
}

/// The `showRefreshErrors` value to save when a channel's
/// errors are hidden (`Some(false)`), or shown again (`None`:
/// listing is the default and is not saved).
pub fn hidden_show_refresh_errors_value(shown: bool) -> Option<bool> {
    show_refresh_errors_value(shown)
}

/// Keys a retry loads again: the failed rows asked for, minus
/// unavailable channels, whose retry cannot help.
pub fn retryable_keys(rows: &[RefreshErrorRow]) -> Vec<String> {
    let retryable: Vec<RefreshErrorRow> = rows
        .iter()
        .filter(|row| !row.unavailable)
        .cloned()
        .collect();
    retry_keys(&retryable)
}

/// Rows the box renders: collapsed to
/// [`COLLAPSED_REFRESH_ERROR_ROWS`], expanded to at most
/// [`MAX_RENDERED_REFRESH_ERROR_ROWS`]. Returns the slice and
/// how many rows stay unrendered.
pub fn visible_refresh_error_rows(
    rows: &[RefreshErrorRow],
    expanded: bool,
) -> (&[RefreshErrorRow], usize) {
    let cap = if expanded {
        MAX_RENDERED_REFRESH_ERROR_ROWS
    } else {
        COLLAPSED_REFRESH_ERROR_ROWS
    };
    let shown = rows.len().min(cap);
    (&rows[..shown], rows.len() - shown)
}

/// The readable, sanitized reason a row shows.
pub fn refresh_error_reason_text(reason: &RefreshErrorReason) -> String {
    match reason {
        RefreshErrorReason::DoesNotExist => tr(DOES_NOT_EXIST_KEY, "This channel does not exist"),
        RefreshErrorReason::BrowserCheck { platform } => tr_format(
            BROWSER_CHECK_KEY,
            "{platform} requires a browser check",
            &[("platform", platform)],
        ),
        RefreshErrorReason::RssBrowserCheck => tr(
            RSS_BROWSER_CHECK_KEY,
            "This site requires a browser check, which OpenTubeX can't complete. \
             Try another address or RSSHub instance for this feed.",
        ),
        RefreshErrorReason::TimedOut => tr("Subscriptions.Refresh Timed Out", TIMED_OUT_REASON),
        // Already sanitized and capped by the core.
        RefreshErrorReason::Message(message) => message.clone(),
    }
}

/// Reason text for one recorded failure that is not a platform
/// channel row (the row builders classify those themselves).
pub fn failure_reason_text(error: &FollowedFeedError) -> String {
    refresh_error_reason_text(&describe_error(&error.error))
}

#[cfg(target_arch = "wasm32")]
fn copy_text(text: &str) {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::{JsCast, JsValue};
    let Some(window) = leptos::web_sys::window() else {
        return;
    };
    let window: JsValue = window.into();
    let Ok(navigator) = Reflect::get(&window, &JsValue::from_str("navigator")) else {
        return;
    };
    let Ok(clipboard) = Reflect::get(&navigator, &JsValue::from_str("clipboard")) else {
        return;
    };
    if let Ok(write) = Reflect::get(&clipboard, &JsValue::from_str("writeText")) {
        if let Ok(function) = write.dyn_into::<leptos::web_sys::js_sys::Function>() {
            let _ = function.call1(&clipboard, &JsValue::from_str(text));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn copy_text(_text: &str) {}

/// The refresh-error box. Stays mounted with an empty summary
/// when nothing failed, so screen readers announce failures
/// when they appear; renders nothing while `dismissed`.
///
/// `on_retry` receives only the keys to load again (one row's
/// key, or every retryable key for "Retry all"); the
/// coordinator reloads just those and records the outcome with
/// `record_refresh(Some(&keys), ..)`. `on_hide` receives a
/// channel key to persist as hidden. `on_dismiss` closes the
/// box until a new source fails.
#[component]
pub fn RefreshErrorBox(
    rows: Vec<RefreshErrorRow>,
    source: RefreshErrorSource,
    #[prop(default = false)] dismissed: bool,
    #[prop(default = false)] refreshing: bool,
    #[prop(default = None)] on_retry: Option<Callback<Vec<String>>>,
    #[prop(default = None)] on_hide: Option<Callback<String>>,
    #[prop(default = None)] on_dismiss: Option<Callback<()>>,
) -> impl IntoView {
    let (expanded, set_expanded) = signal(false);
    if dismissed {
        return view! { <div class="refreshErrors" hidden=true></div> }.into_any();
    }
    let total = rows.len();
    let retry_all_keys = retryable_keys(&rows);
    let details = rows
        .iter()
        .map(|row| row.trace.clone())
        .collect::<Vec<_>>()
        .join("\n");
    let rows = StoredValue::new(rows);
    view! {
        <div class="refreshErrors" class:hasErrors=(total > 0) tabindex="-1">
            <div class="refreshErrorsHeader">
                <p class="refreshErrorsSummary" role="status">
                    {(total > 0).then(|| source.summary(total))}
                </p>
                {(retry_all_keys.len() > 1 && on_retry.is_some()).then(|| {
                    let keys = retry_all_keys.clone();
                    view! {
                        <button
                            type="button"
                            class="refreshErrorsRetryAll"
                            disabled=refreshing
                            on:click=move |_| {
                                if let Some(on_retry) = on_retry {
                                    on_retry.run(keys.clone());
                                }
                            }
                        >
                            {tr("Subscriptions.Channel Errors.Retry All", "Retry all")}
                        </button>
                    }
                })}
                {(total > 0).then(|| view! {
                    <button
                        type="button"
                        class="refreshErrorsCopy"
                        title=tr("Subscriptions.Copy Error Details", "Copy technical details")
                        aria-label=tr(
                            "Subscriptions.Copy Error Details",
                            "Copy technical details",
                        )
                        on:click=move |_| copy_text(&details)
                    >
                        {tr("Subscriptions.Copy Error Details", "Copy technical details")}
                    </button>
                    <button
                        type="button"
                        class="refreshErrorsDismiss"
                        title=tr("Close", "Close")
                        aria-label=tr("Close", "Close")
                        on:click=move |_| {
                            if let Some(on_dismiss) = on_dismiss {
                                on_dismiss.run(());
                            }
                        }
                    >
                        {"×"}
                    </button>
                })}
            </div>
            {(total > 0).then(|| view! {
                <ul class="refreshErrorList">
                    {move || {
                        let rows = rows.get_value();
                        let (shown, _unrendered) =
                            visible_refresh_error_rows(&rows, expanded.get());
                        shown
                            .iter()
                            .enumerate()
                            .map(|(index, row)| {
                                let name_id = format!("refresh-error-name-{index}");
                                let retry_id = format!("refresh-error-retry-{index}");
                                let hide_id = format!("refresh-error-hide-{index}");
                                let key = row.id.clone();
                                let hide_key = row.id.clone();
                                let retry_name_id = name_id.clone();
                                view! {
                                    <li class="refreshError">
                                        {row.thumbnail.clone().map(|thumbnail| view! {
                                            <img
                                                class="refreshErrorThumb"
                                                src=thumbnail
                                                alt=""
                                                loading="lazy"
                                                referrerpolicy="no-referrer"
                                            />
                                        })}
                                        <span id=name_id.clone() class="refreshErrorName" dir="auto">
                                            {row.name.clone()}
                                        </span>
                                        <p class="refreshErrorReason">
                                            {refresh_error_reason_text(&row.reason)}
                                        </p>
                                        <div class="refreshErrorActions">
                                            {(!row.unavailable && on_retry.is_some()).then(|| view! {
                                                <button
                                                    type="button"
                                                    id=retry_id.clone()
                                                    class="refreshErrorAction"
                                                    aria-labelledby=format!(
                                                        "{retry_id} {retry_name_id}"
                                                    )
                                                    disabled=refreshing
                                                    on:click=move |_| {
                                                        if let Some(on_retry) = on_retry {
                                                            on_retry.run(vec![key.clone()]);
                                                        }
                                                    }
                                                >
                                                    {tr(
                                                        "User Playlists.SinglePlaylistView.Retry",
                                                        "Retry",
                                                    )}
                                                </button>
                                            })}
                                            {(source == RefreshErrorSource::Platforms
                                                && on_hide.is_some())
                                            .then(|| view! {
                                                <button
                                                    type="button"
                                                    id=hide_id.clone()
                                                    class="refreshErrorAction"
                                                    aria-labelledby=format!("{hide_id} {name_id}")
                                                    on:click=move |_| {
                                                        if let Some(on_hide) = on_hide {
                                                            on_hide.run(hide_key.clone());
                                                        }
                                                    }
                                                >
                                                    {tr(
                                                        "Subscriptions.Channel Errors.Hide Errors",
                                                        "Hide errors",
                                                    )}
                                                </button>
                                            })}
                                        </div>
                                    </li>
                                }
                            })
                            .collect_view()
                    }}
                </ul>
                {(total > COLLAPSED_REFRESH_ERROR_ROWS).then(|| view! {
                    <button
                        type="button"
                        class="refreshErrorsToggle"
                        aria-expanded=move || expanded.get().to_string()
                        on:click=move |_| set_expanded.update(|value| *value = !*value)
                    >
                        {move || if expanded.get() {
                            tr("Subscriptions.Channel Errors.Show Fewer", "Show fewer")
                        } else {
                            tr("Subscriptions.Channel Errors.Show All", "Show all")
                        }}
                    </button>
                })}
            })}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentubex_core::followed_feed_errors::{
        platform_error_rows, rss_error_rows, FollowedChannel, FollowedRssFeed,
    };

    fn row(id: &str, unavailable: bool) -> RefreshErrorRow {
        RefreshErrorRow {
            id: id.to_owned(),
            name: id.to_owned(),
            thumbnail: None,
            reason: RefreshErrorReason::Message("HTTP 500".to_owned()),
            trace: format!("{id}: HTTP 500"),
            unavailable,
            needs_check: false,
        }
    }

    #[test]
    fn render_cap_collapsed_and_expanded() {
        let rows: Vec<_> = (0..40).map(|i| row(&format!("k{i}"), false)).collect();
        let (shown, unrendered) = visible_refresh_error_rows(&rows, false);
        assert_eq!(shown.len(), COLLAPSED_REFRESH_ERROR_ROWS);
        assert_eq!(unrendered, 37);
        let (shown, unrendered) = visible_refresh_error_rows(&rows, true);
        assert_eq!(shown.len(), MAX_RENDERED_REFRESH_ERROR_ROWS);
        assert_eq!(unrendered, 15);
        let (shown, unrendered) = visible_refresh_error_rows(&rows[..2], true);
        assert_eq!((shown.len(), unrendered), (2, 0));
    }

    #[test]
    fn retry_only_failed_and_never_unavailable() {
        let rows = vec![
            row("gone", true),
            row("a", false),
            row("b", false),
            row("a", false),
        ];
        assert_eq!(retryable_keys(&rows), vec!["a", "b"]);
    }

    #[test]
    fn failures_are_sanitized_without_url_or_token() {
        let (_, failure) = rss_refresh_failure(
            "https://user:secret@feeds.example:8443/feed?token=secret123",
            "News",
            FeedErrorKind::Other,
            "GET https://feeds.example/feed?token=secret123 failed",
            "Authorization: Bearer abc123",
        );
        assert!(!failure.trace.contains("secret123"), "{}", failure.trace);
        assert!(!failure.trace.contains("abc123"), "{}", failure.trace);
        assert!(failure.trace.contains("feeds.example"), "{}", failure.trace);
        let reason = failure_reason_text(&failure);
        assert!(!reason.contains("secret123"), "{reason}");

        let (_, failure) = platform_refresh_failure(
            "twitch:a",
            "Alpha",
            FeedErrorKind::Other,
            "HTTP 500",
            "https://api.example/x?token=secret123",
        );
        assert!(!failure.trace.contains("secret123"), "{}", failure.trace);
        assert!(
            failure.trace.starts_with("Alpha (twitch:a):"),
            "{}",
            failure.trace
        );
    }

    #[test]
    fn tracker_retry_keeps_others_and_hide_value_persists() {
        let channels = vec![
            FollowedChannel {
                key: "twitch:a".to_owned(),
                name: "Alpha".to_owned(),
                avatar: String::new(),
                platform_name: "Twitch".to_owned(),
                show_refresh_errors: true,
            },
            FollowedChannel {
                key: "twitch:quiet".to_owned(),
                name: "Quiet".to_owned(),
                avatar: String::new(),
                platform_name: "Twitch".to_owned(),
                show_refresh_errors: false,
            },
        ];
        let mut tracker = RefreshErrorTracker::new();
        let full = tracker.record_refresh(
            None,
            vec![
                platform_refresh_failure("twitch:a", "Alpha", FeedErrorKind::Other, "500", "d"),
                platform_refresh_failure("twitch:quiet", "Quiet", FeedErrorKind::Other, "500", "d"),
            ],
            &["twitch:a", "twitch:quiet"],
        );
        assert!(full);
        // Hidden channel never becomes a row.
        let rows = platform_error_rows(&channels, &tracker.errors);
        assert_eq!(rows.len(), 1);
        assert_eq!(retryable_keys(&rows), vec!["twitch:a"]);
        // Retry of just that key: it loaded, quiet stays recorded,
        // and it does not count as a full refresh.
        let full = tracker.record_refresh(
            Some(&["twitch:a"]),
            Vec::new(),
            &["twitch:a", "twitch:quiet"],
        );
        assert!(!full);
        assert!(tracker.errors.contains("twitch:quiet"));
        assert_eq!(hidden_show_refresh_errors_value(false), Some(false));
        assert_eq!(hidden_show_refresh_errors_value(true), None);
    }

    #[test]
    fn rss_rows_and_server_extraction() {
        assert_eq!(
            feed_server("https://feeds.example/feed?token=x"),
            "feeds.example"
        );
        assert_eq!(
            feed_server("https://user@feeds.example:8443/f"),
            "feeds.example"
        );
        assert_eq!(feed_server("not a url"), "not a url");
        let feeds = vec![FollowedRssFeed {
            url: "https://feeds.example/feed?token=secret123".to_owned(),
            title: "News".to_owned(),
            avatar: String::new(),
        }];
        let mut tracker = RefreshErrorTracker::new();
        tracker.record_refresh(
            None,
            vec![rss_refresh_failure(
                &feeds[0].url,
                "News",
                FeedErrorKind::BrowserCheck,
                "check",
                "d",
            )],
            &[feeds[0].url.as_str()],
        );
        let rows = rss_error_rows(&feeds, &tracker.errors);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].needs_check);
        assert!(!rows[0].trace.contains("secret123"), "{}", rows[0].trace);
    }
}
