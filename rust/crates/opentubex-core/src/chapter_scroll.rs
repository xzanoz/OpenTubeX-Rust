//! Port of `src/renderer/components/WatchVideoChapters/chapterScroll.js`.

/// Scroll offset that places an item at the vertical center of its container.
/// Returns `None` when the container is not laid out yet so callers can retry.
/// Pass `f64::INFINITY` for `max_scroll_top` for the JS default.
pub fn get_centered_chapter_scroll_top(
    item_offset_top: f64,
    item_height: f64,
    container_height: f64,
    max_scroll_top: f64,
) -> Option<f64> {
    if container_height.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        || item_height.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        return None;
    }

    let top = item_offset_top - container_height / 2.0 + item_height / 2.0;
    // JS Math.min/Math.max propagate NaN, unlike f64::min/f64::max.
    if top.is_nan() || max_scroll_top.is_nan() {
        return Some(f64::NAN);
    }
    Some(top.max(0.0).min(max_scroll_top.max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/chapter-scroll.test.mjs.
    #[test]
    fn centers_a_chapter_within_its_scroll_container() {
        assert_eq!(
            get_centered_chapter_scroll_top(1480.0, 74.0, 480.0, 5000.0),
            Some(1277.0)
        );
        assert_eq!(
            get_centered_chapter_scroll_top(200.0, 80.0, 400.0, 5000.0),
            Some(40.0)
        );
    }

    #[test]
    fn clamps_to_the_scroll_range() {
        assert_eq!(
            get_centered_chapter_scroll_top(0.0, 74.0, 480.0, 2000.0),
            Some(0.0)
        );
        assert_eq!(
            get_centered_chapter_scroll_top(3000.0, 74.0, 480.0, 2000.0),
            Some(2000.0)
        );
    }

    #[test]
    fn skips_scrolling_when_the_container_is_not_laid_out_yet() {
        assert_eq!(
            get_centered_chapter_scroll_top(0.0, 74.0, 0.0, 2000.0),
            None
        );
        assert_eq!(
            get_centered_chapter_scroll_top(0.0, 0.0, 480.0, 2000.0),
            None
        );
    }
}
