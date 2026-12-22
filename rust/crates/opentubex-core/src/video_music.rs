//! Port of `src/renderer/helpers/video-music.js`.
//!
//! Caller boundary: YouTube.js node parsing (`YTNodes`, `Parser`) and fetching
//! the `/next` response stay with the caller. The caller forwards the already
//! parsed engagement panels as the plain structs/enums below (node kind as the
//! enum variant, `card.image` already flattened to thumbnail URLs), plus the
//! older `music_tracks` list. This module only picks and normalises tracks.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoMusicTrack {
    pub title: String,
    /// Can be empty.
    pub artist: String,
    /// Can be empty.
    pub album: String,
    /// Can be empty.
    pub license: String,
    /// Album art, can be empty.
    pub thumbnail: String,
    /// The song's video, `None` when YouTube doesn't link one.
    pub video_id: Option<String>,
    /// The artist's channel, `None` when YouTube doesn't link one.
    pub channel_id: Option<String>,
    /// What YouTube credits instead of a song, such as "Album" (hero card).
    pub label: Option<String>,
    /// The credited album's playlist (hero card).
    pub playlist_id: Option<String>,
}

/// A `VideoAttributeView` card, fields as YouTube.js exposes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoAttributeCard {
    pub image_style: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    /// `secondary_subtitle.content`
    pub secondary_subtitle: Option<String>,
    /// Thumbnail URLs from `image` (array form or wrapped `image.image`).
    pub image_urls: Vec<String>,
    /// `on_tap.payload.videoId`
    pub video_id: Option<String>,
}

/// A `CardView` card (the album hero layout).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeroCard {
    pub accessibility_id: Option<String>,
    /// `background.image[0].url` candidates, first one wins.
    pub background_image_urls: Vec<String>,
    /// `body_content.top_content.text`
    pub top_content_text: Option<String>,
    /// Metadata rows of the first `ContentMetadataView`: each row is its
    /// parts' `text.text` values (`None` for parts without text).
    pub metadata_rows: Option<Vec<Vec<Option<String>>>>,
    /// `renderer_context.command_context.on_tap.payload.playlistId`
    pub playlist_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Card {
    VideoAttribute(VideoAttributeCard),
    Hero(HeroCard),
    /// Any other node kind, e.g. `MacroMarkersListItem` chapter cards.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Section {
    HorizontalCardList { cards: Vec<Card> },
    ItemSection { contents: Vec<Card> },
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngagementPanel {
    pub panel_identifier: Option<String>,
    /// `content.items` of the structured-description panel.
    pub items: Vec<Section>,
}

/// A track from YouTube.js' `music_tracks` or Invidious' `musicTracks`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawMusicTrack {
    pub song: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub license: Option<String>,
    pub video_id: Option<String>,
    pub channel_id: Option<String>,
}

/// Extracts the songs YouTube credits in the "Music" section of the
/// description. `panels` is `videoInfo.page[1].engagement_panels` as
/// forwarded by the caller; `music_tracks` is `videoInfo.music_tracks`.
pub fn parse_local_video_music_tracks(
    panels: &[EngagementPanel],
    music_tracks: Option<&[RawMusicTrack]>,
) -> Vec<VideoMusicTrack> {
    let items: &[Section] = panels
        .iter()
        .find(|panel| {
            panel.panel_identifier.as_deref() == Some("engagement-panel-structured-description")
        })
        .map(|panel| panel.items.as_slice())
        .unwrap_or(&[]);

    let mut tracks = Vec::new();

    // The section header is localized, but only the music section lists
    // square album art. The chapters are also a `HorizontalCardList`, with
    // `MacroMarkersListItem` cards.
    for section in items {
        let Section::HorizontalCardList { cards } = section else {
            continue;
        };
        for card in cards {
            let Card::VideoAttribute(card) = card else {
                continue;
            };
            if card.image_style.as_deref() != Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_SQUARE") {
                continue;
            }
            tracks.push(VideoMusicTrack {
                title: card.title.clone(),
                artist: card.subtitle.clone().unwrap_or_default(),
                album: card.secondary_subtitle.clone().unwrap_or_default(),
                license: String::new(),
                thumbnail: card.image_urls.first().cloned().unwrap_or_default(),
                video_id: card.video_id.clone(),
                channel_id: None,
                label: None,
                playlist_id: None,
            });
        }
    }
    if !tracks.is_empty() {
        return tracks;
    }

    // A newer layout credits only the album, in a hero card instead of a
    // song list.
    for section in items {
        let Section::ItemSection { contents } = section else {
            continue;
        };
        for card in contents {
            let Card::Hero(card) = card else {
                continue;
            };
            if card.accessibility_id.as_deref() != Some("music_album_hero_card") {
                continue;
            }
            let rows: Vec<String> = card
                .metadata_rows
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|row| {
                    row.iter()
                        .filter_map(|part| part.as_deref())
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .collect();
            let Some(title) = rows.first().filter(|title| !title.is_empty()) else {
                continue;
            };
            tracks.push(VideoMusicTrack {
                title: title.clone(),
                artist: rows.get(1).cloned().unwrap_or_default(),
                album: String::new(),
                license: String::new(),
                thumbnail: card
                    .background_image_urls
                    .first()
                    .cloned()
                    .unwrap_or_default(),
                video_id: None,
                channel_id: None,
                label: Some(card.top_content_text.clone().unwrap_or_default()),
                playlist_id: card.playlist_id.clone(),
            });
        }
    }
    if !tracks.is_empty() {
        return tracks;
    }

    // The older `VideoDescriptionMusicSection` layout, parsed by YouTube.js.
    parse_video_music_tracks(music_tracks)
}

/// Normalises the music tracks from YouTube.js' `music_tracks` and
/// Invidious' `musicTracks`, which share a shape. Invidious doesn't return
/// the video and channel IDs.
pub fn parse_video_music_tracks(music_tracks: Option<&[RawMusicTrack]>) -> Vec<VideoMusicTrack> {
    music_tracks
        .unwrap_or(&[])
        .iter()
        .filter(|track| track.song.as_deref().is_some_and(|song| !song.is_empty()))
        .map(|track| VideoMusicTrack {
            title: track.song.clone().unwrap_or_default(),
            artist: track.artist.clone().unwrap_or_default(),
            album: track.album.clone().unwrap_or_default(),
            license: track.license.clone().unwrap_or_default(),
            thumbnail: String::new(),
            video_id: track.video_id.clone(),
            channel_id: track.channel_id.clone(),
            label: None,
            playlist_id: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn music_card() -> Card {
        Card::VideoAttribute(VideoAttributeCard {
            image_style: Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_SQUARE".into()),
            title: "Brighter Now (107315)".into(),
            subtitle: Some("Adrian Disch".into()),
            secondary_subtitle: Some("Finding My Way".into()),
            image_urls: vec!["https://yt3.googleusercontent.com/album-art".into()],
            video_id: Some("Mwq5L8U7s98".into()),
        })
    }

    fn chapters_section() -> Section {
        Section::HorizontalCardList {
            cards: vec![Card::Other],
        }
    }

    fn panels(items: Vec<Section>) -> Vec<EngagementPanel> {
        vec![
            EngagementPanel {
                panel_identifier: Some("engagement-panel-comments-section".into()),
                items: vec![],
            },
            EngagementPanel {
                panel_identifier: Some("engagement-panel-structured-description".into()),
                items,
            },
        ]
    }

    // Mirrors tests/unit/video-music.test.mjs.
    #[test]
    fn extracts_song_artist_album_art_and_song_video() {
        let items = vec![Section::HorizontalCardList {
            cards: vec![music_card()],
        }];
        assert_eq!(
            parse_local_video_music_tracks(&panels(items), Some(&[])),
            vec![VideoMusicTrack {
                title: "Brighter Now (107315)".into(),
                artist: "Adrian Disch".into(),
                album: "Finding My Way".into(),
                thumbnail: "https://yt3.googleusercontent.com/album-art".into(),
                video_id: Some("Mwq5L8U7s98".into()),
                ..Default::default()
            }]
        );
    }

    #[test]
    fn keeps_a_song_that_youtube_does_not_link_to_a_video() {
        let Card::VideoAttribute(mut card) = music_card() else {
            unreachable!()
        };
        card.video_id = None;
        card.secondary_subtitle = None;
        let items = vec![Section::HorizontalCardList {
            cards: vec![Card::VideoAttribute(card)],
        }];
        let tracks = parse_local_video_music_tracks(&panels(items), Some(&[]));
        assert_eq!(tracks[0].video_id, None);
        assert_eq!(tracks[0].album, "");
    }

    #[test]
    fn extracts_every_song_in_order_and_skips_the_chapters() {
        let Card::VideoAttribute(mut second) = music_card() else {
            unreachable!()
        };
        second.title = "Closer (114563)".into();
        second.subtitle = Some("ICELANDIA".into());
        let items = vec![
            chapters_section(),
            Section::HorizontalCardList {
                cards: vec![music_card(), Card::VideoAttribute(second)],
            },
        ];
        let tracks = parse_local_video_music_tracks(&panels(items), Some(&[]));
        let titles: Vec<_> = tracks.iter().map(|track| track.title.as_str()).collect();
        assert_eq!(titles, ["Brighter Now (107315)", "Closer (114563)"]);
    }

    #[test]
    fn ignores_attribute_cards_that_are_not_square_album_art() {
        let Card::VideoAttribute(mut card) = music_card() else {
            unreachable!()
        };
        card.image_style = Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_PORTRAIT".into());
        let items = vec![Section::HorizontalCardList {
            cards: vec![Card::VideoAttribute(card)],
        }];
        assert!(parse_local_video_music_tracks(&panels(items), Some(&[])).is_empty());
    }

    #[test]
    fn credits_the_album_from_the_newer_hero_card_layout() {
        let hero = Section::ItemSection {
            contents: vec![Card::Hero(HeroCard {
                accessibility_id: Some("music_album_hero_card".into()),
                background_image_urls: vec!["https://yt3.googleusercontent.com/album-cover".into()],
                top_content_text: Some("Album".into()),
                metadata_rows: Some(vec![
                    vec![Some("Album Title".into())],
                    vec![Some("Album Artist".into())],
                ]),
                playlist_id: Some("OLAK5uy_album".into()),
            })],
        };
        assert_eq!(
            parse_local_video_music_tracks(&panels(vec![chapters_section(), hero]), Some(&[])),
            vec![VideoMusicTrack {
                title: "Album Title".into(),
                artist: "Album Artist".into(),
                thumbnail: "https://yt3.googleusercontent.com/album-cover".into(),
                label: Some("Album".into()),
                playlist_id: Some("OLAK5uy_album".into()),
                ..Default::default()
            }]
        );
    }

    #[test]
    fn falls_back_to_the_older_music_section_layout() {
        let music_tracks = vec![
            RawMusicTrack {
                song: Some("Song".into()),
                artist: Some("Artist".into()),
                album: Some("Album".into()),
                license: Some("Label (on behalf of Artist)".into()),
                video_id: Some("abcdefghijk".into()),
                channel_id: Some("UC123".into()),
            },
            RawMusicTrack {
                artist: Some("Empty track".into()),
                ..Default::default()
            },
        ];
        assert_eq!(
            parse_local_video_music_tracks(&panels(vec![chapters_section()]), Some(&music_tracks)),
            vec![VideoMusicTrack {
                title: "Song".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                license: "Label (on behalf of Artist)".into(),
                video_id: Some("abcdefghijk".into()),
                channel_id: Some("UC123".into()),
                ..Default::default()
            }]
        );
    }

    #[test]
    fn handles_a_video_without_a_structured_description() {
        let other_panel = vec![EngagementPanel {
            panel_identifier: Some("engagement-panel-searchable-transcript".into()),
            items: vec![],
        }];
        assert!(parse_local_video_music_tracks(&other_panel, Some(&[])).is_empty());
        assert!(parse_local_video_music_tracks(&[], None).is_empty());
    }

    #[test]
    fn normalises_the_invidious_music_tracks() {
        let tracks = vec![
            RawMusicTrack {
                song: Some("Song".into()),
                artist: Some("Artist".into()),
                album: Some(String::new()),
                license: Some("License".into()),
                ..Default::default()
            },
            RawMusicTrack {
                song: Some(String::new()),
                artist: Some(String::new()),
                album: Some(String::new()),
                license: Some(String::new()),
                ..Default::default()
            },
        ];
        assert_eq!(
            parse_video_music_tracks(Some(&tracks)),
            vec![VideoMusicTrack {
                title: "Song".into(),
                artist: "Artist".into(),
                license: "License".into(),
                ..Default::default()
            }]
        );
        assert!(parse_video_music_tracks(None).is_empty());
    }
}
