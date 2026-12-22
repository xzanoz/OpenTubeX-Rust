//! Port of the pure decisions in
//! `src/renderer/components/DownloadStatusText/DownloadStatusText.vue`.
//!
//! Caller boundary: rendering the spans and the `DownloadActivityTime`
//! element (see `download_activity_time`) stays with the caller. This
//! module holds how the status text splits into parts, what each part
//! renders as, and when the counting-up time joins it. Splitting keeps
//! line breaks between parts only, so a narrow line breaks at the same
//! place while the percentage, speed, and times change.

/// Class of each part span, and of the activity time beside them.
pub const PART_CLASS: &str = "downloadStatusPart";
/// Separator the `text` prop joins its parts with, and the split point.
pub const SEPARATOR: &str = " • ";
/// Default `textHidden` prop.
pub const DEFAULT_TEXT_HIDDEN: bool = false;

/// The parts of `text`, `text.split(' • ')`. An empty text is one
/// empty part, and a trailing separator leaves an empty last part,
/// exactly as in JavaScript.
pub fn parts(text: &str) -> Vec<&str> {
    text.split(SEPARATOR).collect()
}

/// What renders before the part at `index`: a space between parts,
/// nothing before the first.
pub fn separator_before(index: usize) -> &'static str {
    if index > 0 {
        " "
    } else {
        ""
    }
}

/// What the part at `index` renders as: itself first, then each later
/// part behind its bullet.
pub fn rendered_part(index: usize, part: &str) -> String {
    if index > 0 {
        format!("• {part}")
    } else {
        part.to_string()
    }
}

/// The whole status text as rendered, separators and bullets included.
/// For a text built from parts this reproduces the original string.
pub fn rendered_text(text: &str) -> String {
    parts(text)
        .iter()
        .enumerate()
        .map(|(index, part)| separator_before(index).to_owned() + &rendered_part(index, part))
        .collect()
}

/// The `aria-hidden` value of the text span: `true` hides the text,
/// but not the time, from assistive technology, such as when a
/// progress bar announces it; otherwise the attribute is absent, the
/// JavaScript `undefined`.
pub fn aria_hidden(text_hidden: bool) -> Option<&'static str> {
    text_hidden.then_some("true")
}

/// Whether the activity time shows: `since !== null`, so any
/// timestamp shows it, `NaN` included, and only the `null` default
/// hides it. A space precedes it in the template.
pub fn shows_activity_time(since_ms: Option<f64>) -> bool {
    since_ms.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitting_matches_javascript() {
        assert_eq!(parts(""), [""]);
        assert_eq!(parts("Downloading"), ["Downloading"]);
        assert_eq!(
            parts("50% • 2 MB/s • 1:00 left"),
            ["50%", "2 MB/s", "1:00 left"]
        );
        assert_eq!(parts("50% • "), ["50%", ""]);
        assert_eq!(parts(" • "), ["", ""]);
        // The separator needs its spaces on both sides.
        assert_eq!(parts("a •• b"), ["a •• b"]);
        assert_eq!(parts("a•b"), ["a•b"]);
    }

    #[test]
    fn rendered_text_round_trips() {
        for text in ["", "Downloading", "50% • 2 MB/s", "50% • ", " • "] {
            assert_eq!(rendered_text(text), text, "{text:?}");
        }
        assert_eq!(separator_before(0), "");
        assert_eq!(separator_before(1), " ");
        assert_eq!(rendered_part(0, "50%"), "50%");
        assert_eq!(rendered_part(2, "1:00 left"), "• 1:00 left");
    }

    #[test]
    fn aria_hidden_and_activity_time_follow_the_props() {
        assert_eq!(aria_hidden(true), Some("true"));
        assert_eq!(aria_hidden(DEFAULT_TEXT_HIDDEN), None);
        assert!(shows_activity_time(Some(1_000.0)));
        assert!(shows_activity_time(Some(f64::NAN)));
        assert!(!shows_activity_time(None));
    }
}
