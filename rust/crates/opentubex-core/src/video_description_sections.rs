//! Port of `src/renderer/helpers/video-description-sections.js`.
//! Tests mirror `tests/unit/video-description-sections.test.mjs`; the
//! youtubei.js node shapes are plain structs, and `isLocalGamesSection`
//! from `video-games.js` is inlined (standalone module, no `lib.rs` change).

#[derive(Debug, Clone, PartialEq)]
pub struct VideoDescriptionSectionItem {
    pub title: String,
    /// E.g. who a person is, or a podcast's channel and episode count.
    pub details: Vec<String>,
    /// Can be empty.
    pub thumbnail: String,
    /// `None` when the item isn't a playlist.
    pub playlist_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoDescriptionSection {
    /// YouTube's heading, in the same language as the items' details.
    pub title: String,
    pub items: Vec<VideoDescriptionSectionItem>,
}

#[derive(Debug, Clone, Default)]
pub struct VideoAttribute {
    pub title: String,
    pub subtitle: Option<String>,
    /// Image URLs, or `None` when `image` is not an array.
    pub image: Option<Vec<String>>,
    pub image_style: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaylistLockup {
    pub title: Option<String>,
    pub short_byline_text: Option<String>,
    pub video_count_short_text: Option<String>,
    /// `(url, width)` thumbnails in response order.
    pub thumbnails: Vec<(String, f64)>,
    pub browse_id: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Section {
    Attributes {
        header_title: String,
        video_attributes: Vec<VideoAttribute>,
    },
    Course {
        section_title: Option<String>,
        /// Only `StructuredDescriptionPlaylistLockup` lockups.
        media_lockups: Vec<PlaylistLockup>,
    },
    /// Any other node type, skipped.
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct VideoInfo {
    pub category: Option<String>,
    /// Items of the structured-description panel; empty when absent.
    pub structured_description_items: Vec<Section>,
}

fn is_local_games_section(category: Option<&str>, attributes: &[VideoAttribute]) -> bool {
    category == Some("Gaming")
        && attributes.iter().any(|attribute| {
            attribute.image_style.as_deref() == Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_PORTRAIT")
        })
}

/// Extracts the description sections that list people and things mentioned
/// in the video, like "People mentioned", and the podcast or course that
/// the video is part of. Games and music have their own sections.
pub fn parse_local_video_description_sections(
    video_info: &VideoInfo,
) -> Vec<VideoDescriptionSection> {
    let mut sections = Vec::new();
    for section in &video_info.structured_description_items {
        match section {
            Section::Attributes {
                header_title,
                video_attributes,
            } if !is_local_games_section(video_info.category.as_deref(), video_attributes) => {
                sections.push(VideoDescriptionSection {
                    title: header_title.clone(),
                    items: video_attributes
                        .iter()
                        .map(|attribute| VideoDescriptionSectionItem {
                            title: attribute.title.clone(),
                            details: match &attribute.subtitle {
                                Some(subtitle) if !subtitle.is_empty() => {
                                    vec![subtitle.clone()]
                                }
                                _ => vec![],
                            },
                            thumbnail: attribute
                                .image
                                .as_ref()
                                .and_then(|image| image.first())
                                .map(|url| match url.strip_prefix("//") {
                                    Some(rest) => format!("https://{rest}"),
                                    None => url.clone(),
                                })
                                .unwrap_or_default(),
                            playlist_id: None,
                        })
                        .collect(),
                });
            }
            Section::Course {
                section_title,
                media_lockups,
            } => {
                sections.push(VideoDescriptionSection {
                    title: section_title.clone().unwrap_or_default(),
                    items: media_lockups
                        .iter()
                        .map(|lockup| {
                            // The smallest thumbnail that stays sharp at
                            // twice its displayed size.
                            let mut sorted: Vec<&(String, f64)> =
                                lockup.thumbnails.iter().collect();
                            sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
                            let thumbnail = sorted
                                .iter()
                                .find(|(_, width)| *width >= 160.0)
                                .map(|(url, _)| url.clone())
                                .or_else(|| lockup.thumbnails.first().map(|(url, _)| url.clone()))
                                .unwrap_or_default();
                            VideoDescriptionSectionItem {
                                title: lockup.title.clone().unwrap_or_default(),
                                details: [
                                    &lockup.short_byline_text,
                                    &lockup.video_count_short_text,
                                ]
                                .into_iter()
                                .flatten()
                                .filter(|text| !text.is_empty())
                                .cloned()
                                .collect(),
                                thumbnail,
                                playlist_id: lockup
                                    .browse_id
                                    .as_ref()
                                    .map(|id| id.strip_prefix("VL").unwrap_or(id).to_string()),
                            }
                        })
                        .collect(),
                });
            }
            _ => {}
        }
    }
    sections.retain(|section| !section.title.is_empty() && !section.items.is_empty());
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shapes captured from real `/next` responses, after youtubei.js parsing.
    fn people_section() -> Section {
        Section::Attributes {
            header_title: "People mentioned".into(),
            video_attributes: vec![VideoAttribute {
                title: "Example Person".into(),
                subtitle: Some("Example occupation (born 1970)".into()),
                image: Some(vec![
                    "https://encrypted-tbn0.gstatic.com/images?q=tbn:example".into(),
                ]),
                image_style: Some("VIDEO_ATTRIBUTE_IMAGE_STYLE_SQUARE".into()),
            }],
        }
    }

    fn podcast_section() -> Section {
        Section::Course {
            section_title: Some("Explore the podcast".into()),
            media_lockups: vec![PlaylistLockup {
                title: Some("Example Podcast".into()),
                short_byline_text: Some("Example Channel".into()),
                video_count_short_text: Some("1,234 episodes".into()),
                thumbnails: vec![
                    (
                        "https://i.ytimg.com/pl_c/PLexample/square_720.jpg".into(),
                        720.0,
                    ),
                    (
                        "https://i.ytimg.com/pl_c/PLexample/square_240.jpg".into(),
                        240.0,
                    ),
                ],
                browse_id: Some("VLPLexample".into()),
            }],
        }
    }

    #[test]
    fn extracts_people_and_podcast_also_on_gaming_videos() {
        let info = VideoInfo {
            category: Some("Gaming".into()),
            structured_description_items: vec![people_section(), podcast_section()],
        };
        assert_eq!(
            parse_local_video_description_sections(&info),
            vec![
                VideoDescriptionSection {
                    title: "People mentioned".into(),
                    items: vec![VideoDescriptionSectionItem {
                        title: "Example Person".into(),
                        details: vec!["Example occupation (born 1970)".into()],
                        thumbnail: "https://encrypted-tbn0.gstatic.com/images?q=tbn:example".into(),
                        playlist_id: None,
                    }],
                },
                VideoDescriptionSection {
                    title: "Explore the podcast".into(),
                    items: vec![VideoDescriptionSectionItem {
                        title: "Example Podcast".into(),
                        details: vec!["Example Channel".into(), "1,234 episodes".into()],
                        thumbnail: "https://i.ytimg.com/pl_c/PLexample/square_240.jpg".into(),
                        playlist_id: Some("PLexample".into()),
                    }],
                },
            ]
        );
    }
}
