//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/LiveRegion.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: Vue rendering stays with the caller (the Leptos/WASM
//! renderer later, around the thin JS player bridge). The source is a
//! component whose whole render is its default slot: state that only the
//! slot reads, like stats that update with playback or a value that
//! changes on every step of a drag, re-renders this part instead of the
//! whole player template. The slot keeps the player's scoped styles and
//! template refs and adds no element of its own. This module records
//! that render contract: the component name, that the default slot is
//! rendered as-is, and that a missing slot renders nothing (the source's
//! `slots.default?.()`).

/// The component's `name`, as registered in the player template.
pub const LIVE_REGION_NAME: &str = "LiveRegion";

/// What one render of the region produces, before the caller turns it
/// into DOM nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveRegionRender<T> {
    /// The default slot's own output, with no wrapper element added.
    Slot(T),
    /// No default slot was given, so nothing renders.
    Empty,
}

impl<T> LiveRegionRender<T> {
    /// Whether this render adds a wrapper element of its own. It never
    /// does, with or without a slot.
    pub fn adds_wrapper_element(&self) -> bool {
        false
    }
}

/// Renders the region: the default slot's output when a slot is present,
/// nothing when it is not. The slot is only invoked when present, as in
/// `slots.default?.()`.
pub fn render_live_region<T>(default_slot: Option<impl FnOnce() -> T>) -> LiveRegionRender<T> {
    match default_slot {
        Some(slot) => LiveRegionRender::Slot(slot()),
        None => LiveRegionRender::Empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn name_matches_source() {
        assert_eq!(LIVE_REGION_NAME, "LiveRegion");
    }

    #[test]
    fn present_slot_renders_its_output_without_a_wrapper() {
        let render = render_live_region(Some(|| "stats"));
        assert_eq!(render, LiveRegionRender::Slot("stats"));
        assert!(!render.adds_wrapper_element());
    }

    #[test]
    fn missing_slot_renders_nothing() {
        let render: LiveRegionRender<&str> = render_live_region(None::<fn() -> &'static str>);
        assert_eq!(render, LiveRegionRender::Empty);
        assert!(!render.adds_wrapper_element());
    }

    #[test]
    fn slot_runs_once_per_render() {
        let calls = Cell::new(0);
        let render = render_live_region(Some(|| {
            calls.set(calls.get() + 1);
            calls.get()
        }));
        assert_eq!(render, LiveRegionRender::Slot(1));
        assert_eq!(calls.get(), 1);
    }
}
