//! Port of the pure state and presentation logic of
//! `src/renderer/components/WatchPanelSyncButton/WatchPanelSyncButton.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its template, watcher, and handlers.
//!
//! The caller owns Vue, the DOM, the `ResizeObserver`, and
//! localization: it forwards button element changes and resize
//! entries here, renders from the returned presentation, and emits
//! `sync` with the returned focus flag.

/// Transition wrapping the button.
pub const TRANSITION_NAME: &str = "watchPanelSync";
/// Class always on the button.
pub const BUTTON_CLASS: &str = "watchPanelSync";
/// Extra class while the button uses the theme's primary color.
pub const THEMED_CLASS: &str = "themed";
/// The button's `type`.
pub const BUTTON_TYPE: &str = "button";
/// Class of the button icon.
pub const ICON_CLASS: &str = "watchPanelSyncIcon";
/// Default icon, for lists that follow the video time.
pub const DEFAULT_ICON: [&str; 2] = ["fas", "clock"];
/// Translation key of the default label.
pub const DEFAULT_LABEL_KEY: &str = "Chapters.Sync to Video Time";
/// Key whose keydown on the button is stopped.
pub const STOPPED_KEY: &str = "space";

/// The component's props after Vue applies the defaults: `visible`
/// is required, `themed` defaults to `false`, `label` to the empty
/// string, and `icon` to [`DEFAULT_ICON`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchPanelSyncButtonProps {
    pub visible: bool,
    pub themed: bool,
    pub label: String,
    pub icon: Vec<String>,
}

impl WatchPanelSyncButtonProps {
    pub fn new(
        visible: bool,
        themed: Option<bool>,
        label: Option<String>,
        icon: Option<Vec<String>>,
    ) -> Self {
        Self {
            visible,
            themed: themed.unwrap_or(false),
            label: label.unwrap_or_default(),
            icon: icon.unwrap_or_else(|| {
                DEFAULT_ICON
                    .iter()
                    .map(|part| (*part).to_string())
                    .collect()
            }),
        }
    }

    /// What the template renders for these props.
    pub fn presentation(&self) -> WatchPanelSyncButtonPresentation<'_> {
        WatchPanelSyncButtonPresentation {
            // `v-if="visible"` inside the transition.
            rendered: self.visible,
            themed_class: self.themed,
            // `label || $t(...)`: an empty label falls back to the
            // translated default, while a whitespace-only label is
            // truthy in JavaScript and renders as given.
            label: if self.label.is_empty() {
                SyncButtonLabel::DefaultKey
            } else {
                SyncButtonLabel::Custom(&self.label)
            },
            icon: &self.icon,
        }
    }
}

/// The label the button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncButtonLabel<'a> {
    /// Localize [`DEFAULT_LABEL_KEY`].
    DefaultKey,
    /// The caller's label, verbatim.
    Custom(&'a str),
}

/// What the caller renders for the current props.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchPanelSyncButtonPresentation<'a> {
    pub rendered: bool,
    pub themed_class: bool,
    pub label: SyncButtonLabel<'a>,
    pub icon: &'a [String],
}

/// What the caller does with its `ResizeObserver` after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserverAction {
    /// Disconnect, then observe the new button element.
    DisconnectThenObserve,
    /// Disconnect only: no button element, or unmounting.
    Disconnect,
}

/// The `blockSize` model and observer state. The model defaults to
/// `0`; the list keeps room below its last row for the button, whose
/// height follows the Font Size setting and wrapped translations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WatchPanelSyncButtonState {
    block_size: f64,
    observing: bool,
}

impl Default for WatchPanelSyncButtonState {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchPanelSyncButtonState {
    pub fn new() -> Self {
        Self {
            block_size: 0.0,
            observing: false,
        }
    }

    pub fn block_size(&self) -> f64 {
        self.block_size
    }

    pub fn observing(&self) -> bool {
        self.observing
    }

    /// The button ref watcher (`flush: 'post'`): always disconnect
    /// first, then observe the element when one exists. Hiding the
    /// button removes the element, so the watcher disconnects and
    /// the last measured `blockSize` stays as it was.
    pub fn on_button_change(&mut self, element_present: bool) -> ObserverAction {
        self.observing = element_present;
        if element_present {
            ObserverAction::DisconnectThenObserve
        } else {
            ObserverAction::Disconnect
        }
    }

    /// `onBeforeUnmount`: disconnect; the model keeps its value.
    pub fn on_before_unmount(&mut self) -> ObserverAction {
        self.observing = false;
        ObserverAction::Disconnect
    }

    /// A resize callback: the source destructures the first entry
    /// and reads its first border box size. An empty entry list or
    /// an entry without border box sizes throws a `TypeError` in
    /// JavaScript; here it leaves the model unchanged and returns
    /// `None` so the caller can surface the same failure. Sizes are
    /// stored verbatim, including `0` for a hidden button.
    pub fn on_resize(&mut self, entries: &[&[f64]]) -> Option<f64> {
        let block_size = entries.first()?.first().copied()?;
        self.block_size = block_size;
        Some(block_size)
    }
}

/// The `sync` emit payload: whether the button had focus, so the
/// list can keep it. `currentTarget === document.activeElement`.
pub fn sync_payload(button_is_active_element: bool) -> bool {
    button_is_active_element
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_unthemed_with_the_clock_icon_and_default_label() {
        let props = WatchPanelSyncButtonProps::new(true, None, None, None);
        assert!(!props.themed);
        assert_eq!(props.label, "");
        assert_eq!(props.icon, ["fas".to_string(), "clock".to_string()]);
        let presentation = props.presentation();
        assert!(presentation.rendered);
        assert!(!presentation.themed_class);
        assert_eq!(presentation.label, SyncButtonLabel::DefaultKey);
    }

    #[test]
    fn hidden_button_is_not_rendered() {
        let props = WatchPanelSyncButtonProps::new(false, Some(true), None, None);
        let presentation = props.presentation();
        assert!(!presentation.rendered);
        assert!(presentation.themed_class);
    }

    #[test]
    fn custom_label_and_icon_pass_through() {
        let props = WatchPanelSyncButtonProps::new(
            true,
            None,
            Some("Sync".to_string()),
            Some(vec!["fas".to_string(), "list".to_string()]),
        );
        let presentation = props.presentation();
        assert_eq!(presentation.label, SyncButtonLabel::Custom("Sync"));
        assert_eq!(presentation.icon, ["fas".to_string(), "list".to_string()]);
    }

    #[test]
    fn whitespace_label_is_truthy_and_kept() {
        let props = WatchPanelSyncButtonProps::new(true, None, Some(" ".to_string()), None);
        assert_eq!(props.presentation().label, SyncButtonLabel::Custom(" "));
    }

    #[test]
    fn empty_icon_array_stays_empty() {
        // The default factory runs only for an absent prop.
        let props = WatchPanelSyncButtonProps::new(true, None, None, Some(Vec::new()));
        assert!(props.presentation().icon.is_empty());
    }

    #[test]
    fn block_size_starts_at_zero_and_follows_resize_entries() {
        let mut state = WatchPanelSyncButtonState::new();
        assert_eq!(state.block_size(), 0.0);
        assert_eq!(state.on_resize(&[&[42.5]]), Some(42.5));
        assert_eq!(state.block_size(), 42.5);
        // Later entries are ignored, as in the destructuring.
        assert_eq!(state.on_resize(&[&[10.0], &[99.0]]), Some(10.0));
        assert_eq!(state.block_size(), 10.0);
    }

    #[test]
    fn resize_without_entries_leaves_the_model_unchanged() {
        let mut state = WatchPanelSyncButtonState::new();
        state.on_resize(&[&[42.5]]);
        assert_eq!(state.on_resize(&[]), None);
        assert_eq!(state.on_resize(&[&[]]), None);
        assert_eq!(state.block_size(), 42.5);
    }

    #[test]
    fn zero_block_size_is_stored_verbatim() {
        let mut state = WatchPanelSyncButtonState::new();
        state.on_resize(&[&[42.5]]);
        assert_eq!(state.on_resize(&[&[0.0]]), Some(0.0));
        assert_eq!(state.block_size(), 0.0);
    }

    #[test]
    fn button_watcher_disconnects_then_observes() {
        let mut state = WatchPanelSyncButtonState::new();
        assert!(!state.observing());
        assert_eq!(
            state.on_button_change(true),
            ObserverAction::DisconnectThenObserve
        );
        assert!(state.observing());
        assert_eq!(state.on_button_change(false), ObserverAction::Disconnect);
        assert!(!state.observing());
    }

    #[test]
    fn unmount_disconnects_and_keeps_the_measured_size() {
        let mut state = WatchPanelSyncButtonState::new();
        state.on_button_change(true);
        state.on_resize(&[&[42.5]]);
        assert_eq!(state.on_before_unmount(), ObserverAction::Disconnect);
        assert!(!state.observing());
        assert_eq!(state.block_size(), 42.5);
    }

    #[test]
    fn sync_payload_reports_focus() {
        assert!(sync_payload(true));
        assert!(!sync_payload(false));
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(TRANSITION_NAME, "watchPanelSync");
        assert_eq!(DEFAULT_ICON, ["fas", "clock"]);
        assert_eq!(DEFAULT_LABEL_KEY, "Chapters.Sync to Video Time");
        assert_eq!(STOPPED_KEY, "space");
        assert_eq!(BUTTON_TYPE, "button");
    }
}
