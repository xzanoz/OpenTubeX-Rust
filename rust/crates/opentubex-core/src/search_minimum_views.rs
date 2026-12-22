//! Port of `src/renderer/helpers/search-minimum-views.js`.
//! Callers describe each result with `SearchResultFacts` read off the
//! result object (`view_count` is `None` where the JavaScript value is not
//! a number) and keep ownership of the results themselves.
//! Tests mirror the minimum-views case in
//! `tests/unit/search-pagination-requests.test.mjs`.

/// The choices of the "Minimum Views in Search Results" setting, 0 turns
/// it off.
pub const SEARCH_MINIMUM_VIEWS_VALUES: [u64; 6] = [0, 100, 1000, 10000, 100000, 1000000];

/// The fields of a search result the filter reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchResultFacts {
    /// The JavaScript `type === 'video'` check.
    pub is_video: bool,
    pub live_now: bool,
    pub is_upcoming: bool,
    /// `None` where `viewCount` is not a number; a present `NaN` stays
    /// `Some(f64::NAN)`.
    pub view_count: Option<f64>,
}

/// Removes videos with fewer views than the minimum. Videos without a
/// known view count, live streams, upcoming premieres, and other result
/// types stay.
pub fn without_low_view_search_results<T>(
    results: Vec<T>,
    minimum_views: f64,
    facts: impl Fn(&T) -> SearchResultFacts,
) -> Vec<T> {
    if minimum_views <= 0.0 || minimum_views.is_nan() {
        return results;
    }
    results
        .into_iter()
        .filter(|result| {
            let facts = facts(result);
            !facts.is_video
                || facts.live_now
                || facts.is_upcoming
                // Invidious uses negative counts for unknown ones, and a
                // NaN count fails the `>= 0` check the same way.
                || facts
                    .view_count
                    .is_none_or(|count| count < 0.0 || count.is_nan() || count >= minimum_views)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &'static str, view_count: Option<f64>) -> (&'static str, SearchResultFacts) {
        (
            id,
            SearchResultFacts {
                is_video: true,
                live_now: false,
                is_upcoming: false,
                view_count,
            },
        )
    }

    #[test]
    fn minimum_views_hide_only_videos_with_a_known_lower_count() {
        let mut live = video("live", Some(3.0));
        live.1.live_now = true;
        let mut premiere = video("premiere", Some(0.0));
        premiere.1.is_upcoming = true;
        let channel = (
            "channel",
            SearchResultFacts {
                is_video: false,
                live_now: false,
                is_upcoming: false,
                view_count: None,
            },
        );
        let mut playlist = video("playlist", Some(1.0));
        playlist.1.is_video = false;

        let results = vec![
            video("low", Some(999.0)),
            video("enough", Some(1000.0)),
            video("unknown", None),
            video("unparsed", Some(f64::NAN)),
            video("invidious-unknown", Some(-1.0)),
            live,
            premiere,
            channel,
            playlist,
        ];
        let kept: Vec<&str> = without_low_view_search_results(results, 1000.0, |result| result.1)
            .into_iter()
            .map(|result| result.0)
            .collect();
        assert_eq!(
            kept,
            [
                "enough",
                "unknown",
                "unparsed",
                "invidious-unknown",
                "live",
                "premiere",
                "channel",
                "playlist"
            ]
        );
    }

    #[test]
    fn a_minimum_of_zero_or_less_keeps_everything() {
        for minimum in [0.0, -100.0, f64::NAN] {
            let results = vec![video("low", Some(1.0))];
            assert_eq!(
                without_low_view_search_results(results, minimum, |result| result.1).len(),
                1
            );
        }
    }
}
