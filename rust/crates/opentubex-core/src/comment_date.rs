//! Port of the pure decisions in
//! `src/renderer/components/CommentSection/CommentDate.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and injection, the relative-time clock
//! ticking (only while the thread is near the viewport), i18n, and
//! formatting the relative time (`getRelativeTimeFromDate` with
//! `live = false`, `short = true`) stay with the caller, which passes
//! the clock value and the thread's nearness in.

/// Class on the rendered span.
pub const COMMENT_DATE_CLASS: &str = "commentDate";
/// Translation key appended after the time of an edited comment.
pub const EDITED_LABEL_KEY: &str = "Comments.Edited";

/// The edited marker's label key, when the comment is edited.
pub fn edited_label_key(is_edited: bool) -> Option<&'static str> {
    is_edited.then_some(EDITED_LABEL_KEY)
}

/// What the component shows for one comment.
#[derive(Clone, Debug, PartialEq)]
pub enum CommentTime {
    /// No usable published timestamp: the comment's own time text.
    Fallback(String),
    /// Format `published` relative to `effective_now`, both Unix
    /// timestamps in milliseconds.
    Relative { published: f64, effective_now: f64 },
}

/// The time of a comment or reply. Only this re-renders as the clock
/// ticks, and only while its thread is near the viewport, so it keeps
/// the clock value it was last shown with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommentDate {
    shown_now: f64,
}

impl CommentDate {
    /// Starts from the clock's current value, as the component does.
    pub fn new(clock_now: f64) -> Self {
        Self {
            shown_now: clock_now,
        }
    }

    /// The time to show. `published` is the comment's published timestamp
    /// in milliseconds (`None`, zero, or NaN mirror the falsy values the
    /// source falls back on), `fallback_time` its own time text, `near`
    /// whether its thread is near the viewport (`None` when nothing
    /// provided it), and `clock_now` the relative-time clock's value.
    pub fn time(
        &mut self,
        published: Option<f64>,
        fallback_time: &str,
        near: Option<bool>,
        clock_now: f64,
    ) -> CommentTime {
        let Some(published) =
            published.filter(|published| *published != 0.0 && !published.is_nan())
        else {
            return CommentTime::Fallback(fallback_time.to_string());
        };
        // Far from the viewport, the time keeps the clock it was last
        // shown with.
        if near != Some(false) {
            self.shown_now = clock_now;
        }
        // A comment posted since the clock last ticked would read
        // "in a few seconds", so the effective now never precedes it.
        CommentTime::Relative {
            published,
            effective_now: self.shown_now.max(published),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_published_falls_back_without_touching_the_clock() {
        let mut date = CommentDate::new(1_000.0);
        for published in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(
                date.time(published, "3 days ago", Some(true), 9_000.0),
                CommentTime::Fallback("3 days ago".to_string())
            );
        }
        // The fallback returned early, so the shown clock never advanced:
        // a far thread still uses the starting value.
        assert_eq!(
            date.time(Some(500.0), "", Some(false), 9_000.0),
            CommentTime::Relative {
                published: 500.0,
                effective_now: 1_000.0
            }
        );
    }

    #[test]
    fn near_thread_follows_the_clock() {
        let mut date = CommentDate::new(1_000.0);
        for near in [Some(true), None] {
            assert_eq!(
                date.time(Some(500.0), "", near, 2_000.0),
                CommentTime::Relative {
                    published: 500.0,
                    effective_now: 2_000.0
                }
            );
        }
    }

    #[test]
    fn far_thread_keeps_the_last_shown_clock() {
        let mut date = CommentDate::new(1_000.0);
        date.time(Some(500.0), "", Some(true), 2_000.0);
        assert_eq!(
            date.time(Some(500.0), "", Some(false), 9_000.0),
            CommentTime::Relative {
                published: 500.0,
                effective_now: 2_000.0
            }
        );
    }

    #[test]
    fn just_posted_comment_never_reads_from_the_future() {
        let mut date = CommentDate::new(1_000.0);
        assert_eq!(
            date.time(Some(1_500.0), "", Some(true), 1_200.0),
            CommentTime::Relative {
                published: 1_500.0,
                effective_now: 1_500.0
            }
        );
    }

    #[test]
    fn edited_marker() {
        assert_eq!(edited_label_key(true), Some(EDITED_LABEL_KEY));
        assert_eq!(edited_label_key(false), None);
    }
}
