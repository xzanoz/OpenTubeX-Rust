//! Port of `getLocalMusicChartPlaylistId` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, reduced to the
//! `MusicTwoRowItem` fields it reads. The unit tests below mirror
//! `tests/unit/local-music-charts.test.mjs`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartItem {
    pub id: String,
    /// youtubei.js `item_type`, e.g. `"playlist"`.
    pub item_type: String,
}

/// Picks the trending chart from YouTube Music's charts page. Its title is
/// localized, but it is the only auto-generated (`OLAK5uy_`) playlist there.
/// The global charts have no trending chart, so they fall back to the first
/// video chart, the daily top music videos.
pub fn get_local_music_chart_playlist_id(items: &[ChartItem]) -> Option<&str> {
    let playlists: Vec<&ChartItem> = items
        .iter()
        .filter(|item| item.item_type == "playlist")
        .collect();
    playlists
        .iter()
        .find(|item| item.id.starts_with("VLOLAK5uy_"))
        .or_else(|| playlists.first())
        .map(|item| item.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart_item(browse_id: &str) -> ChartItem {
        chart_item_typed(browse_id, "MUSIC_PAGE_TYPE_PLAYLIST")
    }

    fn chart_item_typed(browse_id: &str, page_type: &str) -> ChartItem {
        // The JS test's page types map to youtubei.js item types; only
        // MUSIC_PAGE_TYPE_PLAYLIST yields "playlist".
        ChartItem {
            id: browse_id.into(),
            item_type: if page_type == "MUSIC_PAGE_TYPE_PLAYLIST" {
                "playlist".into()
            } else {
                "other".into()
            },
        }
    }

    #[test]
    fn picks_the_trending_chart_wherever_it_is_among_the_video_charts() {
        let charts = [
            chart_item("VLPL4fGSI1pDJn4yCNzulPkUbxgr4pl0gmI-"),
            chart_item("VLOLAK5uy_kNWGJvgWVqlt5LsFDL9Sdluly4M8TvGkM"),
            chart_item("VLPL4fGSI1pDJn61unMfmrUSz68RT8IFFnks"),
            chart_item_typed("MPSPPLtrending", "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"),
        ];
        assert_eq!(
            get_local_music_chart_playlist_id(&charts),
            Some("VLOLAK5uy_kNWGJvgWVqlt5LsFDL9Sdluly4M8TvGkM")
        );
    }

    #[test]
    fn falls_back_to_the_first_video_chart_without_a_trending_chart() {
        let charts = [
            chart_item_typed("UCartist", "MUSIC_PAGE_TYPE_ARTIST"),
            chart_item("VLPL4fGSI1pDJn6t3TXLGiiJdD-sZbrG3tG0"),
            chart_item("VLPL4fGSI1pDJn5kI81J1fYWK5eZRl1zJ5kM"),
        ];
        assert_eq!(
            get_local_music_chart_playlist_id(&charts),
            Some("VLPL4fGSI1pDJn6t3TXLGiiJdD-sZbrG3tG0")
        );
        assert_eq!(get_local_music_chart_playlist_id(&[]), None);
    }
}
