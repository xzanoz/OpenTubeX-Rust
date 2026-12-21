//! Port of `src/renderer/helpers/player/secondary-captions.js`.
//! Tests mirror `tests/unit/secondary-captions.test.mjs`.

#[derive(Debug, Clone, Default)]
pub struct SecondaryCaptionCue<'a> {
    pub start_time: f64,
    pub end_time: f64,
    pub payload: &'a str,
    pub line_break: bool,
    pub nested_cues: Vec<SecondaryCaptionCue<'a>>,
}

fn is_cue_active(cue: &SecondaryCaptionCue<'_>, time: f64) -> bool {
    cue.start_time <= time && time < cue.end_time
}

/// Flattens a parsed caption cue, including styled nested cues, into plain
/// text. Nested cues with their own timing (karaoke-style word timestamps)
/// only count while they are active.
pub fn get_cue_text(cue: &SecondaryCaptionCue<'_>, time: f64) -> String {
    if cue.line_break {
        return "\n".to_owned();
    }
    let mut text = cue.payload.to_owned();
    for nested in cue
        .nested_cues
        .iter()
        .filter(|nested| is_cue_active(nested, time))
    {
        text.push_str(&get_cue_text(nested, time));
    }
    text
}

/// The text of every cue showing at the given time, one cue per line.
pub fn get_active_cue_text(cues: &[SecondaryCaptionCue<'_>], time: f64) -> String {
    cues.iter()
        .filter(|cue| is_cue_active(cue, time))
        .map(|cue| get_cue_text(cue, time).trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue<'a>(
        start_time: f64,
        end_time: f64,
        payload: &'a str,
        nested_cues: Vec<SecondaryCaptionCue<'a>>,
    ) -> SecondaryCaptionCue<'a> {
        SecondaryCaptionCue {
            start_time,
            end_time,
            payload,
            line_break: false,
            nested_cues,
        }
    }

    #[test]
    fn flattens_styled_cues_and_line_breaks_into_plain_text() {
        let cue = cue(
            0.0,
            1.0,
            "",
            vec![
                cue(0.0, 1.0, "Hello", vec![]),
                SecondaryCaptionCue {
                    line_break: true,
                    ..cue(0.0, 1.0, "", vec![])
                },
                cue(0.0, 1.0, "world", vec![]),
            ],
        );
        assert_eq!(get_cue_text(&cue, 0.5), "Hello\nworld");
    }

    #[test]
    fn shows_timed_nested_cues_only_while_they_are_active() {
        let cue = cue(
            0.0,
            3.0,
            "",
            vec![
                cue(0.0, 3.0, "one ", vec![]),
                cue(1.0, 3.0, "two ", vec![]),
                cue(2.0, 3.0, "three", vec![]),
            ],
        );
        assert_eq!(get_active_cue_text(&[cue.clone()], 0.5), "one");
        assert_eq!(get_active_cue_text(&[cue.clone()], 1.5), "one two");
        assert_eq!(get_active_cue_text(&[cue], 2.5), "one two three");
    }

    #[test]
    fn shows_only_the_cues_active_at_the_current_time() {
        let cues = [
            cue(0.0, 2.0, "first", vec![]),
            cue(1.0, 3.0, " second ", vec![]),
            cue(3.0, 4.0, "third", vec![]),
            cue(1.0, 2.0, "   ", vec![]),
        ];
        assert_eq!(get_active_cue_text(&cues, 0.0), "first");
        assert_eq!(get_active_cue_text(&cues, 1.5), "first\nsecond");
        // End times are exclusive, so back-to-back cues never show together.
        assert_eq!(get_active_cue_text(&cues, 3.0), "third");
        assert_eq!(get_active_cue_text(&cues, 4.0), "");
    }
}
