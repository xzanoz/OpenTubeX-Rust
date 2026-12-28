//! Generic home/search screen for one external platform.
//! Twitch keeps its own live/categories screen
//! ([`super::external::TwitchScreen`]), but nothing here assumes
//! a platform: the load-more props below work the same for a
//! Twitch list (cursor page, disabled while loading, retry after
//! a failed page) as for every other platform's.
//!
//! Same caller boundary as the other external screens: this
//! component never fetches and needs no account. The shell hands
//! it the platform, the cards it loaded (home browse results, or
//! search results once a query was submitted), the load status,
//! and the callbacks; submitting the search box only reports the
//! normalized query through `on_search`, and Retry only reports
//! through `on_retry`. Loading, error, and empty rendering stay
//! with [`ExternalCardList`], so the status speaks the same way
//! here as on the channel, playlist, and category screens.

use leptos::prelude::*;

use crate::i18n::{tr, tr_format};
use crate::screens::external::{platform_name, ExternalCard, ExternalCardList};
use crate::screens::home::FeedStatus;

/// Longest search query the box accepts, as on the Twitch screen.
pub const EXTERNAL_HOME_QUERY_MAX: usize = 200;

/// Platforms whose anonymous home list is their trending list, so
/// the "Platform lain" menu lands on trending with no account:
/// SoundCloud's top chart and PeerTube's `-trending` sort are
/// trending by name; Rumble's shell plan loads its front page,
/// which is its trending surface but is labelled as the front
/// page below rather than claimed as a verified trending feed.
pub const EXTERNAL_HOME_TRENDING_PLATFORMS: &[&str] = &["soundcloud", "peertube", "rumble"];

/// What the loaded cards are: a submitted search, one of the
/// trending homes above, or another platform's plain home list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalHomeMode {
    Trending,
    Search,
    Home,
}

impl ExternalHomeMode {
    /// Stable name for the section's `data-mode` attribute.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trending => "trending",
            Self::Search => "search",
            Self::Home => "home",
        }
    }
}

/// The mode for a platform and the submitted query (not the text
/// being typed): any real query is a search, a blank one is the
/// trending home on [`EXTERNAL_HOME_TRENDING_PLATFORMS`] and a
/// plain home list elsewhere.
pub fn external_home_mode(platform: &str, query: &str) -> ExternalHomeMode {
    if !query.trim().is_empty() {
        ExternalHomeMode::Search
    } else if EXTERNAL_HOME_TRENDING_PLATFORMS.contains(&platform) {
        ExternalHomeMode::Trending
    } else {
        ExternalHomeMode::Home
    }
}

/// Line under the heading naming what is shown and that no
/// account is needed, for the trending homes only; search and
/// plain home lists name themselves through the box and heading.
pub fn external_home_mode_label(platform: &str, mode: ExternalHomeMode) -> Option<String> {
    match mode {
        ExternalHomeMode::Trending if platform == "rumble" => Some(tr(
            "Platforms.Rumble Front Page No Account",
            "Rumble front page. No account needed.",
        )),
        ExternalHomeMode::Trending => Some(tr_format(
            "Platforms.Trending No Account",
            "Trending on {platform}. No account needed.",
            &[("platform", platform_name(platform))],
        )),
        ExternalHomeMode::Search | ExternalHomeMode::Home => None,
    }
}

/// The settled-empty line: the shell's `empty_text` when it gave
/// one, else a sentence naming what came back empty, so a
/// trending load with no cards never reads as a platform with
/// nothing on it and a search names its query.
pub fn external_home_empty_text(platform: &str, query: &str, empty_text: &str) -> String {
    let empty_text = empty_text.trim();
    if !empty_text.is_empty() {
        return empty_text.to_owned();
    }
    match external_home_mode(platform, query) {
        ExternalHomeMode::Trending if platform == "rumble" => tr(
            "Platforms.Rumble Front Page Empty",
            "No Rumble front-page videos came back.",
        ),
        ExternalHomeMode::Trending => tr_format(
            "Platforms.Trending Empty",
            "No trending {platform} items came back.",
            &[("platform", platform_name(platform))],
        ),
        ExternalHomeMode::Search => tr_format(
            "Platforms.Search Empty",
            "No {platform} results for \"{query}\".",
            &[
                ("platform", platform_name(platform)),
                ("query", query.trim()),
            ],
        ),
        ExternalHomeMode::Home => tr_format(
            "Platforms.Home Empty",
            "No {platform} items came back.",
            &[("platform", platform_name(platform))],
        ),
    }
}

/// Which body the screen shows under the search box. Cards
/// already loaded stay visible under a loading or error status,
/// so they win over it; with nothing loaded the status alone
/// speaks, and only a settled load may claim the list is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalHomeBody {
    Loading,
    Error,
    Empty,
    Cards,
}

impl ExternalHomeBody {
    /// Stable name for the section's `data-state` attribute.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Error => "error",
            Self::Empty => "empty",
            Self::Cards => "cards",
        }
    }
}

pub fn external_home_body(status: &FeedStatus, card_count: usize) -> ExternalHomeBody {
    if card_count > 0 {
        return ExternalHomeBody::Cards;
    }
    match status {
        FeedStatus::Loading => ExternalHomeBody::Loading,
        FeedStatus::Error(_) => ExternalHomeBody::Error,
        FeedStatus::Ready => ExternalHomeBody::Empty,
    }
}

/// The query a submit reports: trimmed, capped at
/// [`EXTERNAL_HOME_QUERY_MAX`] characters, and `None` when
/// nothing is left, so an empty box never starts a search.
pub fn external_home_query(input: &str) -> Option<String> {
    let query: String = input.trim().chars().take(EXTERNAL_HOME_QUERY_MAX).collect();
    (!query.is_empty()).then_some(query)
}

/// Heading for the screen: the shell's title (a search heading,
/// say) when it gave one, else the platform's display name.
pub fn external_home_heading(platform: &str, title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        platform_name(platform).to_owned()
    } else {
        title.to_owned()
    }
}

/// Whether the Load more button renders under the list: only
/// when the shell can load another page, cards are already
/// shown, and either another page exists or the last page load
/// failed, so there is never a dead button, never a pager under
/// an empty, loading, or error body, and a failed page load
/// always keeps its retry even if the shell dropped `has_more`
/// while recording the error.
pub fn external_home_load_more_visible(
    has_more: bool,
    has_load_error: bool,
    has_callback: bool,
    card_count: usize,
) -> bool {
    (has_more || has_load_error) && has_callback && card_count > 0
}

/// The Load more button's label: Loading while a page (or the
/// list itself) is loading and the button is disabled, Retry
/// after a failed page load so the same button plainly retries
/// it, and Load more otherwise.
pub fn external_home_load_more_label(loading: bool, load_error: &str) -> String {
    if loading {
        tr("Global.Loading", "Loading…")
    } else if !load_error.trim().is_empty() {
        tr("User Playlists.SinglePlaylistView.Retry", "Retry")
    } else {
        tr("Theme Discovery.Load More", "Load more")
    }
}

/// One platform's home or search results: platform title, a
/// search box when the shell can search, and the card list with
/// its loading/error/empty states. A blank query on SoundCloud,
/// PeerTube, or Rumble is that platform's trending home, named
/// as such under the heading with the no-account rule. Without
/// `on_search` no search box renders, rather than a box that
/// does nothing; without `on_retry` the error state shows no
/// Retry button. A custom `empty_text` replaces the mode's own
/// empty line only once the load has settled with no cards.
/// With `has_more` and `on_load_more`, a Load more button under
/// the cards reports through the callback and disables while
/// `loading_more` (or while the list itself reloads); a
/// `load_error` from that page load shows above the button with
/// the loaded cards kept, and the button becomes its Retry.
#[component]
pub fn ExternalHomeScreen(
    platform: String,
    #[prop(default = String::new())] title: String,
    // Query the box starts with, e.g. the submitted search.
    #[prop(default = String::new())] query: String,
    #[prop(default = Vec::new())] cards: Vec<ExternalCard>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    #[prop(default = String::new())] empty_text: String,
    #[prop(default = false)] has_more: bool,
    #[prop(default = false)] loading_more: bool,
    #[prop(default = String::new())] load_error: String,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
) -> impl IntoView {
    let heading = external_home_heading(&platform, &title);
    let mode = external_home_mode(&platform, &query);
    let mode_label = external_home_mode_label(&platform, mode);
    let card_count = cards.len();
    let body = external_home_body(&status, card_count);
    // A page load in flight is busy too, and it disables Load
    // more just like a list reload does, so neither can be
    // clicked into a second fetch.
    let loading = loading_more || status == FeedStatus::Loading;
    let busy = loading.to_string();
    // Only a settled load with no cards may claim empty; while
    // loading or after an error the card list's status speaks.
    let custom_empty = (body == ExternalHomeBody::Empty)
        .then(|| external_home_empty_text(&platform, &query, &empty_text));
    let (input, set_input) = signal(query);
    let placeholder = tr_format(
        "Platforms.Search Placeholder",
        "Search {platform}",
        &[("platform", platform_name(&platform))],
    );
    // `ExternalCardList`'s optional `on_retry` prop takes the
    // callback itself, so it is only passed when one was given.
    let platform_attr = platform.clone();
    let list = match (custom_empty, on_retry) {
        (Some(empty), _) => view! {
            <p class="externalEmpty" role="status">{empty}</p>
        }
        .into_any(),
        (None, Some(retry)) => view! {
            <ExternalCardList
                cards=cards
                status=status
                on_retry=retry
                platform=platform
            />
        }
        .into_any(),
        (None, None) => view! {
            <ExternalCardList cards=cards status=status platform=platform />
        }
        .into_any(),
    };
    let load_error = load_error.trim().to_owned();
    let load_more = if external_home_load_more_visible(
        has_more,
        !load_error.is_empty(),
        on_load_more.is_some(),
        card_count,
    ) {
        on_load_more
    } else {
        None
    }
    .map(|load_more| {
        let label = external_home_load_more_label(loading, &load_error);
        view! {
            {(!load_error.is_empty()).then(|| view! {
                <p class="externalLoadMoreError" role="alert">{load_error}</p>
            })}
            <button
                type="button"
                class="externalLoadMore"
                disabled=loading
                aria-busy=loading.then_some("true")
                on:click=move |_| load_more.run(())
            >
                <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                    <path d="M3.5 6 8 10.5 12.5 6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                {label}
            </button>
        }
    });
    view! {
        <section
            class="externalHomePage"
            aria-busy=busy
            data-platform=platform_attr
            data-state=body.as_str()
            data-mode=mode.as_str()
        >
            <h2>{heading}</h2>
            {mode_label.map(|label| view! {
                <p class="externalHomeMode">{label}</p>
            })}
            {on_search.map(|search| view! {
                <form
                    class="externalHomeSearch"
                    on:submit=move |event: leptos::ev::SubmitEvent| {
                        event.prevent_default();
                        if let Some(query) = external_home_query(&input.get()) {
                            search.run(query);
                        }
                    }
                >
                    <input
                        type="search"
                        maxlength=EXTERNAL_HOME_QUERY_MAX.to_string()
                        placeholder=placeholder.clone()
                        aria-label=placeholder.clone()
                        prop:value=move || input.get()
                        on:input=move |event| set_input.set(event_target_value(&event))
                    />
                    <button type="submit">
                        <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                            <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.6" />
                            <path d="M10.5 10.5 14 14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
                        </svg>
                        {tr("Search", "Search")}
                    </button>
                </form>
            })}
            {list}
            {load_more}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_keeps_loaded_cards_under_loading_and_error() {
        assert_eq!(
            external_home_body(&FeedStatus::Loading, 3),
            ExternalHomeBody::Cards
        );
        assert_eq!(
            external_home_body(&FeedStatus::Error("down".to_owned()), 1),
            ExternalHomeBody::Cards
        );
        assert_eq!(
            external_home_body(&FeedStatus::Ready, 2),
            ExternalHomeBody::Cards
        );
    }

    #[test]
    fn body_without_cards_follows_the_status() {
        assert_eq!(
            external_home_body(&FeedStatus::Loading, 0),
            ExternalHomeBody::Loading
        );
        assert_eq!(
            external_home_body(&FeedStatus::Error(String::new()), 0),
            ExternalHomeBody::Error
        );
        assert_eq!(
            external_home_body(&FeedStatus::Ready, 0),
            ExternalHomeBody::Empty
        );
        assert_eq!(ExternalHomeBody::Empty.as_str(), "empty");
    }

    #[test]
    fn query_trims_caps_and_rejects_blank() {
        assert_eq!(
            external_home_query("  lofi beats  "),
            Some("lofi beats".to_owned())
        );
        assert_eq!(external_home_query("   "), None);
        assert_eq!(external_home_query(""), None);
        let long = "a".repeat(EXTERNAL_HOME_QUERY_MAX + 50);
        assert_eq!(
            external_home_query(&long).map(|query| query.chars().count()),
            Some(EXTERNAL_HOME_QUERY_MAX)
        );
    }

    #[test]
    fn blank_query_is_trending_only_on_the_trending_platforms() {
        for platform in ["soundcloud", "peertube", "rumble"] {
            assert_eq!(
                external_home_mode(platform, ""),
                ExternalHomeMode::Trending,
                "{platform}"
            );
            assert_eq!(
                external_home_mode(platform, "  "),
                ExternalHomeMode::Trending,
                "{platform}"
            );
            // A submitted query is a search even there.
            assert_eq!(
                external_home_mode(platform, "lofi"),
                ExternalHomeMode::Search,
                "{platform}"
            );
        }
        assert_eq!(external_home_mode("odysee", ""), ExternalHomeMode::Home);
        assert_eq!(external_home_mode("newtube", ""), ExternalHomeMode::Home);
        assert_eq!(ExternalHomeMode::Trending.as_str(), "trending");
    }

    #[test]
    fn trending_label_names_the_list_and_the_no_account_rule() {
        assert_eq!(
            external_home_mode_label("soundcloud", ExternalHomeMode::Trending).as_deref(),
            Some("Trending on SoundCloud. No account needed.")
        );
        assert_eq!(
            external_home_mode_label("peertube", ExternalHomeMode::Trending).as_deref(),
            Some("Trending on PeerTube. No account needed.")
        );
        // Rumble's plan loads its front page, so the label says
        // that instead of claiming a verified trending feed.
        assert_eq!(
            external_home_mode_label("rumble", ExternalHomeMode::Trending).as_deref(),
            Some("Rumble front page. No account needed.")
        );
        assert_eq!(
            external_home_mode_label("soundcloud", ExternalHomeMode::Search),
            None
        );
        assert_eq!(
            external_home_mode_label("odysee", ExternalHomeMode::Home),
            None
        );
    }

    #[test]
    fn empty_text_names_what_came_back_empty() {
        assert_eq!(
            external_home_empty_text("soundcloud", "", ""),
            "No trending SoundCloud items came back."
        );
        assert_eq!(
            external_home_empty_text("peertube", "", ""),
            "No trending PeerTube items came back."
        );
        assert_eq!(
            external_home_empty_text("rumble", "", ""),
            "No Rumble front-page videos came back."
        );
        assert_eq!(
            external_home_empty_text("rumble", "  cats ", ""),
            "No Rumble results for \"cats\"."
        );
        assert_eq!(
            external_home_empty_text("odysee", "", ""),
            "No Odysee items came back."
        );
        // The shell's own line still wins.
        assert_eq!(
            external_home_empty_text("soundcloud", "", "  Nothing charting. "),
            "Nothing charting."
        );
    }

    #[test]
    fn heading_prefers_title_then_platform_name() {
        assert_eq!(
            external_home_heading("soundcloud", "  Search results  "),
            "Search results"
        );
        assert_eq!(external_home_heading("soundcloud", ""), "SoundCloud");
        assert_eq!(external_home_heading("mediaccc", "  "), "media.ccc.de");
        // Unknown platforms still name themselves.
        assert_eq!(external_home_heading("newtube", ""), "newtube");
    }

    #[test]
    fn load_more_needs_another_page_a_callback_and_cards() {
        assert!(external_home_load_more_visible(true, false, true, 1));
        assert!(external_home_load_more_visible(true, false, true, 24));
        // A failed page load keeps its retry button even when
        // the shell no longer reports another page.
        assert!(external_home_load_more_visible(false, true, true, 24));
        // No next page and no error, no callback, or nothing
        // loaded yet: no button, so none of them can render a
        // dead one.
        assert!(!external_home_load_more_visible(false, false, true, 24));
        assert!(!external_home_load_more_visible(true, false, false, 24));
        assert!(!external_home_load_more_visible(false, true, false, 24));
        assert!(!external_home_load_more_visible(true, false, true, 0));
        assert!(!external_home_load_more_visible(false, true, true, 0));
        assert!(!external_home_load_more_visible(false, false, false, 0));
    }

    #[test]
    fn load_more_label_is_loading_then_retry_then_load_more() {
        assert_eq!(external_home_load_more_label(true, ""), "Loading…");
        // Loading wins over a stale error: the button is
        // disabled, so it must not invite a retry click.
        assert_eq!(external_home_load_more_label(true, "down"), "Loading…");
        assert_eq!(external_home_load_more_label(false, "down"), "Retry");
        assert_eq!(external_home_load_more_label(false, ""), "Load more");
        assert_eq!(external_home_load_more_label(false, "  "), "Load more");
    }

    #[test]
    fn twitch_is_a_plain_home_list_here() {
        // Twitch reusing this screen gets no trending claim and
        // names itself in the heading and the empty line, like
        // any other non-trending platform.
        assert_eq!(external_home_mode("twitch", ""), ExternalHomeMode::Home);
        assert_eq!(
            external_home_mode("twitch", "valorant"),
            ExternalHomeMode::Search
        );
        assert_eq!(external_home_heading("twitch", ""), "Twitch");
        assert_eq!(
            external_home_empty_text("twitch", "", ""),
            "No Twitch items came back."
        );
    }
}
