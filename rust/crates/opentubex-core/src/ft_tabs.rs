//! Port of `src/renderer/components/FtTabs/FtTabs.vue`.
//!
//! Caller boundary: the DOM (querying `[role="tab"]`, rects, computed
//! styles, animations), timers, `requestAnimationFrame`, `ResizeObserver`,
//! `MutationObserver`, document listeners, Vue lifecycle, and emitting
//! `labels-fit` stay with the caller. This module keeps the pure
//! decisions: which events count as a user selection, how a selection
//! change is animated, whether labels fit the row, and when a resize
//! warrants re-measuring. There is no JS unit test for this component; the
//! tests below follow the source branches.

/// The `variant` prop: default `pills`, validator accepts only these two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsVariant {
    Pills,
    Segmented,
}

impl TabsVariant {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pills" => Some(Self::Pills),
            "segmented" => Some(Self::Segmented),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pills => "pills",
            Self::Segmented => "segmented",
        }
    }

    /// The template adds the `segmented` class only for that variant.
    pub fn is_segmented(self) -> bool {
        self == Self::Segmented
    }
}

/// Keys that count as a deliberate selection when pressed on a tab.
pub const TAB_SELECTION_KEYS: [&str; 8] = [
    "Enter",
    " ",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "Home",
    "End",
];

/// Keys that count when pressed off a tab (panel/document navigation).
pub const OFF_TAB_SELECTION_KEYS: [&str; 2] = ["ArrowLeft", "ArrowRight"];

/// `markUserSelection`: whether the captured event is remembered as the
/// user's selection (the caller then holds it until a zero-delay timer
/// clears it). Clicks off a tab never count; keydowns count only for the
/// keys above; other event types always count.
pub fn is_user_selection_event(event_type: &str, key: Option<&str>, on_tab: bool) -> bool {
    if event_type == "click" && !on_tab {
        return false;
    }
    if event_type == "keydown" {
        let keys: &[&str] = if on_tab {
            &TAB_SELECTION_KEYS
        } else {
            &OFF_TAB_SELECTION_KEYS
        };
        return key.is_some_and(|key| keys.contains(&key));
    }
    true
}

/// How `updateSelection` treats a change of the selected tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionChange {
    /// First observation, or the selected tab did not change.
    Unchanged,
    /// Automatic change: snap both highlights with transitions disabled.
    Snap,
    /// Deliberate change: start the fades and apply the animation speed.
    Fade,
}

/// `previous_selected`/`selected` are caller-side tab identities; `None`
/// is no selected tab, and `has_previous` mirrors the JS `undefined`
/// sentinel before the first `updateSelection` run. A remembered user
/// event is deliberate when its target is inside the container or panel
/// navigation already consumed it (`defaultPrevented`).
pub fn selection_change<T: PartialEq>(
    has_previous: bool,
    previous_selected: Option<&T>,
    selected: Option<&T>,
    user_event: Option<UserSelectionEvent>,
) -> SelectionChange {
    if !has_previous || selected == previous_selected {
        return SelectionChange::Unchanged;
    }
    let deliberate = user_event.is_some_and(|event| event.target_inside || event.default_prevented);
    if deliberate {
        SelectionChange::Fade
    } else {
        SelectionChange::Snap
    }
}

/// The parts of a remembered user event `updateSelection` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserSelectionEvent {
    pub target_inside: bool,
    pub default_prevented: bool,
}

/// `measureLabelsFit` geometry: labeled tabs keep at least their one-line
/// width, so their widths sum past the row when they don't fit. Rects
/// include transforms, so the room inside the border scales the same way.
/// Returns `None` when the row cannot be measured (not rendered or zero
/// client width), leaving the previous fit untouched.
pub fn labels_fit(
    rendered: bool,
    client_width: f64,
    offset_width: f64,
    container_rect_width: f64,
    tab_rect_widths: &[f64],
) -> Option<bool> {
    if !rendered || client_width == 0.0 {
        return None;
    }
    let width: f64 = tab_rect_widths.iter().sum();
    let available = container_rect_width * client_width / offset_width;
    Some(width <= available + 0.5)
}

/// What a fresh fit measurement does: emit `labels-fit` only on change.
/// The `resized` flag in the emit is true only for a resize-driven change
/// after the first fit; the first fit is the tabs' own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelsFitOutcome {
    /// Same as before (or unmeasurable): no emit, no dataset update.
    Unchanged,
    Emit {
        fit: bool,
        resized: bool,
    },
}

pub fn labels_fit_outcome(
    previous_fit: Option<bool>,
    measured: Option<bool>,
    resized: bool,
) -> LabelsFitOutcome {
    match measured {
        Some(fit) if previous_fit != Some(fit) => LabelsFitOutcome::Emit {
            fit,
            resized: resized && previous_fit.is_some(),
        },
        _ => LabelsFitOutcome::Unchanged,
    }
}

/// The `ResizeObserver` callback decision: tabs that mounted hidden get
/// their first fit before they paint; afterwards only a resize of a tab,
/// or of the row's width (height changes leave the fit alone), schedules
/// a re-measure. `entries` holds `(is_root, client_width)` per entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeAction {
    MeasureNow,
    ScheduleMeasure,
    Ignore,
}

pub fn resize_action(
    labels_fit_known: bool,
    fitted_width: f64,
    entries: &[(bool, f64)],
) -> ResizeAction {
    if !labels_fit_known {
        return ResizeAction::MeasureNow;
    }
    if entries
        .iter()
        .any(|&(is_root, client_width)| !is_root || client_width != fitted_width)
    {
        ResizeAction::ScheduleMeasure
    } else {
        ResizeAction::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_validator_accepts_only_pills_and_segmented() {
        assert_eq!(TabsVariant::parse("pills"), Some(TabsVariant::Pills));
        assert_eq!(
            TabsVariant::parse("segmented"),
            Some(TabsVariant::Segmented)
        );
        assert_eq!(TabsVariant::parse("underline"), None);
        assert!(!TabsVariant::Pills.is_segmented());
        assert!(TabsVariant::Segmented.is_segmented());
        assert_eq!(TabsVariant::Pills.as_str(), "pills");
    }

    #[test]
    fn clicks_count_only_on_a_tab() {
        assert!(is_user_selection_event("click", None, true));
        assert!(!is_user_selection_event("click", None, false));
    }

    #[test]
    fn keydowns_count_for_selection_keys_on_a_tab() {
        for key in TAB_SELECTION_KEYS {
            assert!(is_user_selection_event("keydown", Some(key), true), "{key}");
        }
        assert!(!is_user_selection_event("keydown", Some("Tab"), true));
        assert!(!is_user_selection_event("keydown", None, true));
    }

    #[test]
    fn off_tab_keydowns_count_only_for_left_right() {
        assert!(is_user_selection_event("keydown", Some("ArrowLeft"), false));
        assert!(is_user_selection_event(
            "keydown",
            Some("ArrowRight"),
            false
        ));
        assert!(!is_user_selection_event("keydown", Some("Enter"), false));
        assert!(!is_user_selection_event("keydown", Some("Home"), false));
    }

    #[test]
    fn other_event_types_always_count() {
        assert!(is_user_selection_event("pointerdown", None, false));
    }

    #[test]
    fn first_observation_and_no_change_are_unchanged() {
        assert_eq!(
            selection_change::<i32>(false, None, Some(&1), None),
            SelectionChange::Unchanged
        );
        assert_eq!(
            selection_change(true, Some(&1), Some(&1), None),
            SelectionChange::Unchanged
        );
        assert_eq!(
            selection_change::<i32>(true, None, None, None),
            SelectionChange::Unchanged
        );
    }

    #[test]
    fn automatic_change_snaps_deliberate_change_fades() {
        assert_eq!(
            selection_change(true, Some(&1), Some(&2), None),
            SelectionChange::Snap
        );
        let inside = UserSelectionEvent {
            target_inside: true,
            default_prevented: false,
        };
        assert_eq!(
            selection_change(true, Some(&1), Some(&2), Some(inside)),
            SelectionChange::Fade
        );
        // Panel navigation consumed the arrow key before selection changed.
        let consumed = UserSelectionEvent {
            target_inside: false,
            default_prevented: true,
        };
        assert_eq!(
            selection_change(true, Some(&1), Some(&2), Some(consumed)),
            SelectionChange::Fade
        );
        let elsewhere = UserSelectionEvent::default();
        assert_eq!(
            selection_change(true, Some(&1), Some(&2), Some(elsewhere)),
            SelectionChange::Snap
        );
        // Losing the selection entirely is still a change.
        assert_eq!(
            selection_change::<i32>(true, Some(&1), None, None),
            SelectionChange::Snap
        );
    }

    #[test]
    fn labels_fit_sums_tab_widths_against_scaled_room() {
        // Unscaled: 300px of tabs in a 300px row fits, 301 does not
        // (half a pixel of slack).
        assert_eq!(
            labels_fit(true, 300.0, 300.0, 300.0, &[100.0, 200.0]),
            Some(true)
        );
        assert_eq!(
            labels_fit(true, 300.0, 300.0, 300.0, &[100.0, 200.5]),
            Some(true)
        );
        assert_eq!(
            labels_fit(true, 300.0, 300.0, 300.0, &[100.0, 201.0]),
            Some(false)
        );
        // Opening-window scale 0.5: rects and room scale together.
        assert_eq!(
            labels_fit(true, 300.0, 300.0, 150.0, &[50.0, 100.0]),
            Some(true)
        );
        // Border eats into the room: client 290 of offset 300.
        assert_eq!(labels_fit(true, 290.0, 300.0, 300.0, &[295.0]), Some(false));
    }

    #[test]
    fn unmeasurable_row_leaves_fit_unknown() {
        assert_eq!(labels_fit(false, 300.0, 300.0, 300.0, &[1.0]), None);
        assert_eq!(labels_fit(true, 0.0, 300.0, 300.0, &[1.0]), None);
    }

    #[test]
    fn fit_emits_only_on_change_and_marks_resizes() {
        assert_eq!(
            labels_fit_outcome(None, Some(true), false),
            LabelsFitOutcome::Emit {
                fit: true,
                resized: false
            }
        );
        // First fit after mounting hidden is not a resize, even if the
        // measurement was resize-driven.
        assert_eq!(
            labels_fit_outcome(None, Some(false), true),
            LabelsFitOutcome::Emit {
                fit: false,
                resized: false
            }
        );
        assert_eq!(
            labels_fit_outcome(Some(true), Some(false), true),
            LabelsFitOutcome::Emit {
                fit: false,
                resized: true
            }
        );
        assert_eq!(
            labels_fit_outcome(Some(true), Some(true), true),
            LabelsFitOutcome::Unchanged
        );
        assert_eq!(
            labels_fit_outcome(Some(true), None, true),
            LabelsFitOutcome::Unchanged
        );
    }

    #[test]
    fn resize_decisions() {
        // Mounted hidden: measure before paint.
        assert_eq!(resize_action(false, 0.0, &[]), ResizeAction::MeasureNow);
        // A tab resized (font change): schedule.
        assert_eq!(
            resize_action(true, 300.0, &[(false, 80.0)]),
            ResizeAction::ScheduleMeasure
        );
        // The row's width changed: schedule.
        assert_eq!(
            resize_action(true, 300.0, &[(true, 320.0)]),
            ResizeAction::ScheduleMeasure
        );
        // Only the row's height changed: ignore.
        assert_eq!(
            resize_action(true, 300.0, &[(true, 300.0)]),
            ResizeAction::Ignore
        );
        assert_eq!(resize_action(true, 300.0, &[]), ResizeAction::Ignore);
    }
}
