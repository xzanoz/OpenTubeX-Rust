//! Port of `src/renderer/components/SideNav/NavLabel.vue`.
//!
//! Caller boundary: Vue/DOM rendering, the CSS media query, and SideNav's
//! measuring (which toggles the `useShortLabel` class on the label) stay
//! with the caller. This module decides which spans render, which one is
//! shown, and which one stays laid out but hidden so SideNav can measure
//! the spelling it does not show. There is no direct JavaScript unit test
//! for this component, so the tests below follow the branches of the
//! source instead.

/// Class on the label paragraph.
pub const NAV_LABEL_CLASS: &str = "navLabel";
/// Class on the full-label span, present only when a short label exists.
pub const FULL_LABEL_CLASS: &str = "fullLabel";
/// Class on the short-label span.
pub const SHORT_LABEL_CLASS: &str = "shortLabel";
/// Class SideNav toggles on the paragraph to show the short spelling.
pub const USE_SHORT_LABEL_CLASS: &str = "useShortLabel";
/// At or below this viewport width (px) the short spelling can take over.
pub const NARROW_MAX_WIDTH_PX: u32 = 680;

/// A navigation label with its optional short spelling (empty when absent,
/// as the prop defaults to `''`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavLabel {
    pub label: String,
    pub short_label: String,
}

/// One rendered span of the label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelSpan {
    pub text: String,
    /// The span's class, or `None` for the plain full-label span.
    pub class: Option<&'static str>,
}

impl NavLabel {
    pub fn new(label: impl Into<String>, short_label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            short_label: short_label.into(),
        }
    }

    fn has_short_label(&self) -> bool {
        !self.short_label.is_empty()
    }

    /// The spans the template renders: always the full label (classed
    /// `fullLabel` only when a short label exists), plus the short label
    /// span when there is one.
    pub fn spans(&self) -> Vec<LabelSpan> {
        let mut spans = vec![LabelSpan {
            text: self.label.clone(),
            class: self.has_short_label().then_some(FULL_LABEL_CLASS),
        }];
        if self.has_short_label() {
            spans.push(LabelSpan {
                text: self.short_label.clone(),
                class: Some(SHORT_LABEL_CLASS),
            });
        }
        spans
    }

    /// Whether the short spelling is the one shown: only on a narrow
    /// viewport, only when a short label exists, and only while SideNav
    /// has toggled `useShortLabel` on. Above the breakpoint the short
    /// span is `display: none` and the full label always shows.
    pub fn shows_short_label(&self, viewport_width_px: u32, use_short_label: bool) -> bool {
        viewport_width_px <= NARROW_MAX_WIDTH_PX && use_short_label && self.has_short_label()
    }

    /// The spelling the user sees.
    pub fn displayed_label(&self, viewport_width_px: u32, use_short_label: bool) -> &str {
        if self.shows_short_label(viewport_width_px, use_short_label) {
            &self.short_label
        } else {
            &self.label
        }
    }

    /// The spelling that stays laid out but `visibility: hidden` on a
    /// narrow viewport so SideNav can measure it: the one not shown.
    /// `None` above the breakpoint (the short span is not laid out at
    /// all) or when there is no short label to measure.
    pub fn measured_hidden_label(
        &self,
        viewport_width_px: u32,
        use_short_label: bool,
    ) -> Option<&str> {
        if viewport_width_px > NARROW_MAX_WIDTH_PX || !self.has_short_label() {
            return None;
        }
        Some(if use_short_label {
            &self.label
        } else {
            &self.short_label
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_short_label_only_the_plain_full_span_renders() {
        let label = NavLabel::new("Subscriptions", "");
        assert_eq!(
            label.spans(),
            [LabelSpan {
                text: "Subscriptions".to_string(),
                class: None,
            }]
        );
        assert_eq!(label.displayed_label(360, true), "Subscriptions");
        assert_eq!(label.measured_hidden_label(360, true), None);
    }

    #[test]
    fn with_a_short_label_both_spans_render_classed() {
        let label = NavLabel::new("Subscriptions", "Subs");
        let spans = label.spans();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].class, Some("fullLabel"));
        assert_eq!(spans[1].text, "Subs");
        assert_eq!(spans[1].class, Some("shortLabel"));
    }

    #[test]
    fn the_short_spelling_shows_only_narrow_and_toggled() {
        let label = NavLabel::new("Subscriptions", "Subs");
        assert_eq!(label.displayed_label(680, true), "Subs");
        assert_eq!(label.displayed_label(681, true), "Subscriptions");
        assert_eq!(label.displayed_label(360, false), "Subscriptions");
    }

    #[test]
    fn the_hidden_spelling_stays_measurable_when_narrow() {
        let label = NavLabel::new("Subscriptions", "Subs");
        assert_eq!(label.measured_hidden_label(360, false), Some("Subs"));
        assert_eq!(
            label.measured_hidden_label(360, true),
            Some("Subscriptions")
        );
        assert_eq!(label.measured_hidden_label(1024, true), None);
    }
}
