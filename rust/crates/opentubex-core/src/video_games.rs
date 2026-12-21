//! Port of `src/renderer/helpers/video-games.js`.
//! Tests mirror `tests/unit/video-games.test.mjs`; the youtubei.js node
//! shapes are represented by the plain structs below (thumbnails already
//! sorted descending, as youtubei.js presents them).

#[derive(Debug, Clone, PartialEq)]
pub struct LocalVideoGame {
    pub title: String,
    /// The release year, can be empty.
    pub subtitle: String,
    /// The box art, can be empty.
    pub thumbnail: String,
    /// The game's YouTube channel, `None` when it doesn't have one.
    pub channel_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VideoAttribute {
    pub title: String,
    pub subtitle: Option<String>,
    /// Image URLs, or `None` when `image` is a `ContentPreviewImageView`
    /// instead of an array (YouTube has no box art).
    pub image: Option<Vec<String>>,
    pub image_style: Option<String>,
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AttributesSection {
    pub header_title: String,
    pub video_attributes: Vec<VideoAttribute>,
}

#[derive(Debug, Clone, Default)]
pub struct EngagementPanel {
    pub panel_identifier: String,
    /// Only `VideoAttributesSectionView` items; other node types are
    /// represented by `None` and skipped, as `section.is(...)` does.
    pub items: Vec<Option<AttributesSection>>,
}

#[derive(Debug, Clone, Default)]
pub struct VideoInfo {
    pub category: Option<String>,
    /// `page[1].engagement_panels`; empty when absent.
    pub engagement_panels: Vec<EngagementPanel>,
}

/// `VideoAttributesSectionView` is a generic section, which also lists e.g.
/// the people mentioned in a video. Only trust it to contain games on gaming
/// videos, and when it shows their portrait box art.
pub fn is_local_games_section(video_info: &VideoInfo, section: &AttributesSection) -> bool {
    // The category is always in English, no matter which language the rest
    // of the response is in.
    video_info.category.as_deref() == Some("Gaming")
        && section.video_attributes.iter().any(|attribute| {
            attribute.image_style.as_deref() == Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_PORTRAIT")
        })
}

/// Extracts the games that YouTube lists in the description of gaming videos.
pub fn parse_local_video_games(video_info: &VideoInfo) -> Vec<LocalVideoGame> {
    let items = video_info
        .engagement_panels
        .iter()
        .find(|panel| panel.panel_identifier == "engagement-panel-structured-description")
        .map_or(&[][..], |panel| &panel.items);

    let mut games = Vec::new();
    for section in items.iter().flatten() {
        if !is_local_games_section(video_info, section) {
            continue;
        }
        for attribute in &section.video_attributes {
            let box_art = attribute
                .image
                .as_ref()
                .and_then(|image| image.first())
                .map(|url| match url.strip_prefix("//") {
                    Some(rest) => format!("https://{rest}"),
                    None => url.clone(),
                });
            games.push(LocalVideoGame {
                title: attribute.title.clone(),
                subtitle: attribute.subtitle.clone().unwrap_or_default(),
                thumbnail: box_art.unwrap_or_default(),
                channel_id: attribute.browse_id.clone(),
            });
        }
    }
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shape captured from a real `/next` response (video PzHN73RQPQs), after
    // youtubei.js parsing (thumbnails sorted descending).
    fn games_section() -> AttributesSection {
        AttributesSection {
            header_title: "Games".into(),
            video_attributes: vec![VideoAttribute {
                title: "Hytale".into(),
                subtitle: Some("2026".into()),
                image: Some(vec![
                    "https://yt3.ggpht.com/boxart=s224-w160-h224".into(),
                    "https://yt3.ggpht.com/boxart=s112-w80-h112".into(),
                ]),
                image_style: Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_PORTRAIT".into()),
                browse_id: Some("UCgQN2C6x-1AobLFMpewpAZw".into()),
            }],
        }
    }

    fn video_info(category: Option<&str>, items: Vec<Option<AttributesSection>>) -> VideoInfo {
        VideoInfo {
            category: category.map(str::to_string),
            engagement_panels: vec![
                EngagementPanel {
                    panel_identifier: "engagement-panel-comments-section".into(),
                    items: vec![],
                },
                EngagementPanel {
                    panel_identifier: "engagement-panel-structured-description".into(),
                    items,
                },
            ],
        }
    }

    #[test]
    fn extracts_the_game_its_release_year_box_art_and_channel() {
        assert_eq!(
            parse_local_video_games(&video_info(Some("Gaming"), vec![Some(games_section())])),
            vec![LocalVideoGame {
                title: "Hytale".into(),
                subtitle: "2026".into(),
                thumbnail: "https://yt3.ggpht.com/boxart=s224-w160-h224".into(),
                channel_id: Some("UCgQN2C6x-1AobLFMpewpAZw".into()),
            }]
        );
    }

    #[test]
    fn ignores_the_games_section_on_videos_that_are_not_gaming() {
        for category in [Some("Music"), None] {
            assert_eq!(
                parse_local_video_games(&video_info(category, vec![Some(games_section())])),
                vec![]
            );
        }
    }

    #[test]
    fn handles_a_video_without_a_structured_description() {
        let mut info = video_info(Some("Gaming"), vec![Some(games_section())]);
        info.engagement_panels[1].panel_identifier =
            "engagement-panel-searchable-transcript".into();
        assert_eq!(parse_local_video_games(&info), vec![]);
        assert_eq!(
            parse_local_video_games(&VideoInfo {
                category: Some("Gaming".into()),
                engagement_panels: vec![],
            }),
            vec![]
        );
    }

    #[test]
    fn keeps_a_game_that_has_no_box_art_or_channel() {
        let mut section = games_section();
        section.video_attributes[0].image = None;
        section.video_attributes[0].subtitle = None;
        section.video_attributes[0].browse_id = None;
        assert_eq!(
            parse_local_video_games(&video_info(Some("Gaming"), vec![Some(section)])),
            vec![LocalVideoGame {
                title: "Hytale".into(),
                subtitle: "".into(),
                thumbnail: "".into(),
                channel_id: None,
            }]
        );
    }

    #[test]
    fn extracts_every_game_of_a_video_that_lists_more_than_one() {
        let mut section = games_section();
        section.video_attributes.push(VideoAttribute {
            title: "Minecraft".into(),
            subtitle: Some("2011".into()),
            image: Some(vec!["https://yt3.ggpht.com/other=s224".into()]),
            image_style: None,
            browse_id: Some("UCq6aw03lNILzV96UvEAASfQ".into()),
        });
        let games = parse_local_video_games(&video_info(Some("Gaming"), vec![Some(section)]));
        assert_eq!(
            games.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
            ["Hytale", "Minecraft"]
        );
        assert_eq!(
            games[1].channel_id.as_deref(),
            Some("UCq6aw03lNILzV96UvEAASfQ")
        );
    }

    #[test]
    fn ignores_the_people_mentioned_in_a_gaming_video() {
        let mut section = games_section();
        section.header_title = "People mentioned".into();
        section.video_attributes[0].image_style = Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_SQUARE".into());
        section.video_attributes[0].title = "Example Person".into();
        section.video_attributes[0].browse_id = None;
        assert_eq!(
            parse_local_video_games(&video_info(Some("Gaming"), vec![Some(section)])),
            vec![]
        );
    }
}
