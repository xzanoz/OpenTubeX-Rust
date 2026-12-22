//! Port of the pure decisions in
//! `src/renderer/components/AmbientBackdrop/AmbientBackdrop.vue`.
//!
//! Caller boundary: the DOM canvas, the Vue watcher and lifecycle, the
//! store getter, and the shared canvas slot itself (see
//! `ambient_backdrop`) stay with the caller. This module holds the
//! classes, the canvas size the component sets on mount, the strength
//! CSS variable value, and when unmounting clears the shared slot.

/// Root element class; the backdrop shows only under the expanded
/// ambient mode root class in CSS.
pub const ROOT_CLASS: &str = "ambientBackdrop";
/// Extra root class while the glow comes from a downloaded video, which
/// content grayscale can spare.
pub const DOWNLOADED_CLASS: &str = "downloadedContent";
/// Canvas class.
pub const CANVAS_CLASS: &str = "ambientBackdropCanvas";
/// The root is `aria-hidden`.
pub const ARIA_HIDDEN: &str = "true";

/// Canvas size set on mount, from `useAmbientMode`'s
/// `AMBIENT_BACKDROP_WIDTH` and `AMBIENT_BACKDROP_HEIGHT`. The canvas is
/// blurred already, so scaling it up in CSS is enough.
pub const CANVAS_WIDTH: u32 = 48;
pub const CANVAS_HEIGHT: u32 = 27;

/// CSS variable the strength watcher sets on the document element.
pub const STRENGTH_VARIABLE: &str = "--ambient-strength";
/// Canvas opacity factor, `calc(0.32 * var(--ambient-strength, 1))`.
pub const OPACITY_FACTOR: f64 = 0.32;

/// Whether the root carries the downloaded-content class.
pub fn root_classes(downloaded: bool) -> Vec<&'static str> {
    if downloaded {
        vec![ROOT_CLASS, DOWNLOADED_CLASS]
    } else {
        vec![ROOT_CLASS]
    }
}

/// The strength variable value, `String(strength / 50)`: the default
/// strength 50 gives `"1"`. JavaScript spells the non-finite results
/// `NaN` and `Infinity`, and negative zero as `0`.
pub fn strength_value(strength: f64) -> String {
    let value = strength / 50.0;
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value == f64::INFINITY {
        return "Infinity".to_string();
    }
    if value == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    value.to_string()
}

/// The shared canvas slot after this component unmounts: cleared only
/// when the slot still holds this component's own canvas, so a newer
/// mount's canvas is left alone. Canvas identity is the caller's ID.
pub fn slot_after_unmount(current: Option<u64>, own: u64) -> Option<u64> {
    if current == Some(own) {
        None
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloaded_adds_its_class() {
        assert_eq!(root_classes(false), ["ambientBackdrop"]);
        assert_eq!(root_classes(true), ["ambientBackdrop", "downloadedContent"]);
    }

    #[test]
    fn strength_scales_by_fifty() {
        assert_eq!(strength_value(50.0), "1");
        assert_eq!(strength_value(25.0), "0.5");
        assert_eq!(strength_value(100.0), "2");
        assert_eq!(strength_value(0.0), "0");
        // String(-0) is "0" in JavaScript.
        assert_eq!(strength_value(-0.0), "0");
        assert_eq!(strength_value(75.0), "1.5");
    }

    #[test]
    fn non_finite_strength_keeps_js_spelling() {
        assert_eq!(strength_value(f64::NAN), "NaN");
        assert_eq!(strength_value(f64::INFINITY), "Infinity");
        assert_eq!(strength_value(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn unmount_clears_only_its_own_canvas() {
        assert_eq!(slot_after_unmount(Some(7), 7), None);
        // A newer mount replaced the slot; leave it.
        assert_eq!(slot_after_unmount(Some(8), 7), Some(8));
        assert_eq!(slot_after_unmount(None, 7), None);
    }
}
