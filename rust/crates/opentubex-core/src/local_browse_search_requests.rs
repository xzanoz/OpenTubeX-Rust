//! The browse and search request decisions of
//! `src/renderer/helpers/api/local.js`: `getLocalTrending`,
//! `getLocalShowSeason`, `getLocalCachedFeedContinuation`,
//! `getLocalPlaylistContinuation`, `getLocalSearchSuggestions`,
//! `getLocalSearchResults`, and `getLocalSearchContinuation`.
//!
//! Caller boundary: creating the Innertube session, executing
//! the requests, converting search filters, disabling spell
//! correction in the encoded parameters, and parsing answers
//! stay with the caller. This module holds which request each
//! entry point makes, which errors are expected, and how the
//! search request's encoded parameters are captured for an
//! explicit yt-dlp retry. `SEARCH_CHAR_LIMIT` comes from
//! `src/constants.js`.

/// The suggestions endpoint rejects queries longer than this, in
/// UTF-16 code units as JavaScript counts string length:
/// `SEARCH_CHAR_LIMIT`.
pub const SEARCH_CHAR_LIMIT: usize = 100;

/// The parameters of YouTube's `/show/` links, which list a show
/// playlist's seasons and show its first one: `SHOW_PAGE_PARAMS`.
pub const SHOW_PAGE_PARAMS: &str = "kgYCQAE=";

/// A trending tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrendingTab {
    Music,
    Gaming,
    Sports,
    Podcasts,
}

/// `getLocalTrending`'s tab switch; anything else is its
/// `Unknown trending tab` error.
pub fn trending_tab(tab: &str) -> Result<TrendingTab, &'static str> {
    match tab {
        "music" => Ok(TrendingTab::Music),
        "gaming" => Ok(TrendingTab::Gaming),
        "sports" => Ok(TrendingTab::Sports),
        "podcasts" => Ok(TrendingTab::Podcasts),
        _ => Err("Unknown trending tab"),
    }
}

/// The `/browse` arguments of a trending tab. The music tab
/// first browses the charts, whose answer names the chart
/// playlist to load; the others browse their destination
/// directly and parse the feed's videos. Every tab's session
/// carries the requested location, though the charts ignore it
/// and use the requester's IP unless a country is selected,
/// which is what `selected_values` does; unsupported countries
/// return the global charts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrendingBrowse {
    MusicCharts {
        browse_id: &'static str,
        selected_values: Vec<String>,
        client: &'static str,
        parse: bool,
    },
    Destination {
        browse_id: &'static str,
        params: &'static str,
    },
}

pub fn trending_browse(tab: TrendingTab, location: &str) -> TrendingBrowse {
    match tab {
        TrendingTab::Music => TrendingBrowse::MusicCharts {
            browse_id: "FEmusic_charts",
            selected_values: vec![location.to_string()],
            client: "YTMUSIC",
            parse: true,
        },
        TrendingTab::Gaming => TrendingBrowse::Destination {
            browse_id: "UCOpNcN46UbXVtpKMrmU4Abg",
            params: "Egh0cmVuZGluZ7gBAJIDAPIGBAoCMgA",
        },
        TrendingTab::Sports => TrendingBrowse::Destination {
            browse_id: "UCEgdi0XIXXZ-qJOFPf4JSKw",
            params: "EglzcG9ydHN0YWK4AQCSAwDyBgQKAjIA",
        },
        TrendingTab::Podcasts => TrendingBrowse::Destination {
            browse_id: "FEpodcasts_destination",
            params: "qgcCCAM%3D",
        },
    }
}

/// The music chart playlist to load, or the source's
/// `No music chart found` error when the charts answer named
/// none, an empty ID included.
pub fn music_chart_playlist_id(playlist_id: Option<&str>) -> Result<&str, &'static str> {
    match playlist_id.filter(|id| !id.is_empty()) {
        Some(id) => Ok(id),
        None => Err("No music chart found"),
    }
}

/// The `/browse` arguments of `getLocalShowSeason`: the playlist
/// ID always gains the `VL` prefix, even when it already has it,
/// and the season parameters default only when not given, so an
/// empty string is passed through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowSeasonBrowse {
    pub browse_id: String,
    pub params: String,
}

pub fn show_season_browse(playlist_id: &str, params: Option<&str>) -> ShowSeasonBrowse {
    ShowSeasonBrowse {
        browse_id: format!("VL{playlist_id}"),
        params: params.unwrap_or(SHOW_PAGE_PARAMS).to_string(),
    }
}

/// Which feed a cached continuation rebuilds. The source tests
/// only for `playlist`; every other type, `search` included,
/// rebuilds a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CachedFeedKind {
    Playlist,
    Search,
}

pub fn cached_feed_kind(feed_type: &str) -> CachedFeedKind {
    if feed_type == "playlist" {
        CachedFeedKind::Playlist
    } else {
        CachedFeedKind::Search
    }
}

/// `getLocalCachedFeedContinuation`'s answer check: a missing
/// page is its `Could not get continuation data` error. The
/// request itself replays the serialized payload with `parse`
/// forced on, in the session context the continuation carried.
pub fn cached_feed_page_present(page_present: bool) -> Result<(), &'static str> {
    if page_present {
        Ok(())
    } else {
        Err("Could not get continuation data")
    }
}

/// Whether a playlist continuation error is one of the expected
/// end-of-playlist answers, which `getLocalPlaylistContinuation`
/// turns into no further page instead of failing. The match is
/// a substring test on the error message, as in the source.
pub fn is_expected_playlist_continuation_error(message: &str) -> bool {
    message.contains("Got empty continuation response.")
        || message.contains("There are no continuations.")
        || message.contains("Continuation not found.")
}

/// Whether `getLocalSearchSuggestions` asks the endpoint at all:
/// a query longer than [`SEARCH_CHAR_LIMIT`] UTF-16 code units
/// gets an empty answer without a request.
pub fn search_suggestions_requested(query: &str) -> bool {
    query.encode_utf16().count() <= SEARCH_CHAR_LIMIT
}

/// The encoded search parameters captured while a search runs,
/// for an explicit yt-dlp retry with the same filters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchParamsCapture {
    search_params: String,
}

impl SearchParamsCapture {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn search_params(&self) -> &str {
        &self.search_params
    }

    /// Observe one request the search session makes, as the
    /// source's fetch wrapper does. Only the search endpoint's
    /// requests count, by pathname. Their body's `params` are
    /// captured, with a missing or null one captured as empty,
    /// which continuation requests, carrying no params, do to
    /// the capture. When spell correction is off and params are
    /// present and non-empty, the caller rewrites them through
    /// `disable_spell_correction`; the rewritten form is both
    /// what the request sends, returned here, and what is
    /// captured, as the source captures after rewriting.
    pub fn observe_request(
        &mut self,
        pathname: &str,
        body_params: Option<&str>,
        spell_correction: bool,
        disable_spell_correction: impl FnOnce(&str) -> String,
    ) -> Option<String> {
        if pathname != "/youtubei/v1/search" {
            return None;
        }
        let mut params = body_params.map(str::to_string);
        let mut rewritten = None;
        if !spell_correction {
            if let Some(present) = params.as_deref().filter(|params| !params.is_empty()) {
                let disabled = disable_spell_correction(present);
                params = Some(disabled.clone());
                rewritten = Some(disabled);
            }
        }
        self.search_params = params.unwrap_or_default();
        rewritten
    }
}

/// What `getLocalSearchContinuation` returns for a loaded page:
/// a missing page, which the continuation loader reports as
/// null, is an empty result with no further continuation; a
/// present page is handled in the language of the first page,
/// which a cached continuation keeps in its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchContinuationOutcome {
    Empty,
    HandlePage,
}

pub fn search_continuation_outcome(page_present: bool) -> SearchContinuationOutcome {
    if page_present {
        SearchContinuationOutcome::HandlePage
    } else {
        SearchContinuationOutcome::Empty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trending_tabs_and_their_browse_arguments() {
        assert_eq!(trending_tab("music"), Ok(TrendingTab::Music));
        assert_eq!(trending_tab("gaming"), Ok(TrendingTab::Gaming));
        assert_eq!(trending_tab("sports"), Ok(TrendingTab::Sports));
        assert_eq!(trending_tab("podcasts"), Ok(TrendingTab::Podcasts));
        assert_eq!(trending_tab("news"), Err("Unknown trending tab"));
        assert_eq!(trending_tab("Music"), Err("Unknown trending tab"));

        assert_eq!(
            trending_browse(TrendingTab::Music, "MY"),
            TrendingBrowse::MusicCharts {
                browse_id: "FEmusic_charts",
                selected_values: vec!["MY".to_string()],
                client: "YTMUSIC",
                parse: true,
            }
        );
        assert_eq!(
            trending_browse(TrendingTab::Gaming, "MY"),
            TrendingBrowse::Destination {
                browse_id: "UCOpNcN46UbXVtpKMrmU4Abg",
                params: "Egh0cmVuZGluZ7gBAJIDAPIGBAoCMgA",
            }
        );
        assert_eq!(
            trending_browse(TrendingTab::Podcasts, "US"),
            TrendingBrowse::Destination {
                browse_id: "FEpodcasts_destination",
                params: "qgcCCAM%3D",
            }
        );
    }

    #[test]
    fn a_missing_music_chart_is_an_error() {
        assert_eq!(music_chart_playlist_id(Some("PL123")), Ok("PL123"));
        assert_eq!(
            music_chart_playlist_id(Some("")),
            Err("No music chart found")
        );
        assert_eq!(music_chart_playlist_id(None), Err("No music chart found"));
    }

    #[test]
    fn show_season_browse_prefixes_and_defaults() {
        assert_eq!(
            show_season_browse("PL123", None),
            ShowSeasonBrowse {
                browse_id: "VLPL123".to_string(),
                params: SHOW_PAGE_PARAMS.to_string(),
            }
        );
        // The prefix is unconditional, and empty params stay.
        assert_eq!(
            show_season_browse("VLPL123", Some("")).browse_id,
            "VLVLPL123"
        );
        assert_eq!(show_season_browse("PL123", Some("")).params, "");
    }

    #[test]
    fn cached_continuations_rebuild_playlist_or_search() {
        assert_eq!(cached_feed_kind("playlist"), CachedFeedKind::Playlist);
        assert_eq!(cached_feed_kind("search"), CachedFeedKind::Search);
        assert_eq!(cached_feed_kind("anything"), CachedFeedKind::Search);
        assert_eq!(cached_feed_page_present(true), Ok(()));
        assert_eq!(
            cached_feed_page_present(false),
            Err("Could not get continuation data")
        );
    }

    #[test]
    fn expected_playlist_continuation_errors_end_the_playlist() {
        for message in [
            "Got empty continuation response.",
            "Error: There are no continuations.",
            "Continuation not found.",
        ] {
            assert!(
                is_expected_playlist_continuation_error(message),
                "{message}"
            );
        }
        assert!(!is_expected_playlist_continuation_error("HTTP 403"));
        assert!(!is_expected_playlist_continuation_error(""));
    }

    #[test]
    fn overlong_queries_get_no_suggestions() {
        assert!(search_suggestions_requested(&"a".repeat(SEARCH_CHAR_LIMIT)));
        assert!(!search_suggestions_requested(
            &"a".repeat(SEARCH_CHAR_LIMIT + 1)
        ));
        // Length counts UTF-16 code units: an astral character
        // counts twice, as JavaScript's `length` does.
        assert!(search_suggestions_requested(&"🎵".repeat(50)));
        assert!(!search_suggestions_requested(&"🎵".repeat(51)));
    }

    #[test]
    fn search_params_are_captured_from_the_search_endpoint_only() {
        let mut capture = SearchParamsCapture::new();
        assert_eq!(capture.search_params(), "");
        assert_eq!(
            capture.observe_request("/youtubei/v1/browse", Some("params"), true, |_| {
                panic!("not rewritten")
            }),
            None
        );
        assert_eq!(capture.search_params(), "");
        assert_eq!(
            capture.observe_request("/youtubei/v1/search", Some("encoded"), true, |_| {
                panic!("spell correction is on")
            }),
            None
        );
        assert_eq!(capture.search_params(), "encoded");
        // A continuation request carries no params and clears
        // the capture.
        assert_eq!(
            capture.observe_request("/youtubei/v1/search", None, true, |_| {
                panic!("nothing to rewrite")
            }),
            None
        );
        assert_eq!(capture.search_params(), "");
    }

    #[test]
    fn disabling_spell_correction_rewrites_and_captures_the_result() {
        let mut capture = SearchParamsCapture::new();
        let rewritten =
            capture.observe_request("/youtubei/v1/search", Some("encoded"), false, |params| {
                format!("{params}-no-correction")
            });
        assert_eq!(rewritten.as_deref(), Some("encoded-no-correction"));
        assert_eq!(capture.search_params(), "encoded-no-correction");
        // Empty params are falsy in the source and not rewritten.
        let rewritten = capture.observe_request("/youtubei/v1/search", Some(""), false, |_| {
            panic!("empty params are not rewritten")
        });
        assert_eq!(rewritten, None);
        assert_eq!(capture.search_params(), "");
    }

    #[test]
    fn a_missing_search_continuation_page_is_an_empty_result() {
        assert_eq!(
            search_continuation_outcome(false),
            SearchContinuationOutcome::Empty
        );
        assert_eq!(
            search_continuation_outcome(true),
            SearchContinuationOutcome::HandlePage
        );
    }
}
