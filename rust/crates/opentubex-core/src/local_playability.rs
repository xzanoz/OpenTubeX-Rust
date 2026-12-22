//! Playability decisions of `src/renderer/helpers/api/local.js`
//! (`getPlayabilitySubreason`, `isRegionRestrictedPlayability`,
//! `getPaidContentAvailability`, and `extractTotalAdTimeMilliseconds`),
//! with `getPlayabilityReasonText` and `isRegionRestrictedReason` inlined
//! from `src/removedVideos.js` (also ported in `playlist_dead_videos`).
//!
//! Caller boundary: youtubei.js nodes and raw `/player` JSON are reduced
//! to the text fields these functions read; fetching the English
//! playability status (`useEnglishPlayabilityReason`) stays with the
//! caller. A field that is missing or not a string is `None`.
//!
//! No JavaScript unit test covers these helpers directly (the
//! local-video-loading test drives them through the whole module), so the
//! tests below follow the branches of the source.

/// The explanation below the reason, from either kind of error screen:
/// the subreason text first, then the content description.
pub fn playability_subreason<'a>(
    subreason_text: Option<&'a str>,
    content_description_text: Option<&'a str>,
) -> Option<&'a str> {
    match subreason_text {
        Some(text) if !text.is_empty() => Some(text),
        _ => content_description_text.filter(|text| !text.is_empty()),
    }
}

/// The texts of a raw `playabilityStatus` that say why a video can't
/// play, in source order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayabilityReason<'a> {
    pub reason: Option<&'a str>,
    pub error_reason_simple_text: Option<&'a str>,
    pub error_reason_runs: &'a [&'a str],
    pub error_subreason_simple_text: Option<&'a str>,
    pub error_subreason_runs: &'a [&'a str],
    pub interstitial_title: Option<&'a str>,
    pub interstitial_description: Option<&'a str>,
}

pub fn playability_reason_text(reason: &PlayabilityReason) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(text) = reason.reason {
        parts.push(text);
    }
    if let Some(text) = reason.error_reason_simple_text {
        parts.push(text);
    }
    parts.extend(reason.error_reason_runs.iter().copied());
    if let Some(text) = reason.error_subreason_simple_text {
        parts.push(text);
    }
    parts.extend(reason.error_subreason_runs.iter().copied());
    if let Some(text) = reason.interstitial_title {
        parts.push(text);
    }
    if let Some(text) = reason.interstitial_description {
        parts.push(text);
    }
    parts.join(" ")
}

fn is_word_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether `phrase` occurs in `text` case-insensitively on word
/// boundaries, as the source's `\b...\b` regular expressions read it.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    let text = text.to_lowercase();
    let phrase = phrase.to_lowercase();
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = text[start..].find(&phrase) {
        let begin = start + found;
        let end = begin + phrase.len();
        let before_ok = begin == 0 || !is_word_char(bytes[begin - 1]);
        let after_ok = end == bytes.len() || !is_word_char(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        start = begin + 1;
    }
    false
}

/// Whether a reason says the video is blocked in the viewer's country.
pub fn is_region_restricted_reason(reason: &str) -> bool {
    ["in your country", "in your region", "in your location"]
        .iter()
        .any(|phrase| contains_phrase(reason, phrase))
}

/// Whether the uploader or a rights holder blocked the video in the
/// viewer's country.
pub fn is_region_restricted_playability(status: Option<&str>, reason: &PlayabilityReason) -> bool {
    status == Some("UNPLAYABLE") && is_region_restricted_reason(&playability_reason_text(reason))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaidContentAvailability {
    Offered,
    NotOffered,
    Unknown,
}

/// Whether an unplayable video is one YouTube sells or rents.
/// `english_reason` is the English playability reason text, or `None`
/// when it is unknown; YouTube only offers each listing in some
/// countries, and elsewhere just calls it unavailable.
pub fn paid_content_availability(
    status: Option<&str>,
    has_ypc_metadata: bool,
    english_reason: Option<&str>,
) -> Option<PaidContentAvailability> {
    if status != Some("UNPLAYABLE") || !has_ypc_metadata {
        return None;
    }
    match english_reason {
        None => Some(PaidContentAvailability::Unknown),
        Some(reason) if contains_phrase(reason, "requires payment") => {
            Some(PaidContentAvailability::Offered)
        }
        Some(_) => Some(PaidContentAvailability::NotOffered),
    }
}

/// One preroll ad renderer reduced to the fields the total reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PrerollAd<'a> {
    /// `adSlotRenderer.adSlotMetadata.triggerEvent`, for ad slots.
    pub trigger_event: Option<&'a str>,
    /// `adPlacementRenderer.config.adPlacementConfig.kind`, for placements.
    pub placement_kind: Option<&'a str>,
    pub skip_offset_milliseconds: Option<f64>,
    pub player_vars: Option<&'a str>,
}

fn ad_length_milliseconds(ad: &PrerollAd) -> f64 {
    if let Some(skip) = ad.skip_offset_milliseconds {
        return skip;
    }
    if let Some(vars) = ad.player_vars {
        if let Some(start) = vars.find("length_seconds=") {
            let rest = &vars[start + "length_seconds=".len()..];
            let number: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(seconds) = number.parse::<f64>() {
                return seconds * 1000.0;
            }
        }
    }
    0.0
}

/// Total preroll time: the WEB client's ad slots before content plus the
/// TV client's start placements.
pub fn total_ad_time_milliseconds(ad_slots: &[PrerollAd], ad_placements: &[PrerollAd]) -> f64 {
    let mut total = 0.0;
    for ad in ad_slots
        .iter()
        .filter(|ad| ad.trigger_event == Some("SLOT_TRIGGER_EVENT_BEFORE_CONTENT"))
    {
        total += ad_length_milliseconds(ad);
    }
    for ad in ad_placements
        .iter()
        .filter(|ad| ad.placement_kind == Some("AD_PLACEMENT_KIND_START"))
    {
        total += ad_length_milliseconds(ad);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subreason_prefers_subreason_then_description() {
        assert_eq!(
            playability_subreason(
                Some("The uploader has not made this video available in your country"),
                Some("other")
            ),
            Some("The uploader has not made this video available in your country")
        );
        assert_eq!(playability_subreason(None, Some("desc")), Some("desc"));
        assert_eq!(playability_subreason(Some(""), Some("desc")), Some("desc"));
        assert_eq!(playability_subreason(None, None), None);
        assert_eq!(playability_subreason(Some(""), Some("")), None);
    }

    #[test]
    fn reason_text_joins_present_fields_in_order() {
        let reason = PlayabilityReason {
            reason: Some("Video unavailable"),
            error_reason_runs: &["This video is", "private"],
            interstitial_description: Some("Sign in"),
            ..Default::default()
        };
        assert_eq!(
            playability_reason_text(&reason),
            "Video unavailable This video is private Sign in"
        );
        assert_eq!(playability_reason_text(&PlayabilityReason::default()), "");
    }

    #[test]
    fn region_restricted_reasons() {
        assert!(is_region_restricted_reason(
            "The uploader has not made this video available in your country"
        ));
        assert!(is_region_restricted_reason("not available IN YOUR REGION."));
        assert!(is_region_restricted_reason("blocked in your location"));
        assert!(!is_region_restricted_reason("Private video"));
        assert!(!is_region_restricted_reason("in your countries"));
        let reason = PlayabilityReason {
            reason: Some("available in your country"),
            ..Default::default()
        };
        assert!(is_region_restricted_playability(
            Some("UNPLAYABLE"),
            &reason
        ));
        assert!(!is_region_restricted_playability(Some("OK"), &reason));
        assert!(!is_region_restricted_playability(None, &reason));
    }

    #[test]
    fn paid_content_availability_branches() {
        assert_eq!(paid_content_availability(Some("OK"), true, None), None);
        assert_eq!(
            paid_content_availability(Some("UNPLAYABLE"), false, None),
            None
        );
        assert_eq!(
            paid_content_availability(Some("UNPLAYABLE"), true, None),
            Some(PaidContentAvailability::Unknown)
        );
        assert_eq!(
            paid_content_availability(
                Some("UNPLAYABLE"),
                true,
                Some("This video requires payment to watch")
            ),
            Some(PaidContentAvailability::Offered)
        );
        assert_eq!(
            paid_content_availability(Some("UNPLAYABLE"), true, Some("Video unavailable")),
            Some(PaidContentAvailability::NotOffered)
        );
    }

    #[test]
    fn total_ad_time_slots_and_placements() {
        let slots = [
            PrerollAd {
                trigger_event: Some("SLOT_TRIGGER_EVENT_BEFORE_CONTENT"),
                skip_offset_milliseconds: Some(5000.0),
                ..Default::default()
            },
            PrerollAd {
                trigger_event: Some("SLOT_TRIGGER_EVENT_AFTER_CONTENT"),
                skip_offset_milliseconds: Some(9000.0),
                ..Default::default()
            },
            PrerollAd {
                trigger_event: Some("SLOT_TRIGGER_EVENT_BEFORE_CONTENT"),
                player_vars: Some("length_seconds=12.5&foo=bar"),
                ..Default::default()
            },
        ];
        let placements = [
            PrerollAd {
                placement_kind: Some("AD_PLACEMENT_KIND_START"),
                skip_offset_milliseconds: Some(3000.0),
                ..Default::default()
            },
            PrerollAd {
                placement_kind: Some("AD_PLACEMENT_KIND_END"),
                skip_offset_milliseconds: Some(7000.0),
                ..Default::default()
            },
            PrerollAd {
                placement_kind: Some("AD_PLACEMENT_KIND_START"),
                ..Default::default()
            },
        ];
        assert_eq!(total_ad_time_milliseconds(&slots, &placements), 20_500.0);
        assert_eq!(total_ad_time_milliseconds(&[], &[]), 0.0);
    }
}
