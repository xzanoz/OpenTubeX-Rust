//! Port of `src/renderer/components/FtInlineMetadata/FtInlineMetadata.vue`.
//!
//! Caller boundary: rendering the slotted metadata items and applying
//! `FtInlineMetadata.css` stay with the caller. This module keeps the
//! `iconLabels` prop default, the resulting class, and the separator
//! rule. There is no JS unit test for this component; tests come from
//! the source branches.

/// Base class always present on the wrapper `<span>`.
pub const BASE_CLASS: &str = "ftInlineMetadata";
/// Class added while `iconLabels` is set.
pub const ICON_LABELS_CLASS: &str = "iconLabels";
/// Default of the `iconLabels` prop.
pub const DEFAULT_ICON_LABELS: bool = false;

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FtInlineMetadataProps {
    pub icon_labels: Option<bool>,
}

impl FtInlineMetadataProps {
    /// The `iconLabels` value the component renders with.
    pub fn icon_labels(&self) -> bool {
        self.icon_labels.unwrap_or(DEFAULT_ICON_LABELS)
    }

    /// The wrapper's class attribute.
    pub fn class_name(&self) -> &'static str {
        if self.icon_labels() {
            "ftInlineMetadata iconLabels"
        } else {
            BASE_CLASS
        }
    }

    /// Column gap in em: icon-labelled rows widen it from 0.75em to 1em.
    pub fn column_gap_em(&self) -> f64 {
        if self.icon_labels() {
            1.0
        } else {
            0.75
        }
    }

    /// Whether the item at `index` gets a dot separator before it. The
    /// first item never does, and icon labels replace the dots entirely.
    pub fn separator_visible(&self, index: usize) -> bool {
        index > 0 && !self.icon_labels()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_dot_separators() {
        let props = FtInlineMetadataProps::default();
        assert!(!props.icon_labels());
        assert_eq!(props.class_name(), "ftInlineMetadata");
        assert_eq!(props.column_gap_em(), 0.75);
        assert!(!props.separator_visible(0));
        assert!(props.separator_visible(1));
        assert!(props.separator_visible(usize::MAX));
    }

    #[test]
    fn icon_labels_replace_the_dots() {
        let props = FtInlineMetadataProps {
            icon_labels: Some(true),
        };
        assert_eq!(props.class_name(), "ftInlineMetadata iconLabels");
        assert_eq!(props.column_gap_em(), 1.0);
        assert!(!props.separator_visible(0));
        assert!(!props.separator_visible(1));
    }

    #[test]
    fn explicit_false_matches_the_default() {
        let props = FtInlineMetadataProps {
            icon_labels: Some(false),
        };
        let default = FtInlineMetadataProps::default();
        assert_eq!(props.icon_labels(), default.icon_labels());
        assert_eq!(props.class_name(), default.class_name());
        assert_eq!(props.separator_visible(1), default.separator_visible(1));
    }
}
