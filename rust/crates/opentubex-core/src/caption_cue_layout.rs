//! Caption cue layout marks, ported from
//! `src/renderer/helpers/player/captionCueLayout.js`.
//!
//! Caller boundary: Shaka Player stays in the documented JS bridge, and the
//! DOM and `MutationObserver` stay with the caller. The caller identifies
//! Shaka's caption container, reads each cue wrapper's children's inline
//! `display` styles, and applies the marks as classes. This module decides
//! which marks each wrapper gets and when the observer must move to a new
//! caption container. No JavaScript unit test covers this file, so the tests
//! below follow the branches of the source.

/// The cues are flex containers (e.g. TTML).
pub const STRUCTURED_CLASS: &str = "ft-cue-structured";
/// The cues are inline, such as one span per word.
pub const INLINE_CLASS: &str = "ft-cue-inline";
/// The class Shaka gives its caption container.
pub const TEXT_CONTAINER_CLASS: &str = "shaka-text-container";
/// The class Shaka gives each caption wrapper.
pub const TEXT_WRAPPER_CLASS: &str = "shaka-text-wrapper";

/// Which layout classes a cue wrapper carries. Matching inline styles in
/// `:has()` instead would make Chromium check every `:has()` on the page
/// again whenever any inline style changes, such as several times on every
/// pointer move over the seek bar, so the layout is marked with classes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CueLayoutMarks {
    pub structured: bool,
    pub inline: bool,
}

/// The marks for one wrapper, from its children's inline `display` styles
/// (`""` for a child that is not an element or has no inline display).
/// Shaka styles a cue before adding it, so the marks are in place before the
/// captions render.
pub fn cue_layout_marks(displays: &[&str]) -> CueLayoutMarks {
    CueLayoutMarks {
        structured: displays.contains(&"flex"),
        inline: displays.contains(&"inline"),
    }
}

/// What one update asks the caller to do with its observer, and the marks to
/// apply to each wrapper in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueLayoutUpdate {
    /// The caption container changed: disconnect the observer first.
    pub disconnect: bool,
    /// Observe the video container for child list changes.
    pub observe_video_container: bool,
    /// Observe the caption container for child list changes in its subtree.
    pub observe_text_container: bool,
    pub marks: Vec<CueLayoutMarks>,
}

/// Tracks which caption container is being watched. Shaka creates a new
/// caption container for each video it loads, so the observer moves to it
/// whenever it changes. Containers are identified by a caller-chosen id;
/// `None` is no container.
#[derive(Clone, Debug, Default)]
pub struct CaptionCueLayout {
    text_container: Option<u64>,
}

impl CaptionCueLayout {
    /// The caller observes the video container once at setup, then calls
    /// `update` for the first marking and on every mutation afterwards.
    pub fn new() -> Self {
        Self::default()
    }

    /// One observer callback: `current` is the caption container now in the
    /// video container, and `wrappers` holds each wrapper's children's
    /// inline `display` styles in document order.
    pub fn update(&mut self, current: Option<u64>, wrappers: &[&[&str]]) -> CueLayoutUpdate {
        let changed = current != self.text_container;
        if changed {
            self.text_container = current;
        }
        CueLayoutUpdate {
            disconnect: changed,
            observe_video_container: changed,
            observe_text_container: changed && current.is_some(),
            marks: if current.is_none() {
                Vec::new()
            } else {
                wrappers
                    .iter()
                    .map(|displays| cue_layout_marks(displays))
                    .collect()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flex_children_mark_structured_and_inline_children_mark_inline() {
        assert_eq!(
            cue_layout_marks(&["flex", "block"]),
            CueLayoutMarks {
                structured: true,
                inline: false
            }
        );
        assert_eq!(
            cue_layout_marks(&["inline", "inline"]),
            CueLayoutMarks {
                structured: false,
                inline: true
            }
        );
        // A wrapper can carry both marks, and neither.
        assert_eq!(
            cue_layout_marks(&["flex", "inline"]),
            CueLayoutMarks {
                structured: true,
                inline: true
            }
        );
        assert_eq!(cue_layout_marks(&["", "block"]), CueLayoutMarks::default());
        assert_eq!(cue_layout_marks(&[]), CueLayoutMarks::default());
    }

    #[test]
    fn the_observer_moves_only_when_the_container_changes() {
        let mut layout = CaptionCueLayout::new();
        // No container yet: nothing to observe again, nothing to mark.
        let update = layout.update(None, &[]);
        assert!(!update.disconnect);
        assert!(!update.observe_video_container);
        assert!(update.marks.is_empty());

        // The first container: re-observe both, then mark its wrappers.
        let update = layout.update(Some(1), &[&["flex"], &["inline"]]);
        assert!(update.disconnect);
        assert!(update.observe_video_container);
        assert!(update.observe_text_container);
        assert_eq!(update.marks.len(), 2);
        assert!(update.marks[0].structured);
        assert!(update.marks[1].inline);

        // Same container on the next mutation: only the marks refresh.
        let update = layout.update(Some(1), &[&["block"]]);
        assert!(!update.disconnect);
        assert!(!update.observe_text_container);
        assert_eq!(update.marks, vec![CueLayoutMarks::default()]);

        // A new video's container replaces the old one.
        let update = layout.update(Some(2), &[]);
        assert!(update.disconnect);
        assert!(update.observe_text_container);

        // The container goes away: watch the video container alone.
        let update = layout.update(None, &[&["flex"]]);
        assert!(update.disconnect);
        assert!(update.observe_video_container);
        assert!(!update.observe_text_container);
        assert!(update.marks.is_empty());
    }
}
