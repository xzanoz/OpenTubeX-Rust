//! Port of `src/renderer/views/Channel/channel-search.js`.
//! The unit tests mirror `tests/unit/channel-search.test.mjs`.

/// The channel search filters, `CHANNEL_SEARCH_FILTERS` in the
/// original. `Unlisted` is for saved videos found only in the
/// channel's playlists; no classifier returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelSearchFilter {
    All,
    Videos,
    Shorts,
    Live,
    Playlists,
    Unlisted,
}

impl ChannelSearchFilter {
    /// The string value the JavaScript original uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Videos => "videos",
            Self::Shorts => "shorts",
            Self::Live => "live",
            Self::Playlists => "playlists",
            Self::Unlisted => "unlisted",
        }
    }
}

const YOUTUBE_SHORT_MAX_DURATION_SECONDS: f64 = 180.0;

/// A local-API channel search result, reduced to the fields the
/// classifier reads. `None` mirrors a missing field.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalChannelSearchItem<'a> {
    pub item_type: &'a str,
    pub endpoint_name: Option<&'a str>,
    pub endpoint_url: Option<&'a str>,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub is_premiere: bool,
    pub duration_seconds: Option<f64>,
}

pub fn get_local_channel_search_result_type(item: &LocalChannelSearchItem) -> ChannelSearchFilter {
    if item.item_type == "Playlist" {
        return ChannelSearchFilter::Playlists;
    }

    if item.is_live || item.is_upcoming || item.is_premiere {
        return ChannelSearchFilter::Live;
    }

    if item.endpoint_name == Some("reelWatchEndpoint")
        || item
            .endpoint_url
            .is_some_and(|url| url.starts_with("/shorts/"))
    {
        return ChannelSearchFilter::Shorts;
    }

    // YouTube also considers aspect ratio and upload date, but channel search
    // does not expose those fields. Duration is the best available fallback.
    if item
        .duration_seconds
        .is_some_and(|seconds| seconds > 0.0 && seconds <= YOUTUBE_SHORT_MAX_DURATION_SECONDS)
    {
        return ChannelSearchFilter::Shorts;
    }

    ChannelSearchFilter::Videos
}

/// An Invidious channel search result, reduced to the fields the
/// classifier reads. `None` mirrors a missing `lengthSeconds`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InvidiousChannelSearchItem<'a> {
    pub item_type: &'a str,
    pub live_now: bool,
    pub is_upcoming: bool,
    pub length_seconds: Option<f64>,
}

pub fn get_invidious_channel_search_result_type(
    item: &InvidiousChannelSearchItem,
) -> ChannelSearchFilter {
    if item.item_type == "playlist" {
        return ChannelSearchFilter::Playlists;
    }

    if item.live_now || item.is_upcoming {
        return ChannelSearchFilter::Live;
    }

    if item
        .length_seconds
        .is_some_and(|seconds| seconds > 0.0 && seconds <= YOUTUBE_SHORT_MAX_DURATION_SECONDS)
    {
        return ChannelSearchFilter::Shorts;
    }

    ChannelSearchFilter::Videos
}

/// A classified channel search result, as far as filtering reads one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSearchResult<'a> {
    pub title: &'a str,
    pub channel_search_result_type: Option<ChannelSearchFilter>,
}

/// The results matching `filter`, in their server order. `All` keeps
/// every result, like the original returning its input unchanged.
pub fn filter_channel_search_results<'a>(
    results: &'a [ChannelSearchResult<'a>],
    filter: ChannelSearchFilter,
) -> Vec<&'a ChannelSearchResult<'a>> {
    results
        .iter()
        .filter(|result| {
            filter == ChannelSearchFilter::All || result.channel_search_result_type == Some(filter)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::ChannelSearchFilter::*;
    use super::*;

    // Mirrors tests/unit/channel-search.test.mjs.
    #[test]
    fn classifies_local_channel_search_results_by_content_type() {
        let item = |item_type| LocalChannelSearchItem {
            item_type,
            ..Default::default()
        };
        assert_eq!(
            get_local_channel_search_result_type(&item("Playlist")),
            Playlists
        );
        assert_eq!(
            get_local_channel_search_result_type(&LocalChannelSearchItem {
                is_live: true,
                ..item("Video")
            }),
            Live
        );
        assert_eq!(
            get_local_channel_search_result_type(&LocalChannelSearchItem {
                endpoint_url: Some("/shorts/example"),
                ..item("Video")
            }),
            Shorts
        );
        assert_eq!(
            get_local_channel_search_result_type(&LocalChannelSearchItem {
                duration_seconds: Some(180.0),
                ..item("Video")
            }),
            Shorts
        );
        assert_eq!(
            get_local_channel_search_result_type(&LocalChannelSearchItem {
                duration_seconds: Some(181.0),
                ..item("Video")
            }),
            Videos
        );
    }

    #[test]
    fn classifies_the_content_types_exposed_by_invidious_channel_search() {
        let item = |item_type| InvidiousChannelSearchItem {
            item_type,
            ..Default::default()
        };
        assert_eq!(
            get_invidious_channel_search_result_type(&item("playlist")),
            Playlists
        );
        assert_eq!(
            get_invidious_channel_search_result_type(&InvidiousChannelSearchItem {
                is_upcoming: true,
                ..item("video")
            }),
            Live
        );
        assert_eq!(
            get_invidious_channel_search_result_type(&InvidiousChannelSearchItem {
                length_seconds: Some(30.0),
                ..item("video")
            }),
            Shorts
        );
        assert_eq!(
            get_invidious_channel_search_result_type(&InvidiousChannelSearchItem {
                length_seconds: Some(181.0),
                ..item("video")
            }),
            Videos
        );
    }

    #[test]
    fn filters_channel_results_without_changing_their_server_order() {
        let results = [
            ChannelSearchResult {
                title: "Video",
                channel_search_result_type: Some(Videos),
            },
            ChannelSearchResult {
                title: "Short",
                channel_search_result_type: Some(Shorts),
            },
            ChannelSearchResult {
                title: "Playlist",
                channel_search_result_type: Some(Playlists),
            },
        ];

        assert_eq!(
            filter_channel_search_results(&results, All),
            results.iter().collect::<Vec<_>>()
        );
        assert_eq!(
            filter_channel_search_results(&results, Shorts),
            [&results[1]]
        );
    }
}
