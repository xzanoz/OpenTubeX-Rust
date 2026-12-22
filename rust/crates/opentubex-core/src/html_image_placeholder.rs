//! Loading placeholders for images in sanitized HTML, ported from
//! `src/renderer/helpers/htmlImagePlaceholder.js`.
//!
//! Caller boundary: the DOM stays with the caller. It queries the
//! images, reads computed styles before mutating anything, builds the
//! placeholder span and sizing image, and wires the load/error
//! listeners, the visibility observer and the deadline timer. This
//! module holds the decisions those steps make: which images need a
//! placeholder, the placeholder's display and dimension values, what
//! happens on load, on error and at attach time, and the per-element
//! cleanup registry (the original's `WeakMap<Element, Set<cleanup>>`,
//! keyed here by caller-chosen element and cleanup IDs; the caller
//! drops an element's entry when the element goes away, where the
//! `WeakMap` would collect it). No JS unit test covers this module
//! directly (`tests/unit/safer-html.test.mjs` stubs it out); the tests
//! below cover the branches of its source.

use std::collections::HashMap;

/// How long a placeholder may shimmer before it shows the static
/// fallback image, so a stalled response leaves no permanent
/// animated loading indication.
pub const FALLBACK_DEADLINE_MS: u64 = 10_000;

/// Classes the placeholder span carries; the fallback removes the
/// shimmer class.
pub const PLACEHOLDER_CLASSES: [&str; 2] = ["htmlImagePlaceholder", "ft-shimmer"];
pub const SHIMMER_CLASS: &str = "ft-shimmer";

/// Attributes removed from the sizing clone of the image.
pub const SIZING_IMAGE_REMOVED_ATTRIBUTES: [&str; 4] = ["srcset", "sizes", "id", "title"];

/// True for a cached, already-decoded image, which needs no
/// placeholder DOM or style reads.
pub fn is_cached_decoded(complete: bool, natural_width: u32) -> bool {
    complete && natural_width > 0
}

/// The placeholder's display value: an inline image's slot becomes
/// inline-block, anything else keeps its computed display.
pub fn placeholder_display(computed_display: &str) -> &str {
    if computed_display == "inline" {
        "inline-block"
    } else {
        computed_display
    }
}

/// The `--html-image-width`/`--html-image-height` value for a
/// `width`/`height` presentation attribute, so stylesheet sizing can
/// still override it: a percentage passes through as written, anything
/// else becomes its `parseInt` value in pixels (`"120"` and `"120px"`
/// both give `"120px"`, an unparseable value gives `"NaNpx"`, as in
/// JavaScript). `None` when the attribute is absent.
pub fn dimension_css_value(attribute: Option<&str>) -> Option<String> {
    let value = attribute?;
    if value.trim_end().ends_with('%') {
        // The original checks `value.trim().endsWith('%')` but keeps
        // the attribute as written.
        Some(value.to_string())
    } else {
        Some(format!("{}px", parse_int_js(value)))
    }
}

/// JavaScript `parseInt(value, 10)` rendered as the original's
/// template literal renders it: leading whitespace and sign, then
/// decimal digits; no digits is `NaN`.
fn parse_int_js(value: &str) -> String {
    let trimmed = value.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return "NaN".to_string();
    }
    // parseInt returns a float; render whole values without a fraction.
    let magnitude: f64 = digits.parse().unwrap_or(f64::INFINITY);
    let parsed = sign as f64 * magnitude;
    if parsed == parsed.trunc() && parsed.abs() < 1e21 {
        format!("{}", parsed as i128)
    } else {
        format!("{parsed}")
    }
}

/// What to do right after attaching a pending image's listeners: it
/// may already have loaded or failed (a missing source is also
/// complete and keeps a permanent fallback), a lazy image waits for
/// first visibility before its deadline starts, and any other image
/// starts its deadline now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachAction {
    DispatchLoad,
    DispatchError,
    ObserveVisibility,
    StartDeadline,
}

pub fn attach_action(complete: bool, natural_width: u32, loading_lazy: bool) -> AttachAction {
    if complete {
        if natural_width > 0 {
            AttachAction::DispatchLoad
        } else {
            AttachAction::DispatchError
        }
    } else if loading_lazy {
        AttachAction::ObserveVisibility
    } else {
        AttachAction::StartDeadline
    }
}

/// What a load event does: a load with no natural width is ignored;
/// otherwise the deadline is cleared, the image's original style is
/// restored and the placeholder is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadAction {
    Ignore,
    RestoreImageAndRemovePlaceholder,
}

pub fn load_action(natural_width: u32) -> LoadAction {
    if natural_width == 0 {
        LoadAction::Ignore
    } else {
        LoadAction::RestoreImageAndRemovePlaceholder
    }
}

/// What an error event does: with alt text the placeholder becomes
/// that text and the image is removed; without it the placeholder
/// shows the static fallback and the image stays hidden (re-inserting
/// the placeholder after its anchor if it was disconnected).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorAction {
    ReplacePlaceholderWithAltText,
    ShowFallback,
}

pub fn error_action(has_alt_text: bool) -> ErrorAction {
    if has_alt_text {
        ErrorAction::ReplacePlaceholderWithAltText
    } else {
        ErrorAction::ShowFallback
    }
}

/// The cleanup registry: pending deadline/visibility cleanups per
/// element, run (and forgotten) when the element's HTML is replaced
/// or it unmounts. A cleanup that already ran removes itself, as
/// `clearLoadingDeadline` deletes itself from the set.
#[derive(Debug, Default)]
pub struct CleanupRegistry {
    cleanups: HashMap<u64, Vec<u64>>,
}

impl CleanupRegistry {
    pub fn new() -> Self {
        CleanupRegistry::default()
    }

    /// Registers a cleanup for an element, creating its set on first
    /// use. Registering the same cleanup twice keeps one entry, as a
    /// JavaScript `Set` does.
    pub fn register(&mut self, element: u64, cleanup: u64) {
        let set = self.cleanups.entry(element).or_default();
        if !set.contains(&cleanup) {
            set.push(cleanup);
        }
    }

    /// A cleanup removing itself after it ran. The element's (possibly
    /// now empty) set stays registered, as in the original.
    pub fn remove(&mut self, element: u64, cleanup: u64) {
        if let Some(set) = self.cleanups.get_mut(&element) {
            set.retain(|&id| id != cleanup);
        }
    }

    /// Forgets an element's cleanups and returns them for the caller
    /// to run, in registration order. Empty when none are registered.
    pub fn cleanup(&mut self, element: u64) -> Vec<u64> {
        self.cleanups.remove(&element).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_decoded_images_skip_placeholders() {
        assert!(is_cached_decoded(true, 640));
        assert!(!is_cached_decoded(true, 0));
        assert!(!is_cached_decoded(false, 640));
        assert!(!is_cached_decoded(false, 0));
    }

    #[test]
    fn inline_becomes_inline_block() {
        assert_eq!(placeholder_display("inline"), "inline-block");
        assert_eq!(placeholder_display("block"), "block");
        assert_eq!(placeholder_display("flex"), "flex");
    }

    #[test]
    fn dimension_values() {
        assert_eq!(dimension_css_value(None), None);
        assert_eq!(dimension_css_value(Some("50%")).as_deref(), Some("50%"));
        assert_eq!(dimension_css_value(Some(" 50% ")).as_deref(), Some(" 50% "));
        assert_eq!(dimension_css_value(Some("120")).as_deref(), Some("120px"));
        assert_eq!(dimension_css_value(Some("120px")).as_deref(), Some("120px"));
        assert_eq!(dimension_css_value(Some("-8")).as_deref(), Some("-8px"));
        assert_eq!(dimension_css_value(Some("")).as_deref(), Some("NaNpx"));
        assert_eq!(dimension_css_value(Some("auto")).as_deref(), Some("NaNpx"));
    }

    #[test]
    fn attach_actions() {
        assert_eq!(attach_action(true, 10, false), AttachAction::DispatchLoad);
        assert_eq!(attach_action(true, 0, true), AttachAction::DispatchError);
        assert_eq!(
            attach_action(false, 0, true),
            AttachAction::ObserveVisibility
        );
        assert_eq!(attach_action(false, 0, false), AttachAction::StartDeadline);
    }

    #[test]
    fn load_and_error_actions() {
        assert_eq!(load_action(0), LoadAction::Ignore);
        assert_eq!(load_action(1), LoadAction::RestoreImageAndRemovePlaceholder);
        assert_eq!(
            error_action(true),
            ErrorAction::ReplacePlaceholderWithAltText
        );
        assert_eq!(error_action(false), ErrorAction::ShowFallback);
    }

    #[test]
    fn cleanup_registry() {
        let mut registry = CleanupRegistry::new();
        assert!(registry.cleanup(1).is_empty());

        registry.register(1, 10);
        registry.register(1, 11);
        registry.register(1, 10);
        registry.register(2, 20);
        // A cleanup that ran removes only itself.
        registry.remove(1, 10);
        assert_eq!(registry.cleanup(1), vec![11]);
        // Forgotten after cleanup; the other element is untouched.
        assert!(registry.cleanup(1).is_empty());
        assert_eq!(registry.cleanup(2), vec![20]);
    }
}
