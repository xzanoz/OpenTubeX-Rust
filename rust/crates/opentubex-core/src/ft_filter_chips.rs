//! Port of `src/renderer/components/FtFilterChips/FtFilterChips.vue`.
//!
//! Caller boundary: rendering the chips and the `useId` group id stay with
//! the caller; this module keeps the pure selection logic over the model
//! value: whether a chip is selected and the new model after selecting
//! one. There is no JavaScript unit test for this module; the tests below
//! come from the source branches.

/// The model value: a single selected value for radio chips, or the list
/// of selected values for checkbox chips (`multiple`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterChipsModel {
    Single(String),
    Multiple(Vec<String>),
}

/// The component's props. `labels` and `values` are parallel; `icons` are
/// leading icons parallel to the labels, and chips without one show only
/// their label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtFilterChipsProps {
    pub title: String,
    pub labels: Vec<String>,
    pub values: Vec<String>,
    pub icons: Option<Vec<Option<Vec<String>>>>,
    pub multiple: Option<bool>,
}

impl FtFilterChipsProps {
    pub fn icons(&self) -> &[Option<Vec<String>>] {
        self.icons.as_deref().unwrap_or(&[])
    }

    /// `multiple`, default `false`: checkboxes with an array model instead
    /// of radios with a string model.
    pub fn multiple(&self) -> bool {
        self.multiple.unwrap_or(false)
    }

    /// The leading icon for the chip at `index`, or `None` when the icons
    /// list has no entry there.
    pub fn icon_at(&self, index: usize) -> Option<&[String]> {
        self.icons().get(index).and_then(|icon| icon.as_deref())
    }

    /// `isSelected`: membership for the multiple model, equality for the
    /// single model. A model of the other shape than `multiple` selects
    /// nothing, where the source would read the mismatched model as-is.
    pub fn is_selected(&self, model: &FilterChipsModel, value: &str) -> bool {
        match (self.multiple(), model) {
            (true, FilterChipsModel::Multiple(values)) => values.iter().any(|item| item == value),
            (false, FilterChipsModel::Single(selected)) => selected == value,
            _ => false,
        }
    }

    /// `select`: the new model after a chip changes. Single mode takes the
    /// value regardless of `checked`. Multiple mode appends on check
    /// (without deduplication, as in the source) and removes every
    /// occurrence on uncheck.
    pub fn select(&self, model: &FilterChipsModel, value: &str, checked: bool) -> FilterChipsModel {
        if !self.multiple() {
            return FilterChipsModel::Single(value.to_string());
        }
        let current = match model {
            FilterChipsModel::Multiple(values) => values.clone(),
            FilterChipsModel::Single(_) => Vec::new(),
        };
        if checked {
            let mut next = current;
            next.push(value.to_string());
            FilterChipsModel::Multiple(next)
        } else {
            FilterChipsModel::Multiple(current.into_iter().filter(|item| item != value).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(multiple: bool) -> FtFilterChipsProps {
        FtFilterChipsProps {
            title: "Filter".to_string(),
            labels: vec!["All".to_string(), "Videos".to_string()],
            values: vec!["all".to_string(), "videos".to_string()],
            icons: None,
            multiple: Some(multiple),
        }
    }

    #[test]
    fn prop_defaults() {
        let mut p = props(false);
        p.multiple = None;
        assert!(!p.multiple());
        assert!(p.icons().is_empty());
        assert_eq!(p.icon_at(0), None);
    }

    #[test]
    fn icon_at_parallel_to_labels() {
        let mut p = props(false);
        p.icons = Some(vec![
            Some(vec!["fas".to_string(), "house".to_string()]),
            None,
        ]);
        assert_eq!(
            p.icon_at(0),
            Some(&["fas".to_string(), "house".to_string()][..])
        );
        assert_eq!(p.icon_at(1), None);
        assert_eq!(p.icon_at(2), None);
    }

    #[test]
    fn single_selection() {
        let p = props(false);
        let model = FilterChipsModel::Single("all".to_string());
        assert!(p.is_selected(&model, "all"));
        assert!(!p.is_selected(&model, "videos"));
        // The checked flag is ignored in single mode.
        assert_eq!(
            p.select(&model, "videos", false),
            FilterChipsModel::Single("videos".to_string())
        );
        assert_eq!(
            p.select(&model, "videos", true),
            FilterChipsModel::Single("videos".to_string())
        );
    }

    #[test]
    fn multiple_selection() {
        let p = props(true);
        let model = FilterChipsModel::Multiple(vec!["all".to_string()]);
        assert!(p.is_selected(&model, "all"));
        assert!(!p.is_selected(&model, "videos"));
        assert_eq!(
            p.select(&model, "videos", true),
            FilterChipsModel::Multiple(vec!["all".to_string(), "videos".to_string()])
        );
        assert_eq!(
            p.select(&model, "all", false),
            FilterChipsModel::Multiple(vec![])
        );
    }

    #[test]
    fn multiple_check_does_not_deduplicate_and_uncheck_removes_all() {
        let p = props(true);
        let model = FilterChipsModel::Multiple(vec!["all".to_string(), "all".to_string()]);
        assert_eq!(
            p.select(&model, "all", true),
            FilterChipsModel::Multiple(vec![
                "all".to_string(),
                "all".to_string(),
                "all".to_string()
            ])
        );
        assert_eq!(
            p.select(&model, "all", false),
            FilterChipsModel::Multiple(vec![])
        );
    }

    #[test]
    fn mismatched_model_shape_selects_nothing() {
        let single = FilterChipsModel::Single("all".to_string());
        let multiple = FilterChipsModel::Multiple(vec!["all".to_string()]);
        assert!(!props(true).is_selected(&single, "all"));
        assert!(!props(false).is_selected(&multiple, "all"));
    }
}
