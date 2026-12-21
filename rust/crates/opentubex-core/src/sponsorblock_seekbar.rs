//! Port of `src/renderer/helpers/player/sponsorBlockSeekBar.js`.
//! Tests mirror `tests/unit/sponsorblock-seekbar.test.mjs`.
//! The caller owns the DOM: it checks for the marker container/markers,
//! passes the seekbar's `background` style here, and applies the returned
//! `--sponsorblock-played`/`-buffered-start`/`-buffered-end` values.

#[derive(Debug, Clone, Copy)]
pub struct SponsorBlockSegment<'a> {
    pub category: &'a str,
    pub action_type: Option<&'a str>,
    pub start_time: f64,
    pub end_time: f64,
}

/// The topmost SponsorBlock marker at a seekbar time. Markers later in the
/// array are painted above earlier markers.
pub fn find_sponsor_block_seek_bar_segment<'a>(
    segments: &'a [SponsorBlockSegment<'a>],
    hover_time: f64,
    seconds_per_pixel: f64,
) -> Option<&'a SponsorBlockSegment<'a>> {
    let point_tolerance = seconds_per_pixel.max(0.5);
    segments.iter().rev().find(|segment| {
        if segment.action_type == Some("poi") || segment.category == "poi_highlight" {
            (hover_time - segment.start_time).abs() <= point_tolerance
        } else {
            hover_time >= segment.start_time && hover_time <= segment.end_time
        }
    })
}

/// Played, buffered-start and buffered-end stops of a painted seekbar
/// background, as the exact percentage strings Shaka wrote. Shaka paints
/// six stops: buffer start twice, playhead twice, buffer end twice. The
/// hidden Shorts bar uses the same boundaries with a leading 0% stop.
pub fn parse_sponsor_block_seek_bar_stops(background: &str) -> Option<[String; 3]> {
    let stops = percentage_stops(background);
    if stops.len() != 6 {
        return None;
    }
    Some([stops[2].clone(), stops[0].clone(), stops[4].clone()])
}

/// Numbers matching `-?\d+(\.\d+)?` immediately before a `%`, in order.
fn percentage_stops(background: &str) -> Vec<String> {
    let bytes = background.as_bytes();
    let mut stops = Vec::new();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'%' {
            continue;
        }
        let mut start = index;
        while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
            start -= 1;
        }
        if start > 0 && bytes[start - 1] == b'-' {
            start -= 1;
        }
        let stop = &background[start..index];
        let unsigned = stop.strip_prefix('-').unwrap_or(stop);
        let (integer, fraction) = match unsigned.split_once('.') {
            Some((integer, fraction)) => (integer, Some(fraction)),
            None => (unsigned, None),
        };
        if !integer.is_empty()
            && integer.bytes().all(|byte| byte.is_ascii_digit())
            && fraction.is_none_or(|fraction| {
                !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit())
            })
        {
            stops.push(stop.to_owned());
        }
    }
    stops
}

/// Reuse Shaka's painted positions so markers follow buffering, pending
/// seeks and gesture previews without duplicating its seekbar state. One
/// instance per marker container (the JS `WeakMap` entry); `update` returns
/// the values to set only when they changed.
#[derive(Debug, Default)]
pub struct SponsorBlockSeekBarState {
    last: Option<[String; 3]>,
}

impl SponsorBlockSeekBarState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, background: &str) -> Option<[String; 3]> {
        let stops = parse_sponsor_block_seek_bar_stops(background)?;
        if self.last.as_ref() == Some(&stops) {
            return None;
        }
        self.last = Some(stops.clone());
        Some(stops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn background(stops: &[&str]) -> String {
        let colors = [
            "var(--seekbar-played-color, var(--primary-color))",
            "rgba(255, 255, 255, 0.54)",
            "rgba(255, 255, 255, 0.3)",
        ];
        let parts: Vec<String> = stops
            .iter()
            .enumerate()
            .map(|(index, stop)| format!("{} {stop}%", colors[index / 2]))
            .collect();
        format!("linear-gradient(to right, {})", parts.join(", "))
    }

    #[test]
    fn marker_state_follows_native_seekbar_stops() {
        // Including collapsed pending seeks and Shorts.
        for (stops, expected) in [
            (
                ["0", "0", "23.3333", "23.3333", "43.3333", "43.3333"],
                ["23.3333", "0", "43.3333"],
            ),
            (["30", "30", "20", "20", "50", "50"], ["20", "30", "50"]),
            (["60", "60", "60", "60", "60", "60"], ["60", "60", "60"]),
            (
                ["0", "23.3333", "23.3333", "43.3333", "43.3333", "100"],
                ["23.3333", "0", "43.3333"],
            ),
        ] {
            let mut state = SponsorBlockSeekBarState::new();
            assert_eq!(
                state.update(&background(&stops)),
                Some(expected.map(str::to_owned))
            );
            // Unchanged stops are not written again.
            assert_eq!(state.update(&background(&stops)), None);
        }
    }

    #[test]
    fn an_unpainted_seekbar_does_not_replace_existing_marker_state() {
        let mut state = SponsorBlockSeekBarState::new();
        assert_eq!(state.update(""), None);
    }

    #[test]
    fn topmost_marker_wins_and_points_use_a_tolerance() {
        let segments = [
            SponsorBlockSegment {
                category: "sponsor",
                action_type: Some("skip"),
                start_time: 10.0,
                end_time: 20.0,
            },
            SponsorBlockSegment {
                category: "poi_highlight",
                action_type: None,
                start_time: 15.0,
                end_time: 15.0,
            },
        ];
        assert_eq!(
            find_sponsor_block_seek_bar_segment(&segments, 15.4, 0.1)
                .map(|segment| segment.category),
            Some("poi_highlight")
        );
        assert_eq!(
            find_sponsor_block_seek_bar_segment(&segments, 12.0, 0.1)
                .map(|segment| segment.category),
            Some("sponsor")
        );
        assert!(find_sponsor_block_seek_bar_segment(&segments, 21.0, 0.1).is_none());
        // A wider pixel widens the point tolerance past the 0.5s floor.
        assert!(find_sponsor_block_seek_bar_segment(&segments, 16.5, 2.0).is_some());
    }
}
