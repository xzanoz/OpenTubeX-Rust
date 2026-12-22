//! Port of the pure decisions in
//! `src/renderer/components/WatchVideoChaptersPanel/WatchVideoChaptersPanel.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below follow the branches of the source.
//!
//! The caller owns i18n, rendering, the chapter list itself, and
//! `usePanelSize`, which supplies and persists the list size. This
//! module only carries the prop defaults, the panel's max-size style
//! variable, whether the note shows, and the events the panel
//! forwards.

/// Storage key the list size is persisted under.
pub const PANEL_SIZE_KEY: &str = "opentubex-chapters-panel-height";

/// i18n key for the close button's label and title.
pub const CLOSE_LABEL_KEY: &str = "Chapters.Close Chapters";

/// Smallest list size the resize handle allows.
pub const RESIZE_MIN: f64 = 90.0;

/// Header height added to the list size for the panel max size.
pub const HEADER_HEIGHT: f64 = 60.0;

/// The component's props, with the source defaults applied by
/// [`ChaptersPanelProps::new`]. Chapters and their thumbnails stay
/// caller-owned payloads.
#[derive(Clone, Debug, PartialEq)]
pub struct ChaptersPanelProps<C, T> {
    pub title: String,
    pub note: String,
    pub chapters: Vec<C>,
    pub current_chapter_index: i64,
    pub chapter_thumbnails: Vec<T>,
    pub fallback_thumbnail: String,
    pub looped_chapter_index: Option<i64>,
}

impl<C, T> ChaptersPanelProps<C, T> {
    /// Props with only the required fields set; the rest take the
    /// source defaults: empty note, no thumbnails, empty fallback
    /// thumbnail, and no looped chapter.
    pub fn new(title: String, chapters: Vec<C>, current_chapter_index: i64) -> Self {
        Self {
            title,
            note: String::new(),
            chapters,
            current_chapter_index,
            chapter_thumbnails: Vec::new(),
            fallback_thumbnail: String::new(),
            looped_chapter_index: None,
        }
    }

    /// Whether the note paragraph renders. The source tests the
    /// string for truthiness, so whitespace alone still shows.
    pub fn show_note(&self) -> bool {
        !self.note.is_empty()
    }
}

/// Events the panel emits: its own close, plus the chapter list's
/// events forwarded unchanged. Payloads stay caller-owned.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelEvent<E> {
    Close,
    CopyTimestamp(E),
    LoopChapter(E),
    TimestampEvent(E),
}

/// The `--sidebar-panel-max-block-size` style value for a list size,
/// or `None` when the source sets the variable to `null`. The source
/// tests the size for truthiness, so `0` and `NaN` clear the
/// variable while a negative size still produces a value.
pub fn max_block_size(list_size: Option<f64>) -> Option<String> {
    let size = list_size?;
    if size == 0.0 || size.is_nan() {
        return None;
    }
    Some(format!("{}px", js_number(size + HEADER_HEIGHT)))
}

/// Formats a number the way JavaScript string interpolation does for
/// the values a panel size can take: no trailing `.0`, `Infinity`
/// spelled out, and negative zero as `0`.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{value:.0}");
    }
    format!("{value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_source() {
        let props: ChaptersPanelProps<&str, &str> =
            ChaptersPanelProps::new("Chapters".to_string(), vec!["a", "b"], 1);
        assert_eq!(props.note, "");
        assert!(props.chapter_thumbnails.is_empty());
        assert_eq!(props.fallback_thumbnail, "");
        assert_eq!(props.looped_chapter_index, None);
        assert!(!props.show_note());
    }

    #[test]
    fn a_note_shows_unless_it_is_empty() {
        let mut props: ChaptersPanelProps<u8, u8> =
            ChaptersPanelProps::new("Chapters".to_string(), Vec::new(), 0);
        props.note = "Looping".to_string();
        assert!(props.show_note());
        props.note = " ".to_string();
        assert!(props.show_note());
    }

    #[test]
    fn max_block_size_adds_the_header_height() {
        assert_eq!(max_block_size(Some(240.0)).as_deref(), Some("300px"));
        assert_eq!(max_block_size(Some(90.5)).as_deref(), Some("150.5px"));
    }

    #[test]
    fn falsy_list_sizes_clear_the_variable() {
        assert_eq!(max_block_size(None), None);
        assert_eq!(max_block_size(Some(0.0)), None);
        assert_eq!(max_block_size(Some(-0.0)), None);
        assert_eq!(max_block_size(Some(f64::NAN)), None);
    }

    #[test]
    fn truthy_edge_sizes_still_format() {
        assert_eq!(max_block_size(Some(-60.0)).as_deref(), Some("0px"));
        assert_eq!(max_block_size(Some(-90.0)).as_deref(), Some("-30px"));
        assert_eq!(
            max_block_size(Some(f64::INFINITY)).as_deref(),
            Some("Infinitypx")
        );
        assert_eq!(
            max_block_size(Some(f64::NEG_INFINITY)).as_deref(),
            Some("-Infinitypx")
        );
    }

    #[test]
    fn events_and_constants_match_the_source() {
        assert_eq!(PANEL_SIZE_KEY, "opentubex-chapters-panel-height");
        assert_eq!(CLOSE_LABEL_KEY, "Chapters.Close Chapters");
        assert_eq!(RESIZE_MIN, 90.0);
        assert_eq!(PanelEvent::Close::<u8>, PanelEvent::Close);
        assert_eq!(PanelEvent::LoopChapter(3), PanelEvent::LoopChapter(3));
        assert_ne!(PanelEvent::CopyTimestamp(3), PanelEvent::TimestampEvent(3));
    }
}
