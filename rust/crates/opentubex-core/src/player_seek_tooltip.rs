//! Port of `updateSeekBarTooltip` in
//! `src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.vue`, as
//! exercised by `tests/unit/player-seek-tooltip.test.mjs`.
//!
//! The caller owns the DOM and the label sources: it finds the
//! `.shaka-player-ui-thumbnail-time` element (returning early when there is
//! none), computes the SponsorBlock label for the hover time, decides the
//! popularity label (hidden graph, live stream and most-replayed checks
//! plus the translated "Most replayed" text), writes the returned text
//! back only when it changed, and keeps one [`SeekBarTooltip`] per element,
//! mirroring the JavaScript `WeakMap`.

/// The last write for one thumbnail-time element.
#[derive(Clone, Debug, PartialEq)]
pub struct SeekBarTooltipLabel {
    pub base_text: String,
    pub text: String,
    pub hover_time: f64,
    pub seconds_per_pixel: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeekBarTooltip {
    previous: Option<SeekBarTooltipLabel>,
}

impl SeekBarTooltip {
    pub fn new() -> Self {
        Self::default()
    }

    /// The previous label, which the keyboard-seek handler reads for its
    /// `seconds_per_pixel`.
    pub fn previous(&self) -> Option<&SeekBarTooltipLabel> {
        self.previous.as_ref()
    }

    /// Returns the text the element should show. `popularity_label` and
    /// `sponsor_block_label` are empty when they do not apply.
    pub fn update(
        &mut self,
        current_text: &str,
        hover_time: f64,
        seconds_per_pixel: f64,
        popularity_label: &str,
        sponsor_block_label: &str,
    ) -> String {
        let tooltip_label = [popularity_label, sponsor_block_label]
            .into_iter()
            .filter(|label| !label.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        // Reuse the base only while our last write remains intact. Shaka may
        // have replaced it with a new timestamp and chapter title between
        // updates.
        let base_text = match &self.previous {
            Some(previous) if previous.text == current_text => previous.base_text.clone(),
            _ => current_text.to_string(),
        };
        let text = if tooltip_label.is_empty() {
            base_text.clone()
        } else {
            format!("{base_text} · {tooltip_label}")
        };
        self.previous = Some(SeekBarTooltipLabel {
            base_text,
            text: text.clone(),
            hover_time,
            seconds_per_pixel,
        });
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Harness {
        tooltip: SeekBarTooltip,
        text: String,
        most_replayed: bool,
        sponsor_block_label: &'static str,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                tooltip: SeekBarTooltip::new(),
                text: "0:22 · Chapter".to_string(),
                most_replayed: true,
                sponsor_block_label: "",
            }
        }

        fn update(&mut self) {
            let popularity = if self.most_replayed {
                "Most replayed"
            } else {
                ""
            };
            self.text = self.tooltip.update(
                &self.text.clone(),
                22.6,
                0.01,
                popularity,
                self.sponsor_block_label,
            );
        }
    }

    // Mirrors tests/unit/player-seek-tooltip.test.mjs.
    #[test]
    fn replaces_and_clears_labels_without_rewriting_preview_text() {
        let mut harness = Harness::new();
        harness.update();
        harness.update();
        assert_eq!(harness.text, "0:22 · Chapter · Most replayed");

        harness.most_replayed = false;
        harness.sponsor_block_label = "Sponsor";
        harness.update();
        assert_eq!(harness.text, "0:22 · Chapter · Sponsor");

        harness.sponsor_block_label = "";
        harness.update();
        assert_eq!(harness.text, "0:22 · Chapter");
    }

    // Mirrors tests/unit/player-seek-tooltip.test.mjs.
    #[test]
    fn preserves_fresh_timestamps_and_chapter_titles() {
        let mut harness = Harness::new();
        harness.update();
        // Shaka rewrites the text with a fresh timestamp that happens to
        // end with a label; it is the new base, not our last write.
        harness.text = "0:23 · Most replayed".to_string();
        harness.most_replayed = false;
        harness.update();
        assert_eq!(harness.text, "0:23 · Most replayed");

        harness.sponsor_block_label = "Sponsor";
        harness.update();
        assert_eq!(harness.text, "0:23 · Most replayed · Sponsor");
        harness.text = "0:24 · Next chapter".to_string();
        harness.update();
        assert_eq!(harness.text, "0:24 · Next chapter · Sponsor");
        harness.sponsor_block_label = "";
        harness.update();
        assert_eq!(harness.text, "0:24 · Next chapter");
    }

    #[test]
    fn joins_popularity_and_sponsor_labels_and_records_previous() {
        let mut tooltip = SeekBarTooltip::new();
        let text = tooltip.update("0:22", 22.6, 0.01, "Most replayed", "Sponsor");
        assert_eq!(text, "0:22 · Most replayed · Sponsor");
        let previous = tooltip.previous().expect("previous label recorded");
        assert_eq!(previous.base_text, "0:22");
        assert_eq!(previous.hover_time, 22.6);
        assert_eq!(previous.seconds_per_pixel, 0.01);
    }
}
