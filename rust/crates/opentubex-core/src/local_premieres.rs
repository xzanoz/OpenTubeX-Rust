//! Port of the premiere detection in `parseLockupView` and
//! `parseLocalListVideo` (`src/renderer/helpers/api/local-feed-parsers.js`),
//! with `isPremiereText` (`src/renderer/helpers/youtube-text.js`).
//! The unit tests below mirror `tests/unit/local-premieres.test.mjs`.
//!
//! Caller boundary: the language's premiere labels
//! (`src/renderer/helpers/youtube-premiere-labels.js`, split around
//! `{date}`), badge texts/styles, metadata part texts and any date the
//! caller parsed from a part (`parseYouTubeDate`) are passed in.

/// One language's premiere labels: the upcoming template split around
/// `{date}`, and the live badge.
#[derive(Clone, Copy, Debug)]
pub struct PremiereLabels<'a> {
    pub upcoming_prefix: &'a str,
    pub upcoming_suffix: &'a str,
    pub live: &'a str,
}

pub const ENGLISH_LABELS: PremiereLabels = PremiereLabels {
    upcoming_prefix: "Premieres ",
    upcoming_suffix: "",
    live: "PREMIERE",
};

/// `isPremiereText`: English or the set language. `live` compares the
/// whole badge; upcoming matches the template around the date, so the
/// words may follow the date.
pub fn is_premiere_text(text: Option<&str>, live: bool, labels: &[PremiereLabels]) -> bool {
    let Some(text) = text.filter(|text| !text.is_empty()) else {
        return false;
    };
    labels.iter().chain([&ENGLISH_LABELS]).any(|labels| {
        if live {
            text == labels.live
        } else {
            text.starts_with(labels.upcoming_prefix) && text.ends_with(labels.upcoming_suffix)
        }
    })
}

/// A channel tab lockup reduced to its badge and metadata parts.
#[derive(Clone, Debug, Default)]
pub struct PremiereLockup<'a> {
    pub content_type: &'a str,
    pub badge_text: Option<&'a str>,
    pub badge_style: Option<&'a str>,
    pub badge_icon: Option<&'a str>,
    pub badge_count: usize,
    pub metadata_parts: Vec<&'a str>,
    /// Date parsed by the caller from a metadata part, if any.
    pub parsed_date_ms: Option<i64>,
    pub has_publish_time_text: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PremiereState {
    pub live_now: bool,
    pub is_upcoming: bool,
    pub is_premiere: bool,
    pub premiere_date_ms: Option<i64>,
}

/// The live/upcoming branch of `parseLockupView`.
pub fn lockup_premiere_state(lockup: &PremiereLockup, labels: &[PremiereLabels]) -> PremiereState {
    let is_live_badge = lockup.badge_style == Some("THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE")
        || lockup.badge_icon == Some("LIVE");
    if is_live_badge {
        return PremiereState {
            live_now: true,
            is_premiere: is_premiere_text(lockup.badge_text, true, labels),
            ..Default::default()
        };
    }
    // The translated "Upcoming" badge replaces the duration, and a date
    // replaces the publication time
    let is_upcoming = lockup
        .badge_text
        .is_some_and(|text| text.eq_ignore_ascii_case("upcoming"))
        || (lockup.content_type == "VIDEO"
            && lockup.badge_count > 0
            && !is_duration_badge(lockup.badge_text)
            && !lockup.has_publish_time_text
            && lockup.parsed_date_ms.is_some());
    if !is_upcoming {
        return PremiereState::default();
    }
    PremiereState {
        is_upcoming: true,
        is_premiere: lockup
            .metadata_parts
            .iter()
            .any(|part| is_premiere_text(Some(part), false, labels)),
        premiere_date_ms: lockup.parsed_date_ms,
        ..Default::default()
    }
}

fn is_duration_badge(text: Option<&str>) -> bool {
    // DURATION_BADGE_REGEX = /^[\d:,]+$/
    text.is_some_and(|text| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || c == ':' || c == ',')
    })
}

/// A search result reduced to the fields `parseLocalListVideo` reads for
/// premieres. Unlike a stream, a premiere is an upload, which has a
/// duration before it starts, in any language.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchPremiere<'a> {
    pub is_premiere_flag: bool,
    pub is_upcoming_flag: bool,
    pub length_text: Option<&'a str>,
    pub has_upcoming_event: bool,
    pub has_live_now_badge: bool,
}

pub fn search_premiere_state(video: &SearchPremiere) -> PremiereState {
    let is_premiere = video.is_premiere_flag
        || (video.length_text.is_some_and(|text| !text.is_empty())
            && (video.has_upcoming_event || video.has_live_now_badge));
    PremiereState {
        live_now: video.has_live_now_badge,
        is_upcoming: video.is_upcoming_flag || is_premiere,
        is_premiere,
        premiere_date_ms: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // new Date(2026, 11, 2, 3) as a timestamp stand-in from the caller
    const PREMIERE_DATE: i64 = 1_796_173_200_000;

    fn channel_lockup<'a>(badge: &'a str, part: &'a str) -> PremiereLockup<'a> {
        PremiereLockup {
            content_type: "VIDEO",
            badge_text: Some(badge),
            badge_count: 1,
            metadata_parts: vec![part],
            parsed_date_ms: Some(PREMIERE_DATE),
            ..Default::default()
        }
    }

    #[test]
    fn tells_an_upcoming_premiere_from_a_stream_in_lockups() {
        let cases: [(&[PremiereLabels], &str, &str, bool); 6] = [
            (&[], "Upcoming", "Premieres 12/2/26, 3:00 AM", true),
            (&[], "Upcoming", "Scheduled for 12/2/26, 3:00 AM", false),
            (
                &[PremiereLabels {
                    upcoming_prefix: "Fecha de estreno: ",
                    upcoming_suffix: "",
                    live: "ESTRENO",
                }],
                "Próximamente",
                "Fecha de estreno: 2/12/26, 3:00",
                true,
            ),
            (
                &[PremiereLabels {
                    upcoming_prefix: "Fecha de estreno: ",
                    upcoming_suffix: "",
                    live: "ESTRENO",
                }],
                "Próximamente",
                "Programado para el 2/12/26, 3:00",
                false,
            ),
            // The words follow the date
            (
                &[PremiereLabels {
                    upcoming_prefix: "",
                    upcoming_suffix: "にプレミア公開",
                    live: "プレミア公開",
                }],
                "近日公開",
                "2026/12/02 3:00にプレミア公開",
                true,
            ),
            (
                &[PremiereLabels {
                    upcoming_prefix: "",
                    upcoming_suffix: "にプレミア公開",
                    live: "プレミア公開",
                }],
                "近日公開",
                "2026/12/02 3:00 に公開予定",
                false,
            ),
        ];
        for (labels, badge, part, is_premiere) in cases {
            let state = lockup_premiere_state(&channel_lockup(badge, part), labels);
            assert!(state.is_upcoming, "{part}");
            assert_eq!(state.is_premiere, is_premiere, "{part}");
            assert_eq!(state.premiere_date_ms, Some(PREMIERE_DATE));
        }
    }

    #[test]
    fn tells_a_live_premiere_from_a_stream_by_its_badge() {
        let spanish = [PremiereLabels {
            upcoming_prefix: "Fecha de estreno: ",
            upcoming_suffix: "",
            live: "ESTRENO",
        }];
        for (labels, badge, is_premiere) in [
            (&spanish[..], "ESTRENO", true),
            (&spanish[..], "EN DIRECTO", false),
            (&[][..], "PREMIERE", true),
        ] {
            let mut lockup = channel_lockup(badge, "35 watching");
            lockup.badge_style = Some("THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE");
            let state = lockup_premiere_state(&lockup, labels);
            assert!(state.live_now, "{badge}");
            assert_eq!(state.is_premiere, is_premiere, "{badge}");
        }
    }

    #[test]
    fn tells_premieres_in_search_results_by_their_duration() {
        let upcoming = SearchPremiere {
            has_upcoming_event: true,
            ..Default::default()
        };
        let premiere = search_premiere_state(&SearchPremiere {
            length_text: Some("24:22"),
            ..upcoming
        });
        assert!(premiere.is_upcoming);
        assert!(premiere.is_premiere);
        let stream = search_premiere_state(&upcoming);
        assert!(!stream.is_premiere);

        let live = SearchPremiere {
            has_live_now_badge: true,
            length_text: Some("43:07"),
            ..Default::default()
        };
        assert!(search_premiere_state(&live).is_premiere);
        assert!(
            !search_premiere_state(&SearchPremiere {
                length_text: None,
                ..live
            })
            .is_premiere
        );
    }
}
