//! Generic home/search screen for one external platform other
//! than Twitch, which keeps its own live/categories screen
//! ([`super::external::TwitchScreen`]).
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

/// One platform's home or search results: platform title, a
/// search box when the shell can search, and the card list with
/// its loading/error/empty states. Without `on_search` no search
/// box renders, rather than a box that does nothing; without
/// `on_retry` the error state shows no Retry button. A custom
/// `empty_text` replaces the shared empty line only once the
/// load has settled with no cards.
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
) -> impl IntoView {
    let heading = external_home_heading(&platform, &title);
    let body = external_home_body(&status, cards.len());
    let busy = (status == FeedStatus::Loading).to_string();
    let (input, set_input) = signal(query);
    let placeholder = tr_format(
        "Platforms.Search Placeholder",
        "Search {platform}",
        &[("platform", platform_name(&platform))],
    );
    let custom_empty = (body == ExternalHomeBody::Empty && !empty_text.trim().is_empty())
        .then(|| empty_text.trim().to_owned());
    // `ExternalCardList`'s optional `on_retry` prop takes the
    // callback itself, so it is only passed when one was given.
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
    view! {
        <section class="externalHomePage" aria-busy=busy data-state=body.as_str()>
            <h2>{heading}</h2>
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
                    <button type="submit">{tr("Search", "Search")}</button>
                </form>
            })}
            {list}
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
}
