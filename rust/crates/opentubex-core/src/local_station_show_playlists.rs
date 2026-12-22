//! The `CompactStation` and `GridShow` branches of
//! `parseLocalListPlaylist` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, which the
//! earlier port (`local_playlist_types`, the type flags of the
//! lockup, grid-playlist, and ordinary-playlist branches) left
//! with the caller.
//!
//! Caller boundary: the youtubei.js nodes stay with the caller,
//! which hands in the fields these branches read and resolves
//! `getResultAuthorThumbnailUrl` (the show's author thumbnail)
//! itself. A station without a second thumbnail throws in the
//! source (`thumbnail[1].url`); here that thumbnail is `None`.
//! No JavaScript unit test covers these branches directly, so
//! the tests follow the source.

/// A `CompactStation` node, reduced to the fields its branch
/// reads. `thumbnails` are the thumbnail URLs in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompactStation {
    pub title: String,
    pub thumbnails: Vec<String>,
    pub playlist_id: String,
    pub video_count_text: String,
}

/// A `GridShow` node, reduced to the fields its branch reads.
/// `browse_id` is `endpoint.payload.browseId`, `thumbnails` the
/// thumbnail renderer's URLs, and `item_count_text` the first
/// thumbnail overlay's text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridShow {
    pub title: Option<String>,
    pub thumbnails: Vec<String>,
    pub browse_id: Option<String>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
    pub author_thumbnail_url: Option<String>,
    pub item_count_text: Option<String>,
}

/// The playlist object both branches return. `video_count` is
/// `None` for JavaScript's `NaN` (station) and for the show
/// branch's `undefined`; `item_count_text` is only set for
/// shows, and `is_show` only there too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StationShowPlaylist {
    pub title: String,
    pub thumbnail: Option<String>,
    pub playlist_id: String,
    pub channel_name: Option<String>,
    pub channel_id: Option<String>,
    pub author_thumbnail_url: Option<String>,
    pub video_count: Option<i64>,
    pub item_count_text: Option<String>,
    pub is_show: bool,
}

/// `extractNumberFromString`: `parseInt` of the digits only,
/// `None` for JavaScript's `NaN`.
fn extract_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The `CompactStation` branch: the second thumbnail is the
/// playlist's, and the count comes from its text.
pub fn parse_compact_station(station: &CompactStation) -> StationShowPlaylist {
    StationShowPlaylist {
        title: station.title.clone(),
        thumbnail: station.thumbnails.get(1).cloned(),
        playlist_id: station.playlist_id.clone(),
        video_count: extract_number(&station.video_count_text),
        ..Default::default()
    }
}

/// The `GridShow` branch. `channel_id` / `channel_name` are the
/// caller's channel, which fills in when the show's author is
/// missing, empty, or the `N/A` placeholder youtubei.js uses.
/// `None` when the browse ID is missing or nothing but the
/// `VL` prefix the branch strips, as the source returns null.
pub fn parse_grid_show(
    show: &GridShow,
    channel_id: Option<&str>,
    channel_name: Option<&str>,
) -> Option<StationShowPlaylist> {
    let playlist_id = show
        .browse_id
        .as_deref()
        .map(|id| id.strip_prefix("VL").unwrap_or(id))
        .filter(|id| !id.is_empty())?;
    let author_field = |value: &Option<String>, fallback: Option<&str>| match value.as_deref() {
        Some(text) if !text.is_empty() && text != "N/A" => Some(text.to_string()),
        _ => fallback.map(str::to_string),
    };
    Some(StationShowPlaylist {
        title: show.title.clone().unwrap_or_default(),
        thumbnail: Some(show.thumbnails.first().cloned().unwrap_or_default()),
        playlist_id: playlist_id.to_string(),
        channel_name: author_field(&show.author_name, channel_name),
        channel_id: author_field(&show.author_id, channel_id),
        author_thumbnail_url: show.author_thumbnail_url.clone(),
        item_count_text: Some(show.item_count_text.clone().unwrap_or_default()),
        is_show: true,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station() -> CompactStation {
        CompactStation {
            title: "Mix".to_string(),
            thumbnails: vec!["small".to_string(), "large".to_string()],
            playlist_id: "RDmix".to_string(),
            video_count_text: "50 videos".to_string(),
        }
    }

    fn show() -> GridShow {
        GridShow {
            title: Some("A Show".to_string()),
            thumbnails: vec!["poster".to_string()],
            browse_id: Some("VLPLshow".to_string()),
            author_name: Some("Studio".to_string()),
            author_id: Some("UCstudio".to_string()),
            author_thumbnail_url: Some("avatar".to_string()),
            item_count_text: Some("3 seasons".to_string()),
        }
    }

    #[test]
    fn station_takes_the_second_thumbnail_and_the_count_text() {
        let parsed = parse_compact_station(&station());
        assert_eq!(parsed.title, "Mix");
        assert_eq!(parsed.thumbnail.as_deref(), Some("large"));
        assert_eq!(parsed.playlist_id, "RDmix");
        assert_eq!(parsed.video_count, Some(50));
        assert!(!parsed.is_show);
        assert_eq!(parsed.item_count_text, None);
        assert_eq!(parsed.channel_name, None);
    }

    #[test]
    fn station_without_a_second_thumbnail_or_digits() {
        let mut input = station();
        input.thumbnails = vec!["only".to_string()];
        input.video_count_text = "videos".to_string();
        let parsed = parse_compact_station(&input);
        assert_eq!(parsed.thumbnail, None);
        assert_eq!(parsed.video_count, None);
    }

    #[test]
    fn station_count_keeps_only_digits() {
        let mut input = station();
        input.video_count_text = "1,234 videos".to_string();
        assert_eq!(parse_compact_station(&input).video_count, Some(1234));
    }

    #[test]
    fn show_strips_the_vl_prefix_and_keeps_its_author() {
        let parsed = parse_grid_show(&show(), Some("UCcaller"), Some("Caller")).unwrap();
        assert_eq!(parsed.playlist_id, "PLshow");
        assert_eq!(parsed.title, "A Show");
        assert_eq!(parsed.thumbnail.as_deref(), Some("poster"));
        assert_eq!(parsed.channel_name.as_deref(), Some("Studio"));
        assert_eq!(parsed.channel_id.as_deref(), Some("UCstudio"));
        assert_eq!(parsed.author_thumbnail_url.as_deref(), Some("avatar"));
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.item_count_text.as_deref(), Some("3 seasons"));
        assert!(parsed.is_show);
    }

    #[test]
    fn show_without_a_browse_id_is_null() {
        let mut input = show();
        input.browse_id = None;
        assert_eq!(parse_grid_show(&input, None, None), None);
        input.browse_id = Some(String::new());
        assert_eq!(parse_grid_show(&input, None, None), None);
        // Nothing left after the prefix is falsy too.
        input.browse_id = Some("VL".to_string());
        assert_eq!(parse_grid_show(&input, None, None), None);
    }

    #[test]
    fn show_browse_id_without_the_prefix_is_kept_whole() {
        let mut input = show();
        input.browse_id = Some("PLplain".to_string());
        assert_eq!(
            parse_grid_show(&input, None, None).unwrap().playlist_id,
            "PLplain"
        );
        // Only the leading prefix goes, once.
        input.browse_id = Some("VLVLdouble".to_string());
        assert_eq!(
            parse_grid_show(&input, None, None).unwrap().playlist_id,
            "VLdouble"
        );
    }

    #[test]
    fn show_falls_back_to_the_callers_channel() {
        for author in [None, Some(String::new()), Some("N/A".to_string())] {
            let mut input = show();
            input.author_name = author.clone();
            input.author_id = author;
            let parsed = parse_grid_show(&input, Some("UCcaller"), Some("Caller")).unwrap();
            assert_eq!(parsed.channel_name.as_deref(), Some("Caller"));
            assert_eq!(parsed.channel_id.as_deref(), Some("UCcaller"));
        }
        // Without a caller channel either, the fields stay unset.
        let mut input = show();
        input.author_name = Some("N/A".to_string());
        input.author_id = None;
        let parsed = parse_grid_show(&input, None, None).unwrap();
        assert_eq!(parsed.channel_name, None);
        assert_eq!(parsed.channel_id, None);
    }

    #[test]
    fn show_missing_texts_default_to_empty_strings() {
        let input = GridShow {
            browse_id: Some("VLPLx".to_string()),
            ..Default::default()
        };
        let parsed = parse_grid_show(&input, None, None).unwrap();
        assert_eq!(parsed.title, "");
        assert_eq!(parsed.thumbnail.as_deref(), Some(""));
        assert_eq!(parsed.item_count_text.as_deref(), Some(""));
    }
}
