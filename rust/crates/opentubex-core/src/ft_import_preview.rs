//! Port of `src/renderer/components/FtImportPreview/FtImportPreview.vue`.
//!
//! The `ft_` prefix distinguishes this component from
//! `import_preview.rs`, which ports
//! `src/renderer/helpers/import-preview.js` and produces the rows this
//! component renders.
//!
//! Caller boundary: building the rows and the category labels, i18n
//! (including the plural counts), and rendering stay with the caller.
//! This module keeps the pure presentation decisions: whether the
//! section shows, each row's key and heading, which count lines show,
//! and the i18n key of each row's effect sentence. There is no
//! JavaScript unit test for this component, so the tests below follow
//! the branches of the source.

/// The section's heading and accessible-label i18n key.
pub const TITLE_KEY: &str = "Settings.Data Settings.Import Preview.Title";

/// The heading i18n key for a row that counts subscription memberships
/// rather than its category itself.
pub const SUBSCRIPTIONS_HEADING_KEY: &str = "Subscriptions.Subscriptions";

/// The i18n keys of the count lines, in render order.
pub const NEW_COUNT_KEY: &str = "Settings.Data Settings.Import Preview.New";
pub const EXISTING_COUNT_KEY: &str = "Settings.Data Settings.Import Preview.Existing";
pub const SKIPPED_COUNT_KEY: &str = "Settings.Data Settings.Import Preview.Skipped";
pub const UNREADABLE_FILES_KEY: &str = "Settings.Data Settings.Import Preview.Unreadable files";

/// One preview row as the component reads it. `unit` is `None` where
/// the source value is `null` or `undefined`; an empty unit is a
/// present value, which the key and the heading treat differently, as
/// in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportPreviewRow<'a> {
    pub category: &'a str,
    pub unit: Option<&'a str>,
    pub added: usize,
    pub existing: usize,
    pub skipped: usize,
    pub failed_files: Option<usize>,
    pub effect: &'a str,
}

/// The section renders only when there is at least one row.
pub fn is_visible(rows: &[ImportPreviewRow<'_>]) -> bool {
    !rows.is_empty()
}

impl ImportPreviewRow<'_> {
    /// The row's list key and `data-category` companion: `unit ??
    /// category`, so only a missing unit falls back; an empty unit is
    /// kept as the key.
    pub fn key(&self) -> &str {
        self.unit.unwrap_or(self.category)
    }

    /// The row heading: a non-empty unit means the row counts
    /// subscriptions and takes that heading key; otherwise the heading
    /// is the caller's label for the category, or `None` when it has
    /// none, which the source renders as empty.
    pub fn heading<'a>(&self, labels: &[(&str, &'a str)]) -> Option<&'a str> {
        if self.unit.is_some_and(|unit| !unit.is_empty()) {
            return Some(SUBSCRIPTIONS_HEADING_KEY);
        }
        labels
            .iter()
            .find(|(category, _)| *category == self.category)
            .map(|(_, label)| *label)
    }

    /// The skipped count line shows only for a non-zero count.
    pub fn show_skipped(&self) -> bool {
        self.skipped != 0
    }

    /// The unreadable-files line shows only when files failed to read.
    pub fn show_failed_files(&self) -> bool {
        self.failed_files.is_some_and(|count| count != 0)
    }

    /// The i18n key of the row's effect sentence, or `None` for an
    /// effect the component does not know, which it renders as empty.
    pub fn effect_message_key(&self) -> Option<&'static str> {
        effect_message_key(self.effect)
    }
}

/// The effect sentences the component knows, by the row's `effect`
/// value.
pub fn effect_message_key(effect: &str) -> Option<&'static str> {
    match effect {
        "Settings effect" => Some("Settings.Data Settings.Import Preview.Settings effect"),
        "Details effect" => Some("Settings.Data Settings.Import Preview.Details effect"),
        "Merge effect" => Some("Settings.Data Settings.Import Preview.Merge effect"),
        "Subscriptions effect" => {
            Some("Settings.Data Settings.Import Preview.Subscriptions effect")
        }
        "History merge effect" => {
            Some("Settings.Data Settings.Import Preview.History merge effect")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row<'a>() -> ImportPreviewRow<'a> {
        ImportPreviewRow {
            category: "playlists",
            unit: None,
            added: 3,
            existing: 2,
            skipped: 0,
            failed_files: None,
            effect: "Merge effect",
        }
    }

    #[test]
    fn section_shows_only_with_rows() {
        assert!(!is_visible(&[]));
        assert!(is_visible(&[row()]));
    }

    #[test]
    fn key_falls_back_only_for_a_missing_unit() {
        assert_eq!(row().key(), "playlists");
        let mut unit_row = row();
        unit_row.unit = Some("subscriptions");
        assert_eq!(unit_row.key(), "subscriptions");
        unit_row.unit = Some("");
        assert_eq!(unit_row.key(), "");
    }

    #[test]
    fn heading_is_subscriptions_for_a_unit_and_the_label_otherwise() {
        let labels = [("playlists", "Playlists"), ("history", "History")];
        assert_eq!(row().heading(&labels), Some("Playlists"));
        let mut unit_row = row();
        unit_row.unit = Some("subscriptions");
        assert_eq!(unit_row.heading(&labels), Some(SUBSCRIPTIONS_HEADING_KEY));
        // An empty unit is falsy for the heading, unlike the key.
        unit_row.unit = Some("");
        assert_eq!(unit_row.heading(&labels), Some("Playlists"));
        let mut unknown = row();
        unknown.category = "watchStats";
        assert_eq!(unknown.heading(&labels), None);
    }

    #[test]
    fn skipped_and_failed_lines_need_non_zero_counts() {
        let mut row = row();
        assert!(!row.show_skipped());
        assert!(!row.show_failed_files());
        row.skipped = 1;
        row.failed_files = Some(0);
        assert!(row.show_skipped());
        assert!(!row.show_failed_files());
        row.failed_files = Some(2);
        assert!(row.show_failed_files());
    }

    #[test]
    fn every_known_effect_maps_to_its_sentence_key() {
        for (effect, key) in [
            (
                "Settings effect",
                "Settings.Data Settings.Import Preview.Settings effect",
            ),
            (
                "Details effect",
                "Settings.Data Settings.Import Preview.Details effect",
            ),
            (
                "Merge effect",
                "Settings.Data Settings.Import Preview.Merge effect",
            ),
            (
                "Subscriptions effect",
                "Settings.Data Settings.Import Preview.Subscriptions effect",
            ),
            (
                "History merge effect",
                "Settings.Data Settings.Import Preview.History merge effect",
            ),
        ] {
            assert_eq!(effect_message_key(effect), Some(key));
        }
        assert_eq!(effect_message_key("Replace effect"), None);
        assert_eq!(
            row().effect_message_key(),
            Some("Settings.Data Settings.Import Preview.Merge effect")
        );
    }
}
