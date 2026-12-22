//! The test toast and watched-comments prompt of
//! `NotificationSettings.vue`
//! (`src/renderer/components/Settings/General/NotificationSettings.vue`)
//! that `notification_settings` left with the caller: the toast
//! position update `showTestToast` waits for, the toast it then
//! shows, and when the watched-comments button and prompt render.
//!
//! Caller boundary: Vue rendering, i18n translation of the message
//! key, the store dispatch, and showing the toast stay with the
//! caller. A pending update is a generation number here, standing in
//! for the dispatch promise the source keeps.

/// The store action a toast position change dispatches.
pub const UPDATE_TOAST_POSITION_ACTION: &str = "updateToastPosition";
/// The test toast's message key; the button carries the same label.
pub const TEST_TOAST_MESSAGE_KEY: &str = "Settings.Theme Settings.Toast Position.Test Toast";
pub const TEST_TOAST_ICON: [&str; 2] = ["fas", "message"];

/// The toast `showTestToast` shows once the update it waited for
/// settles: always important, so it shows even when only important
/// toasts are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestToast {
    pub message_key: &'static str,
    pub icon: [&'static str; 2],
    pub important: bool,
}

/// The toast position update in flight. It starts settled
/// (`Promise.resolve()`), and each change replaces it, so a test
/// toast waits only for the latest change, never an earlier one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToastPositionUpdate {
    latest_generation: u64,
    pending_generation: Option<u64>,
}

impl ToastPositionUpdate {
    pub fn new() -> Self {
        Self::default()
    }

    /// `updateToastPosition`: dispatch the new position and keep its
    /// promise, replacing any earlier one still in flight. Returns
    /// the generation the caller settles with [`Self::settle`].
    pub fn update(&mut self) -> u64 {
        self.latest_generation += 1;
        self.pending_generation = Some(self.latest_generation);
        self.latest_generation
    }

    /// The dispatch settled. An earlier generation settling late does
    /// not clear a newer update still in flight.
    pub fn settle(&mut self, generation: u64) {
        if self.pending_generation == Some(generation) {
            self.pending_generation = None;
        }
    }

    /// `showTestToast`: the generation to wait for (`None` when the
    /// latest update already settled, so the toast shows at once)
    /// and the toast to show after it. A change made after the click
    /// does not extend the wait, as the source reads the promise
    /// once.
    pub fn show_test_toast(&self) -> (Option<u64>, TestToast) {
        (
            self.pending_generation,
            TestToast {
                message_key: TEST_TOAST_MESSAGE_KEY,
                icon: TEST_TOAST_ICON,
                important: true,
            },
        )
    }
}

/// The watched-comments prompt, closed until its button is clicked
/// and closed again by the prompt itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchedCommentsPrompt {
    pub open: bool,
}

impl WatchedCommentsPrompt {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }
}

/// The watched-comments button renders in the reply row's details
/// only while comment reply notifications are on. Whether the row
/// itself renders is `notification_settings::visibility`.
pub fn watched_comments_button_shown(reply_notifications_on: bool) -> bool {
    reply_notifications_on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_toast_before_any_change_shows_at_once() {
        let update = ToastPositionUpdate::new();
        let (wait_for, toast) = update.show_test_toast();
        assert_eq!(wait_for, None);
        assert_eq!(toast.message_key, TEST_TOAST_MESSAGE_KEY);
        assert_eq!(toast.icon, ["fas", "message"]);
        assert!(toast.important);
    }

    #[test]
    fn a_test_toast_waits_for_the_latest_position_update() {
        let mut update = ToastPositionUpdate::new();
        let first = update.update();
        let second = update.update();
        assert_ne!(first, second);
        assert_eq!(update.show_test_toast().0, Some(second));
        // The earlier update settling does not release the wait.
        update.settle(first);
        assert_eq!(update.show_test_toast().0, Some(second));
        update.settle(second);
        assert_eq!(update.show_test_toast().0, None);
    }

    #[test]
    fn a_change_after_the_click_does_not_extend_the_wait() {
        let mut update = ToastPositionUpdate::new();
        let clicked_generation = update.update();
        let (wait_for, _) = update.show_test_toast();
        update.update();
        assert_eq!(wait_for, Some(clicked_generation));
    }

    #[test]
    fn settling_an_unknown_generation_changes_nothing() {
        let mut update = ToastPositionUpdate::new();
        let generation = update.update();
        update.settle(generation + 1);
        assert_eq!(update.show_test_toast().0, Some(generation));
    }

    #[test]
    fn the_watched_comments_prompt_opens_and_closes() {
        let mut prompt = WatchedCommentsPrompt::new();
        assert!(!prompt.open);
        prompt.open();
        assert!(prompt.open);
        prompt.open();
        assert!(prompt.open);
        prompt.close();
        assert!(!prompt.open);
        assert!(watched_comments_button_shown(true));
        assert!(!watched_comments_button_shown(false));
    }
}
