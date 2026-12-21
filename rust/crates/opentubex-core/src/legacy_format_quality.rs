//! Port of `src/renderer/helpers/player/legacyFormats.js`.
//! The unit tests below mirror `tests/unit/legacy-format-quality.test.mjs`.
//! The `dimensions` closure stands in for reading `width`/`height`/`bitrate`
//! off each JavaScript format object, so callers keep their own format type.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyFormat {
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub bitrate: Option<i64>,
}

/// The quality of a legacy format: the width of portrait videos and the
/// height of everything else. Some extractors, such as yt-dlp's Twitch
/// clips, only report a height, so a missing width never makes a video
/// portrait. `None` when the format has no dimensions.
pub fn legacy_format_resolution(first: Option<LegacyFormat>, format: LegacyFormat) -> Option<i64> {
    let is_portrait = matches!(first, Some(first)
        if first.width.is_some() && first.height.is_some() && first.height > first.width);
    if is_portrait {
        format.width.or(format.height)
    } else {
        format.height.or(format.width)
    }
}

/// Picks the legacy format that matches the preferred quality the closest.
/// The legacy formats usually top out at 360p, so the preferred quality is
/// often unavailable; in that case the highest quality below it is used.
/// `None` for an empty list, where JavaScript returns `undefined`.
pub fn find_legacy_format_for_quality<T>(
    formats: &[T],
    preferred_quality: i64,
    dimensions: impl Fn(&T) -> LegacyFormat,
) -> Option<&T> {
    let first = formats.first().map(&dimensions);
    let resolution_of = |format: &T| legacy_format_resolution(first, dimensions(format));
    // A format without dimensions only counts when no format has them.
    let known: Vec<&T> = formats
        .iter()
        .filter(|format| resolution_of(format).is_some())
        .collect();
    let candidates: Vec<&T> = if known.is_empty() {
        formats.iter().collect()
    } else {
        known
    };
    let resolution = |format: &T| resolution_of(format).unwrap_or(0);
    let bitrate = |format: &T| dimensions(format).bitrate.unwrap_or(0);

    if let Some(exact) = candidates
        .iter()
        .find(|format| resolution(format) == preferred_quality)
    {
        return Some(exact);
    }
    // Highest quality below the preferred one, the first listed of equal
    // ones: `max_by_key` returns the last maximum, so scan in reverse.
    if let Some(lower) = candidates
        .iter()
        .rev()
        .filter(|format| resolution(format) < preferred_quality)
        .max_by_key(|format| (resolution(format), bitrate(format)))
    {
        return Some(lower);
    }
    // Everything is above the preferred quality, so use the lowest one.
    candidates
        .iter()
        .rev()
        .min_by_key(|format| (resolution(format), bitrate(format)))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Format {
        width: Option<i64>,
        height: Option<i64>,
        bitrate: Option<i64>,
        itag: Option<i64>,
    }

    const fn format(width: Option<i64>, height: Option<i64>, bitrate: Option<i64>) -> Format {
        Format {
            width,
            height,
            bitrate,
            itag: None,
        }
    }

    const LANDSCAPE: [Format; 3] = [
        format(Some(640), Some(360), Some(500_000)),
        format(Some(426), Some(240), Some(250_000)),
        format(Some(256), Some(144), Some(100_000)),
    ];
    const PORTRAIT: [Format; 2] = [
        format(Some(360), Some(640), Some(500_000)),
        format(Some(240), Some(426), Some(250_000)),
    ];

    fn find(formats: &[Format], quality: i64) -> &Format {
        find_legacy_format_for_quality(formats, quality, |format| LegacyFormat {
            width: format.width,
            height: format.height,
            bitrate: format.bitrate,
        })
        .unwrap()
    }

    #[test]
    fn highest_legacy_format_below_the_preferred_quality_is_used() {
        assert_eq!(find(&LANDSCAPE, 1080).height, Some(360));
        assert_eq!(find(&LANDSCAPE, 240).height, Some(240));
        assert_eq!(find(&LANDSCAPE, 200).height, Some(144));
    }

    #[test]
    fn first_of_equal_legacy_formats_is_used() {
        // Invidious lists a WebM and an MP4 360p format with the same bitrate.
        let formats = [
            Format {
                itag: Some(43),
                ..format(Some(640), Some(360), Some(200_000))
            },
            Format {
                itag: Some(18),
                ..format(Some(640), Some(360), Some(200_000))
            },
        ];
        assert_eq!(find(&formats, 1080).itag, Some(43));
    }

    #[test]
    fn lowest_legacy_format_is_used_when_all_are_above_the_preferred_quality() {
        assert_eq!(find(&LANDSCAPE, 100).height, Some(144));
    }

    #[test]
    fn portrait_videos_are_matched_on_their_width() {
        assert_eq!(find(&PORTRAIT, 240).width, Some(240));
        assert_eq!(find(&PORTRAIT, 1080).width, Some(360));
    }

    #[test]
    fn formats_without_a_width_or_bitrate_are_matched_on_their_height() {
        // Twitch clips list progressive formats from lowest to highest with
        // only a height.
        let formats: Vec<Format> = [360, 480, 720, 1080]
            .iter()
            .map(|height| format(None, Some(*height), None))
            .collect();
        assert_eq!(find(&formats, 1080).height, Some(1080));
        assert_eq!(find(&formats, 900).height, Some(720));
        assert_eq!(find(&formats, 240).height, Some(360));
        // A format without dimensions is no match below the preferred quality.
        let mut with_unknown = formats;
        with_unknown.push(format(None, None, None));
        assert_eq!(find(&with_unknown, 240).height, Some(360));
    }
}
