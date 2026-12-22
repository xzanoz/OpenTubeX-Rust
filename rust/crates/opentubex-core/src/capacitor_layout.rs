//! Port of `src/renderer/helpers/capacitorLayout.js`.
//!
//! Caller boundary: the caller reads the stored setting value and
//! whether the automatic tablet media query matches; this module only
//! normalizes the mode and decides the layout from it.

/// The layout modes the setting accepts; anything else means `"auto"`.
pub const CAPACITOR_LAYOUT_MODES: [&str; 3] = ["auto", "phone", "tablet"];

/// A missing value (`None`) mirrors `undefined`/`null` in the original,
/// which the mode set does not contain either.
pub fn normalize_capacitor_layout_mode(value: Option<&str>) -> &'static str {
    match value {
        Some("phone") => "phone",
        Some("tablet") => "tablet",
        _ => "auto",
    }
}

/// Whether the tablet layout applies: forced by the `"tablet"` mode, or
/// chosen automatically when the mode is `"auto"` and the caller's
/// automatic tablet query matches.
pub fn uses_capacitor_tablet_layout(mode: Option<&str>, automatic_tablet_match: bool) -> bool {
    let normalized = normalize_capacitor_layout_mode(mode);
    normalized == "tablet" || (normalized == "auto" && automatic_tablet_match)
}

#[cfg(test)]
mod tests {
    use super::*;

    // No JavaScript unit test covers capacitorLayout.js; these mirror
    // the branches of the source directly.
    #[test]
    fn only_the_known_modes_survive_normalization() {
        for mode in CAPACITOR_LAYOUT_MODES {
            assert_eq!(normalize_capacitor_layout_mode(Some(mode)), mode);
        }
        assert_eq!(normalize_capacitor_layout_mode(Some("desktop")), "auto");
        assert_eq!(normalize_capacitor_layout_mode(Some("")), "auto");
        assert_eq!(normalize_capacitor_layout_mode(None), "auto");
    }

    #[test]
    fn tablet_layout_is_forced_or_automatic() {
        assert!(uses_capacitor_tablet_layout(Some("tablet"), false));
        assert!(uses_capacitor_tablet_layout(Some("auto"), true));
        assert!(!uses_capacitor_tablet_layout(Some("auto"), false));
        assert!(!uses_capacitor_tablet_layout(Some("phone"), true));
        // An unknown mode behaves as "auto"
        assert!(uses_capacitor_tablet_layout(Some("desktop"), true));
        assert!(!uses_capacitor_tablet_layout(None, false));
    }
}
