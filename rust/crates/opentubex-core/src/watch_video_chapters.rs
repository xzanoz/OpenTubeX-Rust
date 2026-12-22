//! Port of the pure decisions in
//! `src/renderer/components/WatchVideoChapters/WatchVideoChapters.vue`.
//!
//! Caller boundary: Vue rendering and reactivity, DOM measurement,
//! overlay scrollbars, `usePlaybackFollow`, visibility observation,
//! focus, i18n labels, and the centered-scroll math (already ported as
//! `chapter_scroll`) stay with the caller. This module carries the
//! thumbnail choice and style, compact mode, keyboard navigation,
//! scroll retry/adjustment decisions, and emitted-event values. There
//! is no JavaScript unit test for this component; tests follow the
//! source branches.

/// Scroll retries while the container is shorter than a row or has no
/// layout yet (`scrollToCurrentChapter` default).
pub const SCROLL_RETRY_ATTEMPTS: u32 = 5;
/// Fallback thumbnail aspect when a thumbnail carries no size.
pub const FALLBACK_THUMBNAIL_WIDTH: f64 = 16.0;
/// Fallback thumbnail aspect height.
pub const FALLBACK_THUMBNAIL_HEIGHT: f64 = 9.0;
/// Visibility observer root margin.
pub const VISIBILITY_ROOT_MARGIN: &str = "0% 0% 0% 0%";
/// Loop button icon.
pub const LOOP_ICON: (&str, &str) = ("fas", "retweet");
/// Copy-timestamp button icon.
pub const COPY_ICON: (&str, &str) = ("fas", "share-nodes");
/// i18n key for the loop button label.
pub const LOOP_LABEL_KEY: &str = "Chapters.Loop Chapter";
/// i18n key for the copy button label.
pub const COPY_LABEL_KEY: &str = "Chapters.Copy Timestamp Link";

/// A chapter thumbnail as the component reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thumbnail {
    pub url: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub image_width: Option<f64>,
    pub image_height: Option<f64>,
    pub position_x: Option<f64>,
    pub position_y: Option<f64>,
    pub sprite: bool,
}

impl Thumbnail {
    fn plain(url: &str) -> Self {
        Self {
            url: url.to_string(),
            width: None,
            height: None,
            image_width: None,
            image_height: None,
            position_x: None,
            position_y: None,
            sprite: false,
        }
    }
}

/// `chaptersWithThumbnails` choice for one chapter: its own thumbnail
/// when it has a URL, else the storyboard thumbnail at the same index,
/// else the fallback image at 16/9, else nothing.
pub fn display_thumbnail(
    chapter_thumbnail: Option<&Thumbnail>,
    storyboard_thumbnail: Option<&Thumbnail>,
    fallback_thumbnail: &str,
) -> Option<Thumbnail> {
    if let Some(thumbnail) = chapter_thumbnail.filter(|thumb| !thumb.url.is_empty()) {
        return Some(thumbnail.clone());
    }
    if let Some(thumbnail) = storyboard_thumbnail {
        return Some(thumbnail.clone());
    }
    if fallback_thumbnail.is_empty() {
        None
    } else {
        Some(Thumbnail {
            width: Some(FALLBACK_THUMBNAIL_WIDTH),
            height: Some(FALLBACK_THUMBNAIL_HEIGHT),
            ..Thumbnail::plain(fallback_thumbnail)
        })
    }
}

/// `compact`: no chapter shows a thumbnail.
pub fn is_compact(display_thumbnails: &[Option<Thumbnail>]) -> bool {
    !display_thumbnails.iter().any(Option::is_some)
}

/// The inline style `getThumbnailStyle` returns. Sprite fields are
/// present only for sprite thumbnails with a sheet size.
#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailStyle {
    pub aspect_ratio: String,
    pub background_image: String,
    pub background_position: Option<String>,
    pub background_size: Option<String>,
}

/// Builds the thumbnail style. Width/height default to 16/9 when
/// missing or zero (JS `||`). The URL is JSON-quoted inside `url(...)`
/// exactly as `JSON.stringify` leaves it. Sprite position is the
/// offset's share of the sheet range, 0 when the range is not
/// positive; size scales the sheet to the cell.
pub fn thumbnail_style(thumbnail: Option<&Thumbnail>) -> Option<ThumbnailStyle> {
    let thumbnail = thumbnail?;
    let width = thumbnail
        .width
        .filter(|width| *width != 0.0)
        .unwrap_or(FALLBACK_THUMBNAIL_WIDTH);
    let height = thumbnail
        .height
        .filter(|height| *height != 0.0)
        .unwrap_or(FALLBACK_THUMBNAIL_HEIGHT);
    let mut style = ThumbnailStyle {
        aspect_ratio: format!("{} / {}", js_number(width), js_number(height)),
        background_image: format!("url({})", json_string(&thumbnail.url)),
        background_position: None,
        background_size: None,
    };
    if thumbnail.sprite {
        if let (Some(image_width), Some(image_height)) = (
            thumbnail.image_width.filter(|w| *w != 0.0),
            thumbnail.image_height.filter(|h| *h != 0.0),
        ) {
            let horizontal_range = image_width - width;
            let vertical_range = image_height - height;
            let horizontal = if horizontal_range > 0.0 {
                thumbnail.position_x.unwrap_or(0.0) / horizontal_range * 100.0
            } else {
                0.0
            };
            let vertical = if vertical_range > 0.0 {
                thumbnail.position_y.unwrap_or(0.0) / vertical_range * 100.0
            } else {
                0.0
            };
            style.background_position = Some(format!(
                "{}% {}%",
                js_number(horizontal),
                js_number(vertical)
            ));
            style.background_size = Some(format!(
                "{}% {}%",
                js_number(image_width / width * 100.0),
                js_number(image_height / height * 100.0)
            ));
        }
    }
    Some(style)
}

/// Formats a number the way JS template strings do for the values
/// here: integers without a decimal point, others shortest-round-trip.
fn js_number(value: f64) -> String {
    if value == value.trunc() && value.is_finite() {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `JSON.stringify` for a string: quoted, with quotes, backslashes,
/// and control characters escaped.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Arrow-key direction in `navigateChapters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigateDirection {
    Up,
    Down,
}

/// The row `navigateChapters` focuses: from no focus, up goes to the
/// last row and down to the first; from a focused row it wraps around
/// both ends. `focused_index` is `None` for the JS `-1`. An empty
/// list yields `None` (the source would index `undefined`).
pub fn navigate_target(
    direction: NavigateDirection,
    focused_index: Option<usize>,
    row_count: usize,
) -> Option<usize> {
    if row_count == 0 {
        return None;
    }
    Some(match (direction, focused_index) {
        (NavigateDirection::Up, None) => row_count - 1,
        (NavigateDirection::Down, None) => 0,
        (NavigateDirection::Up, Some(index)) => (index + row_count - 1) % row_count,
        (NavigateDirection::Down, Some(index)) => (index + 1) % row_count,
    })
}

/// Whether the loop button renders at all: hidden when the looped
/// index prop is `null`, shown (with `-1` for none) otherwise.
pub fn loop_button_visible(looped_chapter_index: Option<i64>) -> bool {
    looped_chapter_index.is_some()
}

/// A chapter row's loop button state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopButton {
    pub active: bool,
    /// `aria-pressed` value.
    pub aria_pressed: &'static str,
}

pub fn loop_button(index: usize, looped_chapter_index: i64) -> LoopButton {
    let active = index as i64 == looped_chapter_index;
    LoopButton {
        active,
        aria_pressed: if active { "true" } else { "false" },
    }
}

/// `aria-current` on the seek button: `"true"` for the current
/// chapter, absent otherwise.
pub fn aria_current(index: usize, current_index: usize) -> Option<&'static str> {
    (index == current_index).then_some("true")
}

/// The `--panel-resize-size` style variable: set only when the sidebar
/// gave the list a size.
pub fn panel_resize_size(list_size: Option<f64>) -> Option<String> {
    list_size
        .filter(|size| *size != 0.0)
        .map(|size| format!("{}px", js_number(size)))
}

/// The content's `marginBlockEnd` sync space, set only when non-zero.
pub fn sync_space_margin(sync_space: f64) -> Option<String> {
    (sync_space != 0.0).then(|| format!("{}px", js_number(sync_space)))
}

/// The sync button shows while the list is not following playback.
pub fn sync_button_visible(following: bool) -> bool {
    !following
}

/// What `scrollToCurrentChapter` does next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollDecision {
    /// Not following, or container/row missing or unrendered.
    Skip,
    /// Container shorter than a row, or no centered offset yet:
    /// retry next frame with one fewer attempt.
    Retry { remaining_attempts: u32 },
    /// Scroll to this top; `smooth` is false for the first alignment
    /// and under reduced motion.
    Scroll { top: f64, smooth: bool },
}

/// Inputs to [`scroll_decision`], measured by the caller.
#[derive(Clone, Copy, Debug)]
pub struct ScrollInputs {
    pub following: bool,
    pub has_container: bool,
    pub has_current_item: bool,
    pub rendered: bool,
    pub container_height: f64,
    pub item_height: f64,
    pub remaining_attempts: u32,
    /// Centered offset from `chapter_scroll`, `None` when unlaid out.
    pub centered_top: Option<f64>,
    pub max_scroll_top: f64,
    pub scroll_height: f64,
    pub has_aligned: bool,
    pub reduced_motion: bool,
}

/// The `scrollToCurrentChapter` decision. A top at or past the rounded
/// maximum becomes the full scroll height so the browser clamps to
/// the real end at fractional UI scales.
pub fn scroll_decision(inputs: ScrollInputs) -> ScrollDecision {
    if !inputs.following || !inputs.has_container || !inputs.has_current_item || !inputs.rendered {
        return ScrollDecision::Skip;
    }
    if inputs.container_height < inputs.item_height && inputs.remaining_attempts > 0 {
        return ScrollDecision::Retry {
            remaining_attempts: inputs.remaining_attempts - 1,
        };
    }
    let Some(mut top) = inputs.centered_top else {
        return if inputs.remaining_attempts > 0 {
            ScrollDecision::Retry {
                remaining_attempts: inputs.remaining_attempts - 1,
            }
        } else {
            ScrollDecision::Skip
        };
    };
    if top >= inputs.max_scroll_top {
        top = inputs.scroll_height;
    }
    ScrollDecision::Scroll {
        top,
        smooth: inputs.has_aligned && !inputs.reduced_motion,
    }
}

/// Whether `scheduleScrollClamp`'s frame does work: the wrapper exists,
/// is rendered, and has height, and the content exists.
pub fn should_clamp_scroll(
    has_wrapper: bool,
    rendered: bool,
    client_height: f64,
    has_content: bool,
) -> bool {
    has_wrapper && rendered && client_height > 0.0 && has_content
}

/// After a clamp, a list that cannot scroll resumes following.
pub fn following_after_clamp(following: bool, can_scroll: bool) -> bool {
    following || !can_scroll
}

/// The `timestamp-event` / `copy-timestamp` payload: the chapter's
/// start seconds, when the index exists.
pub fn chapter_start_seconds(chapters_start_seconds: &[f64], index: usize) -> Option<f64> {
    chapters_start_seconds.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumb(url: &str) -> Thumbnail {
        Thumbnail::plain(url)
    }

    #[test]
    fn thumbnail_choice_order() {
        let own = thumb("https://a/own.jpg");
        let board = thumb("https://a/board.jpg");
        assert_eq!(
            display_thumbnail(Some(&own), Some(&board), "fb"),
            Some(own.clone())
        );
        let empty = thumb("");
        assert_eq!(
            display_thumbnail(Some(&empty), Some(&board), "fb"),
            Some(board)
        );
        let fallback = display_thumbnail(None, None, "https://a/fb.jpg").unwrap();
        assert_eq!(fallback.width, Some(16.0));
        assert_eq!(fallback.height, Some(9.0));
        assert_eq!(display_thumbnail(None, None, ""), None);
        assert!(is_compact(&[None, None]));
        assert!(!is_compact(&[None, Some(own)]));
    }

    #[test]
    fn thumbnail_styles_plain_and_sprite() {
        assert_eq!(thumbnail_style(None), None);
        let plain = thumbnail_style(Some(&thumb("https://a/x.jpg"))).unwrap();
        assert_eq!(plain.aspect_ratio, "16 / 9");
        assert_eq!(plain.background_image, "url(\"https://a/x.jpg\")");
        assert_eq!(plain.background_position, None);

        let sprite = Thumbnail {
            url: "https://a/sheet.jpg".to_string(),
            width: Some(160.0),
            height: Some(90.0),
            image_width: Some(480.0),
            image_height: Some(270.0),
            position_x: Some(160.0),
            position_y: Some(90.0),
            sprite: true,
        };
        let style = thumbnail_style(Some(&sprite)).unwrap();
        assert_eq!(style.aspect_ratio, "160 / 90");
        assert_eq!(style.background_position.as_deref(), Some("50% 50%"));
        assert_eq!(style.background_size.as_deref(), Some("300% 300%"));

        // A sheet no wider than the cell pins the position to 0.
        let tight = Thumbnail {
            image_width: Some(160.0),
            ..sprite
        };
        let style = thumbnail_style(Some(&tight)).unwrap();
        assert_eq!(style.background_position.as_deref(), Some("0% 50%"));
    }

    #[test]
    fn navigation_wraps() {
        assert_eq!(navigate_target(NavigateDirection::Up, None, 5), Some(4));
        assert_eq!(navigate_target(NavigateDirection::Down, None, 5), Some(0));
        assert_eq!(navigate_target(NavigateDirection::Up, Some(0), 5), Some(4));
        assert_eq!(
            navigate_target(NavigateDirection::Down, Some(4), 5),
            Some(0)
        );
        assert_eq!(
            navigate_target(NavigateDirection::Down, Some(2), 5),
            Some(3)
        );
        assert_eq!(navigate_target(NavigateDirection::Down, None, 0), None);
    }

    #[test]
    fn row_and_panel_states() {
        assert!(!loop_button_visible(None));
        assert!(loop_button_visible(Some(-1)));
        assert_eq!(
            loop_button(2, 2),
            LoopButton {
                active: true,
                aria_pressed: "true"
            }
        );
        assert_eq!(loop_button(2, -1).aria_pressed, "false");
        assert_eq!(aria_current(1, 1), Some("true"));
        assert_eq!(aria_current(1, 2), None);
        assert_eq!(panel_resize_size(Some(320.0)).as_deref(), Some("320px"));
        assert_eq!(panel_resize_size(Some(0.0)), None);
        assert_eq!(panel_resize_size(None), None);
        assert_eq!(sync_space_margin(48.0).as_deref(), Some("48px"));
        assert_eq!(sync_space_margin(0.0), None);
        assert!(sync_button_visible(false));
        assert_eq!(chapter_start_seconds(&[0.0, 65.0], 1), Some(65.0));
        assert_eq!(chapter_start_seconds(&[0.0], 3), None);
    }

    fn scroll_inputs() -> ScrollInputs {
        ScrollInputs {
            following: true,
            has_container: true,
            has_current_item: true,
            rendered: true,
            container_height: 480.0,
            item_height: 74.0,
            remaining_attempts: SCROLL_RETRY_ATTEMPTS,
            centered_top: Some(1277.0),
            max_scroll_top: 2000.0,
            scroll_height: 2480.0,
            has_aligned: true,
            reduced_motion: false,
        }
    }

    #[test]
    fn scroll_decisions() {
        assert_eq!(
            scroll_decision(scroll_inputs()),
            ScrollDecision::Scroll {
                top: 1277.0,
                smooth: true
            }
        );
        let first = ScrollInputs {
            has_aligned: false,
            ..scroll_inputs()
        };
        assert_eq!(
            scroll_decision(first),
            ScrollDecision::Scroll {
                top: 1277.0,
                smooth: false
            }
        );
        let reduced = ScrollInputs {
            reduced_motion: true,
            ..scroll_inputs()
        };
        assert_eq!(
            scroll_decision(reduced),
            ScrollDecision::Scroll {
                top: 1277.0,
                smooth: false
            }
        );
        // At the rounded end, scroll to the full height instead.
        let end = ScrollInputs {
            centered_top: Some(2000.0),
            ..scroll_inputs()
        };
        assert_eq!(
            scroll_decision(end),
            ScrollDecision::Scroll {
                top: 2480.0,
                smooth: true
            }
        );
        let manual = ScrollInputs {
            following: false,
            ..scroll_inputs()
        };
        assert_eq!(scroll_decision(manual), ScrollDecision::Skip);
        let short = ScrollInputs {
            container_height: 50.0,
            ..scroll_inputs()
        };
        assert_eq!(
            scroll_decision(short),
            ScrollDecision::Retry {
                remaining_attempts: 4
            }
        );
        let unlaid = ScrollInputs {
            centered_top: None,
            remaining_attempts: 0,
            ..scroll_inputs()
        };
        assert_eq!(scroll_decision(unlaid), ScrollDecision::Skip);
        assert!(should_clamp_scroll(true, true, 480.0, true));
        assert!(!should_clamp_scroll(true, true, 0.0, true));
        assert!(following_after_clamp(false, false));
        assert!(!following_after_clamp(false, true));
    }
}
