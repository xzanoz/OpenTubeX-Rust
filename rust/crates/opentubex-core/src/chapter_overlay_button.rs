//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/ChapterOverlayButton.js`.
//!
//! Caller boundary: the Shaka element, DOM, icon, Vue watchers,
//! translations, and dispatching and listening for events stay
//! with the caller. This module holds the button's state, what it
//! announces, when it hides, and which events refresh it. There is
//! no JavaScript unit test for this file; the tests below follow
//! the source branches.

pub const BUTTON_CLASSES: [&str; 3] = [
    "ft-chapters-button",
    "shaka-no-propagation",
    "shaka-tooltip",
];
pub const ICON_CLASS: &str = "ft-chapters-icon";
pub const CURRENT_TITLE_CLASS: &str = "ft-chapters-current-title";
pub const CHEVRON_CLASS: &str = "ft-chapters-chevron";
/// Decorative chevron text, hidden from assistive technology.
pub const CHEVRON_TEXT: &str = "›";
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
pub const CURRENT_STATE_CLASS: &str = "shaka-current-selection-span";
/// Class toggled while the overlay is open.
pub const OPEN_CLASS: &str = "open";
/// Class hiding the button, toggled by visibility.
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// Event dispatched on click and listened to for state changes;
/// its detail is the new open state.
pub const OVERLAY_EVENT: &str = "setChaptersOverlay";
/// Event announcing a locale change.
pub const LOCALE_EVENT: &str = "localeChanged";
/// Translation keys for the menu name and the two actions.
pub const NAME_KEY: &str = "Chapters.Chapters";
pub const OPEN_KEY: &str = "Chapters.Open Chapters";
pub const CLOSE_KEY: &str = "Chapters.Close Chapters";

/// The button's state. The control stays registered for every
/// video so chapters loading later do not rebuild the player
/// controls; it only hides while no chapters are available.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChapterOverlayButton {
    pub overlay_open: bool,
    pub chapters_available: bool,
    /// Shaka's submenu state, read when visibility updates.
    pub is_sub_menu_opened: bool,
}

/// What the button shows and announces after a string refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonStrings {
    /// Menu label text, from [`NAME_KEY`].
    pub name: String,
    /// Current-selection text and the title beside the icon: both
    /// are the current chapter title, empty included.
    pub current_title: String,
    /// Accessible label: the close action while open, the open
    /// action while closed.
    pub aria_label: String,
    /// `String(overlayOpen)`, as the DOM property receives it.
    pub aria_expanded: &'static str,
    pub open_class: bool,
}

impl ChapterOverlayButton {
    pub fn new(overlay_open: bool, chapters_available: bool) -> Self {
        Self {
            overlay_open,
            chapters_available,
            is_sub_menu_opened: false,
        }
    }

    /// The detail a click dispatches: the negation of the current
    /// state. The button does not flip its own state; it waits
    /// for the event to come back, so two clicks before that echo
    /// dispatch the same detail twice.
    pub fn click_detail(&self) -> bool {
        !self.overlay_open
    }

    /// Applies an overlay event's detail and refreshes the
    /// strings. The detail is taken as given, truthiness aside.
    pub fn on_overlay_event(&mut self, detail_open: bool) {
        self.overlay_open = detail_open;
    }

    /// Whether the hidden class is on: no chapters, or the button
    /// is showing inside an open submenu. Availability checks
    /// recompute the same value.
    pub fn is_hidden(&self) -> bool {
        !self.chapters_available || self.is_sub_menu_opened
    }

    pub fn strings(
        &self,
        name: &str,
        open_label: &str,
        close_label: &str,
        current_chapter_title: &str,
    ) -> ButtonStrings {
        ButtonStrings {
            name: name.to_string(),
            current_title: current_chapter_title.to_string(),
            aria_label: if self.overlay_open {
                close_label.to_string()
            } else {
                open_label.to_string()
            },
            aria_expanded: if self.overlay_open { "true" } else { "false" },
            open_class: self.overlay_open,
        }
    }
}

/// What refreshes the strings: an overlay event, a locale change,
/// the current-title watcher, and construction. Visibility
/// refreshes on the chapters-available watcher, on Shaka's
/// availability check, and at construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshTrigger {
    Construction,
    OverlayEvent,
    LocaleChanged,
    CurrentTitleChanged,
    ChaptersAvailableChanged,
    AvailabilityCheck,
}

pub fn refreshes_strings(trigger: RefreshTrigger) -> bool {
    matches!(
        trigger,
        RefreshTrigger::Construction
            | RefreshTrigger::OverlayEvent
            | RefreshTrigger::LocaleChanged
            | RefreshTrigger::CurrentTitleChanged
    )
}

pub fn refreshes_visibility(trigger: RefreshTrigger) -> bool {
    matches!(
        trigger,
        RefreshTrigger::Construction
            | RefreshTrigger::ChaptersAvailableChanged
            | RefreshTrigger::AvailabilityCheck
    )
}

/// Release order: both watchers stop before the Shaka element
/// itself is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseStep {
    StopCurrentTitleWatch,
    StopChaptersAvailableWatch,
    ReleaseElement,
}

pub fn release_steps() -> [ReleaseStep; 3] {
    [
        ReleaseStep::StopCurrentTitleWatch,
        ReleaseStep::StopChaptersAvailableWatch,
        ReleaseStep::ReleaseElement,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_waits_for_the_event_echo() {
        let mut button = ChapterOverlayButton::new(false, true);
        assert!(button.click_detail());
        // No echo yet: a second click asks for the same thing.
        assert!(button.click_detail());
        button.on_overlay_event(true);
        assert!(!button.click_detail());
        button.on_overlay_event(false);
        assert!(button.click_detail());
    }

    #[test]
    fn hidden_without_chapters_or_inside_a_submenu() {
        let mut button = ChapterOverlayButton::new(false, false);
        assert!(button.is_hidden());
        button.chapters_available = true;
        assert!(!button.is_hidden());
        button.is_sub_menu_opened = true;
        assert!(button.is_hidden());
        button.chapters_available = false;
        assert!(button.is_hidden());
    }

    #[test]
    fn strings_follow_the_open_state() {
        let closed = ChapterOverlayButton::new(false, true);
        assert_eq!(
            closed.strings("Chapters", "Open Chapters", "Close Chapters", "Intro"),
            ButtonStrings {
                name: "Chapters".to_string(),
                current_title: "Intro".to_string(),
                aria_label: "Open Chapters".to_string(),
                aria_expanded: "false",
                open_class: false,
            }
        );
        let open = ChapterOverlayButton::new(true, true);
        let strings = open.strings("Chapters", "Open Chapters", "Close Chapters", "");
        assert_eq!(strings.aria_label, "Close Chapters");
        assert_eq!(strings.aria_expanded, "true");
        assert!(strings.open_class);
        assert_eq!(strings.current_title, "");
    }

    #[test]
    fn triggers_refresh_only_their_own_half() {
        assert!(refreshes_strings(RefreshTrigger::Construction));
        assert!(refreshes_visibility(RefreshTrigger::Construction));
        assert!(refreshes_strings(RefreshTrigger::LocaleChanged));
        assert!(!refreshes_visibility(RefreshTrigger::LocaleChanged));
        assert!(refreshes_visibility(
            RefreshTrigger::ChaptersAvailableChanged
        ));
        assert!(!refreshes_strings(RefreshTrigger::ChaptersAvailableChanged));
        assert!(refreshes_visibility(RefreshTrigger::AvailabilityCheck));
        assert!(!refreshes_strings(RefreshTrigger::AvailabilityCheck));
    }
}
