//! Port of the `isMusic` marking in `parseLocalListVideo` and the video
//! branch of `parseLockupView`
//! (`src/renderer/helpers/api/local-feed-parsers.js`), reduced to the
//! overlay and badge fields those branches read, plus the lockup's
//! duration badge. The unit tests below mirror
//! `tests/unit/local-music-video.test.mjs`.

/// A search result's thumbnail overlay, reduced to whether it is a
/// `ThumbnailOverlayTimeStatus` and its `icon_type`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeStatusOverlay {
    pub is_time_status: bool,
    pub icon_type: Option<String>,
}

/// A lockup's bottom-overlay badge, reduced to its text and icon name.
/// The fixture's `icon.sources[].clientResource.imageName` is what
/// youtubei.js surfaces as `icon_name`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LockupBadge {
    pub text: Option<String>,
    pub icon_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MusicVideoInput {
    /// `thumbnail_overlays`, `None` when absent.
    Search(Option<Vec<TimeStatusOverlay>>),
    Lockup {
        content_type: String,
        badges: Vec<LockupBadge>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicVideo {
    pub is_music: bool,
    pub length_seconds: Option<i64>,
}

/// `Utils.timeToSeconds` for a duration badge such as `4:05`.
fn time_to_seconds(text: &str) -> Option<i64> {
    let mut seconds = 0_i64;
    for part in text.split(':') {
        seconds = seconds * 60 + part.parse::<i64>().ok()?;
    }
    Some(seconds)
}

pub fn parse_music_video(input: &MusicVideoInput) -> MusicVideo {
    match input {
        MusicVideoInput::Search(overlays) => MusicVideo {
            is_music: overlays.as_ref().is_some_and(|overlays| {
                overlays.iter().any(|overlay| {
                    overlay.is_time_status && overlay.icon_type.as_deref() == Some("MUSIC")
                })
            }),
            length_seconds: None,
        },
        MusicVideoInput::Lockup {
            content_type,
            badges,
        } => MusicVideo {
            // The TV search marks music with the lockup's type instead of a badge
            is_music: content_type == "MUSIC"
                || badges
                    .iter()
                    .any(|badge| badge.icon_name.as_deref() == Some("MUSIC")),
            // The first badge whose text is only digits, colons, and commas
            length_seconds: badges
                .iter()
                .filter_map(|badge| badge.text.as_deref())
                .find(|text| {
                    !text.is_empty()
                        && text
                            .chars()
                            .all(|char| char.is_ascii_digit() || char == ':' || char == ',')
                })
                .and_then(time_to_seconds),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_search_results_whose_duration_badge_has_the_music_icon() {
        let with_icon = MusicVideoInput::Search(Some(vec![TimeStatusOverlay {
            is_time_status: true,
            icon_type: Some("MUSIC".to_string()),
        }]));
        assert!(parse_music_video(&with_icon).is_music);

        let without_icon = MusicVideoInput::Search(Some(vec![TimeStatusOverlay {
            is_time_status: true,
            icon_type: None,
        }]));
        assert!(!parse_music_video(&without_icon).is_music);
    }

    #[test]
    fn marks_video_lockups_whose_duration_badge_has_the_music_icon() {
        let lockup = |icon_name: Option<&str>| MusicVideoInput::Lockup {
            content_type: "VIDEO".to_string(),
            badges: vec![LockupBadge {
                text: Some("4:05".to_string()),
                icon_name: icon_name.map(str::to_string),
            }],
        };
        assert!(!parse_music_video(&lockup(None)).is_music);

        let video = parse_music_video(&lockup(Some("MUSIC")));
        assert!(video.is_music);
        assert_eq!(video.length_seconds, Some(245));
    }
}
