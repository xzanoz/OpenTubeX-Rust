//! TV remote focus, ported from `src/renderer/helpers/focusWithRemote.js`.
//!
//! Caller boundary: the DOM stays with the caller, which classifies the
//! element, reads and writes its `inputmode` attribute, calls `focus`,
//! and schedules the double `requestAnimationFrame`. This module decides
//! whether an element takes text and tracks the keyboardless-focus
//! visits per element, keyed by a caller-supplied element id instead of
//! the original `WeakMap`. No JS unit test covers this module; the tests
//! below come from the source branches.

/// Input types that do not take text, so the on-screen keyboard stays
/// closed for them as for any non-text element.
pub const NON_TEXT_INPUT_TYPES: [&str; 10] = [
    "button", "checkbox", "color", "file", "hidden", "image", "radio", "range", "reset", "submit",
];

/// The element facts `isTextField` reads. `input_type` is the `type`
/// of an `HTMLInputElement`; other elements pass `None`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ElementKind<'a> {
    pub is_text_area: bool,
    pub input_type: Option<&'a str>,
    pub is_content_editable: bool,
}

/// Whether the element takes text from the on-screen keyboard.
pub fn is_text_field(element: &ElementKind) -> bool {
    element.is_text_area
        || element
            .input_type
            .is_some_and(|input_type| !NON_TEXT_INPUT_TYPES.contains(&input_type))
        || element.is_content_editable
}

/// How a remote focus move proceeds: straight to `focus`, or through
/// the keyboardless path for a text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPlan {
    /// `focus({ preventScroll: true, focusVisible: true })` as-is.
    Direct,
    /// Set `inputmode="none"` first, focus, then restore after the
    /// focus has been reported with the next frame.
    WithoutKeyboard,
}

pub fn focus_plan(element: &ElementKind) -> FocusPlan {
    if is_text_field(element) {
        FocusPlan::WithoutKeyboard
    } else {
        FocusPlan::Direct
    }
}

/// The `inputmode` the keyboardless path sets while focusing.
pub const KEYBOARDLESS_INPUT_MODE: &str = "none";

struct Visit {
    input_mode: Option<String>,
    count: u32,
}

/// The pending keyboardless visits, by element id. The focus can come
/// back before the previous visit restored the original mode, so visits
/// count up and only the last one restores.
#[derive(Default)]
pub struct KeyboardlessFocusVisits {
    visits: Vec<(u64, Visit)>,
}

impl KeyboardlessFocusVisits {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a keyboardless focus of `element`. `current_input_mode` is
    /// the element's `inputmode` attribute, read only on the first
    /// overlapping visit; later visits keep the first one's original.
    /// The caller then sets `inputmode` to
    /// [`KEYBOARDLESS_INPUT_MODE`], focuses, and calls
    /// [`KeyboardlessFocusVisits::finish`] after two animation frames.
    pub fn begin(&mut self, element: u64, current_input_mode: Option<&str>) {
        match self.visits.iter_mut().find(|(id, _)| *id == element) {
            Some((_, visit)) => visit.count += 1,
            None => self.visits.push((
                element,
                Visit {
                    input_mode: current_input_mode.map(str::to_string),
                    count: 1,
                },
            )),
        }
    }

    /// One visit's frames elapsed. Returns the `inputmode` to restore
    /// when the last overlapping visit finishes: `Some(None)` removes
    /// the attribute, `Some(Some(mode))` sets it back. `None` means
    /// another visit is still pending, or there was none.
    pub fn finish(&mut self, element: u64) -> Option<Option<String>> {
        let index = self.visits.iter().position(|(id, _)| *id == element)?;
        self.visits[index].1.count -= 1;
        if self.visits[index].1.count > 0 {
            return None;
        }
        Some(self.visits.remove(index).1.input_mode)
    }

    pub fn pending_visits(&self, element: u64) -> u32 {
        self.visits
            .iter()
            .find(|(id, _)| *id == element)
            .map_or(0, |(_, visit)| visit.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_fields_are_text_areas_text_inputs_and_editable() {
        assert!(is_text_field(&ElementKind {
            is_text_area: true,
            ..Default::default()
        }));
        assert!(is_text_field(&ElementKind {
            input_type: Some("text"),
            ..Default::default()
        }));
        assert!(is_text_field(&ElementKind {
            input_type: Some("search"),
            ..Default::default()
        }));
        assert!(is_text_field(&ElementKind {
            is_content_editable: true,
            ..Default::default()
        }));
        assert!(!is_text_field(&ElementKind::default()));
    }

    #[test]
    fn non_text_input_types_are_not_text_fields() {
        for input_type in NON_TEXT_INPUT_TYPES {
            assert!(
                !is_text_field(&ElementKind {
                    input_type: Some(input_type),
                    ..Default::default()
                }),
                "{input_type}"
            );
        }
        // A content-editable non-text input still takes text.
        assert!(is_text_field(&ElementKind {
            input_type: Some("checkbox"),
            is_content_editable: true,
            ..Default::default()
        }));
    }

    #[test]
    fn focus_plan_follows_text_field() {
        assert_eq!(
            focus_plan(&ElementKind {
                input_type: Some("text"),
                ..Default::default()
            }),
            FocusPlan::WithoutKeyboard
        );
        assert_eq!(focus_plan(&ElementKind::default()), FocusPlan::Direct);
    }

    #[test]
    fn last_overlapping_visit_restores_original_mode() {
        let mut visits = KeyboardlessFocusVisits::new();
        visits.begin(1, Some("search"));
        // The focus comes back before the restore: the attribute now
        // reads "none", but the original is kept.
        visits.begin(1, Some(KEYBOARDLESS_INPUT_MODE));
        assert_eq!(visits.pending_visits(1), 2);
        assert_eq!(visits.finish(1), None);
        assert_eq!(
            visits.finish(1),
            Some(Some("search".to_string())),
            "restore the first visit's mode"
        );
        assert_eq!(visits.pending_visits(1), 0);
        assert_eq!(visits.finish(1), None);
    }

    #[test]
    fn missing_original_mode_removes_the_attribute() {
        let mut visits = KeyboardlessFocusVisits::new();
        visits.begin(2, None);
        visits.begin(3, Some("email"));
        assert_eq!(visits.finish(2), Some(None));
        assert_eq!(visits.finish(3), Some(Some("email".to_string())));
    }
}
