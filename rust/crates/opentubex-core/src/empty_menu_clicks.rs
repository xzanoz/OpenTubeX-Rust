//! Empty-space clicks in custom submenus, ported from
//! `src/renderer/helpers/player/emptyMenuClicks.js`.
//!
//! Shaka's event manager, the menu element and `closest` stay with the
//! caller: it registers the listeners, asks each event target whether it
//! matches [`EmptyMenuClicks::selector`] (through `closest`), feeds the
//! answers in, and runs its go-back action when [`EmptyMenuClicks::click`]
//! says so.

/// The controls whose clicks stay in the menu, before any extra selector
/// the caller adds.
pub const CONTROLS_SELECTOR: &str = "button, input, select, label, .os-scrollbar";

/// The press tracking of one menu: a press that starts on the scrollbar
/// ends in a click on the menu when dragged, so the press target counts
/// as much as the click target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmptyMenuClicks {
    selector: String,
    press_inside_controls: Option<bool>,
}

impl EmptyMenuClicks {
    /// `controls` is a selector of further elements whose clicks stay in
    /// the menu, as in the JavaScript's optional last argument. An empty
    /// selector is dropped, like the JavaScript's `filter(Boolean)`.
    pub fn new(controls: Option<&str>) -> Self {
        let selector = match controls {
            Some(extra) if !extra.is_empty() => format!("{CONTROLS_SELECTOR}, {extra}"),
            _ => CONTROLS_SELECTOR.to_string(),
        };
        Self {
            selector,
            press_inside_controls: None,
        }
    }

    /// The selector the caller passes to `closest` for each event target.
    pub fn selector(&self) -> &str {
        &self.selector
    }

    /// A `pointerdown` on the menu: remember whether its target is inside
    /// the controls.
    pub fn pointer_down(&mut self, target_inside_controls: bool) {
        self.press_inside_controls = Some(target_inside_controls);
    }

    /// A `click` on the menu: whether to go back, which happens only when
    /// neither the click target nor the press target is inside the
    /// controls. The remembered press is spent either way.
    pub fn click(&mut self, target_inside_controls: bool) -> bool {
        let press_inside_controls = self.press_inside_controls.take();
        !target_inside_controls && press_inside_controls != Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_joins_extra_controls() {
        assert_eq!(EmptyMenuClicks::new(None).selector(), CONTROLS_SELECTOR);
        assert_eq!(EmptyMenuClicks::new(Some("")).selector(), CONTROLS_SELECTOR);
        assert_eq!(
            EmptyMenuClicks::new(Some(".volume")).selector(),
            "button, input, select, label, .os-scrollbar, .volume"
        );
    }

    #[test]
    fn click_on_empty_space_goes_back() {
        let mut menu = EmptyMenuClicks::new(None);
        assert!(menu.click(false));
    }

    #[test]
    fn click_on_a_control_stays() {
        let mut menu = EmptyMenuClicks::new(None);
        menu.pointer_down(false);
        assert!(!menu.click(true));
    }

    #[test]
    fn press_on_the_scrollbar_stays_even_when_the_click_lands_outside() {
        let mut menu = EmptyMenuClicks::new(None);
        menu.pointer_down(true);
        assert!(!menu.click(false));
        // The press is spent: the next empty click goes back.
        assert!(menu.click(false));
    }

    #[test]
    fn a_new_press_replaces_the_remembered_one() {
        let mut menu = EmptyMenuClicks::new(None);
        menu.pointer_down(true);
        menu.pointer_down(false);
        assert!(menu.click(false));
    }
}
