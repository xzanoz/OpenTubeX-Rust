//! Port of `src/renderer/helpers/minimum-views.js` (the shared
//! successor of `search-minimum-views.js`), with the channel matcher
//! of `src/renderer/helpers/subscriptionFilters.js`
//! (`getSubscribedChannelMatcher` / `isFromSubscribedChannel`) and the
//! `isHiddenBySubscriptionOrViews` rule the Home, YouTube Home, and
//! Up Next lists share.
//! Callers describe each result with facts read off the result object
//! (`view_count` is `None` where the JavaScript value is not a number)
//! and keep ownership of the results themselves.
//! Tests mirror the minimum-views cases in
//! `tests/unit/search-pagination-requests.test.mjs` and
//! `tests/unit/home-recommendation-feed.test.mjs`.

/// The choices of the "Minimum Views" settings, 0 turns them off.
pub const MINIMUM_VIEWS_VALUES: [u64; 6] = [0, 100, 1000, 10000, 100000, 1000000];

/// The choices of the "Minimum Views in Search Results" setting.
pub const SEARCH_MINIMUM_VIEWS_VALUES: [u64; 6] = MINIMUM_VIEWS_VALUES;

/// Whether a video has fewer views than the minimum. Videos without a
/// known view count, live streams, and upcoming premieres never do.
pub fn has_too_few_views(
    live_now: bool,
    is_upcoming: bool,
    view_count: Option<f64>,
    minimum_views: f64,
) -> bool {
    minimum_views > 0.0
        && !live_now
        && !is_upcoming
        // Invidious uses negative counts for unknown ones, and a NaN
        // count fails the `>= 0` check the same way.
        && view_count.is_some_and(|count| count >= 0.0 && count < minimum_views)
}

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
                || !has_too_few_views(
                    facts.live_now,
                    facts.is_upcoming,
                    facts.view_count,
                    minimum_views,
                )
        })
        .collect()
}

/// Whether a recommended video comes from, or was made together with,
/// one of the matched channels. The name only counts for tiles
/// without a channel ID, as some servers leave those out; any
/// collaborator ID counts. `names` holds the matched channels' names
/// with empty ones already dropped, as `getSubscribedChannelMatcher`
/// builds it.
pub fn is_from_channel(
    author_id: Option<&str>,
    author: Option<&str>,
    collaborator_ids: &[String],
    ids: &[String],
    names: &[String],
) -> bool {
    let from_author = match author_id {
        Some(id) if !id.is_empty() => ids.iter().any(|matched| matched == id),
        _ => author.is_some_and(|name| names.iter().any(|matched| matched == name)),
    };
    from_author
        || collaborator_ids
            .iter()
            .any(|id| ids.iter().any(|matched| matched == id))
}

/// The fields of a recommended video the Home and Up Next filter
/// reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecommendationFacts<'a> {
    pub live_now: bool,
    pub is_upcoming: bool,
    /// `None` where `viewCount` is not a number.
    pub view_count: Option<f64>,
    pub author_id: Option<&'a str>,
    pub author: Option<&'a str>,
    pub collaborator_ids: &'a [String],
}

/// `isHiddenBySubscriptionOrViews`: subscribed channels follow the
/// hide-subscribed setting and are spared the minimum views, since
/// their new uploads have few views at first; everything else
/// follows the minimum.
pub fn is_hidden_by_subscription_or_views(
    facts: RecommendationFacts<'_>,
    hide_subscribed: bool,
    minimum_views: f64,
    subscribed_ids: &[String],
    subscribed_names: &[String],
) -> bool {
    if is_from_channel(
        facts.author_id,
        facts.author,
        facts.collaborator_ids,
        subscribed_ids,
        subscribed_names,
    ) {
        hide_subscribed
    } else {
        has_too_few_views(
            facts.live_now,
            facts.is_upcoming,
            facts.view_count,
            minimum_views,
        )
    }
}

/// The recommendations left after the subscription-or-views rule.
/// Filter before ranking or taking a page limit, so later candidates
/// backfill the slots the hidden ones would have taken.
pub fn without_hidden_recommendations<T>(
    videos: Vec<T>,
    hide_subscribed: bool,
    minimum_views: f64,
    subscribed_ids: &[String],
    subscribed_names: &[String],
    facts: impl Fn(&T) -> RecommendationFacts<'_>,
) -> Vec<T> {
    videos
        .into_iter()
        .filter(|video| {
            !is_hidden_by_subscription_or_views(
                facts(video),
                hide_subscribed,
                minimum_views,
                subscribed_ids,
                subscribed_names,
            )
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

    fn recommendation<'a>(
        author_id: Option<&'a str>,
        author: Option<&'a str>,
        view_count: Option<f64>,
        collaborator_ids: &'a [String],
    ) -> RecommendationFacts<'a> {
        RecommendationFacts {
            live_now: false,
            is_upcoming: false,
            view_count,
            author_id,
            author,
            collaborator_ids,
        }
    }

    #[test]
    fn recommendations_spare_subscribed_channels_from_the_minimum() {
        // Mirrors the candidate set of the upstream Home feed test.
        let subscribed_ids = vec!["subscribed".to_string()];
        let subscribed_names = vec!["Subscribed".to_string()];
        let collaborators = vec!["other".to_string(), "subscribed".to_string()];
        let mut live = recommendation(Some("new"), None, Some(3.0), &[]);
        live.live_now = true;
        let mut premiere = recommendation(Some("new"), None, Some(0.0), &[]);
        premiere.is_upcoming = true;
        let videos = vec![
            ("low", recommendation(Some("new"), None, Some(200.0), &[])),
            (
                "popular",
                recommendation(Some("new"), None, Some(20_000.0), &[]),
            ),
            ("unknown", recommendation(Some("other"), None, None, &[])),
            (
                "invidious-unknown",
                recommendation(Some("other"), None, Some(-1.0), &[]),
            ),
            ("live", live),
            ("premiere", premiere),
            (
                "subscribed-upload",
                recommendation(Some("subscribed"), None, Some(3.0), &[]),
            ),
            // Yattee servers leave out the channel IDs of related videos
            (
                "subscribed-without-id",
                recommendation(None, Some("Subscribed"), Some(3.0), &[]),
            ),
            (
                "collaboration",
                recommendation(Some("other"), None, Some(3.0), &collaborators),
            ),
        ];
        let kept: Vec<&str> = without_hidden_recommendations(
            videos,
            false,
            10_000.0,
            &subscribed_ids,
            &subscribed_names,
            |video| video.1,
        )
        .into_iter()
        .map(|video| video.0)
        .collect();
        assert_eq!(
            kept,
            [
                "popular",
                "unknown",
                "invidious-unknown",
                "live",
                "premiere",
                "subscribed-upload",
                "subscribed-without-id",
                "collaboration"
            ]
        );
    }

    #[test]
    fn hiding_subscribed_channels_wins_over_the_minimum_and_filtering_backfills() {
        let subscribed_ids = vec!["subscribed".to_string()];
        let subscribed_names = vec!["Subscribed".to_string()];
        let videos = vec![
            (
                "subscribed-popular",
                recommendation(Some("subscribed"), None, Some(20_000.0), &[]),
            ),
            ("low", recommendation(Some("new"), None, Some(200.0), &[])),
            (
                "popular",
                recommendation(Some("new"), None, Some(20_000.0), &[]),
            ),
            ("unknown", recommendation(Some("other"), None, None, &[])),
        ];
        // Filtering before the page limit lets later candidates fill
        // the slots of the hidden ones.
        let page: Vec<&str> = without_hidden_recommendations(
            videos,
            true,
            10_000.0,
            &subscribed_ids,
            &subscribed_names,
            |video| video.1,
        )
        .into_iter()
        .take(2)
        .map(|video| video.0)
        .collect();
        assert_eq!(page, ["popular", "unknown"]);
    }

    #[test]
    fn a_name_match_needs_a_missing_channel_id() {
        let ids = vec!["subscribed".to_string()];
        let names = vec!["Subscribed".to_string()];
        assert!(is_from_channel(None, Some("Subscribed"), &[], &ids, &names));
        assert!(is_from_channel(
            Some(""),
            Some("Subscribed"),
            &[],
            &ids,
            &names
        ));
        // A tile with another channel's ID is not spared by the name.
        assert!(!is_from_channel(
            Some("other"),
            Some("Subscribed"),
            &[],
            &ids,
            &names
        ));
        assert!(!is_from_channel(None, None, &[], &ids, &names));
    }
}
