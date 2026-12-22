//! Port of the pure logic in
//! `src/renderer/components/FtSubscriptionGroupPrompt/FtSubscriptionGroupPrompt.vue`.
//!
//! Caller boundary: rendering `FtPrompt`, `FtSubscriptionGroupChips`
//! and `FtSubscriptionGroupEditor`, translating the label keys and
//! acting on the emitted `close`/`changed` events stay with the
//! caller. Both props are required in the source. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// Prompt label key.
pub const PROMPT_LABEL_KEY: &str = "Subscription Groups.Add to Group";
/// The prompt sizes itself to its content (`autosize`).
pub const PROMPT_AUTOSIZE: bool = true;
/// Class on the channel-name paragraph.
pub const CHANNEL_NAME_CLASS: &str = "channelName";
/// The channel name's direction follows its own text (`dir="auto"`).
pub const CHANNEL_NAME_DIR: &str = "auto";
/// `role` handed to the group chips.
pub const CHIPS_ROLE: &str = "group";
/// Aria label key for the group chips.
pub const CHIPS_ARIA_LABEL_KEY: &str = "Subscription Groups.Groups";
/// Class on the group chips.
pub const CHIPS_CLASS: &str = "groupChips";
/// Close button label key.
pub const CLOSE_LABEL_KEY: &str = "Close";
/// Close button icon: `['fas', 'xmark']`.
pub const CLOSE_ICON: [&str; 2] = ["fas", "xmark"];

/// Which branch is rendered: the prompt, or the group editor that
/// replaces it right away so it does not wait for the prompt's exit
/// animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Prompt,
    GroupEditor,
}

/// An event from a rendered child, as wired in the template. The
/// caller only forwards events from the branch currently rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildEvent {
    /// Click on the prompt itself (`@click` on `FtPrompt`).
    PromptClick,
    /// Chips report a membership change (`@changed`).
    ChipsChanged,
    /// Chips ask for a new group (`@new-group`).
    ChipsNewGroup,
    /// The Close button.
    CloseButtonClick,
    /// The editor created a group (`@created`).
    EditorCreated,
    /// The editor closed (`@close`).
    EditorClose,
}

/// An event this component emits to its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emitted {
    Close,
    Changed,
}

/// The component state: `groupEditorOpen`, starting closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PromptState {
    pub group_editor_open: bool,
}

impl PromptState {
    pub fn new() -> Self {
        Self::default()
    }

    /// `v-if="!groupEditorOpen"` / `v-else`.
    pub fn view(&self) -> View {
        if self.group_editor_open {
            View::GroupEditor
        } else {
            View::Prompt
        }
    }

    /// Handles a child event the way the template wires it, returning
    /// the event to emit, if any. `@new-group` only opens the editor
    /// and emits nothing; there is no path back to the prompt, the
    /// editor's own close closes the whole prompt.
    pub fn handle(&mut self, event: ChildEvent) -> Option<Emitted> {
        match event {
            ChildEvent::PromptClick | ChildEvent::CloseButtonClick | ChildEvent::EditorClose => {
                Some(Emitted::Close)
            }
            ChildEvent::ChipsChanged | ChildEvent::EditorCreated => Some(Emitted::Changed),
            ChildEvent::ChipsNewGroup => {
                self.group_editor_open = true;
                None
            }
        }
    }
}

/// The channel IDs handed on unchanged: to the chips as `channel-ids`
/// and to the editor as `initial-channel-ids`. Order and duplicates
/// are the caller's, exactly as the prop arrived.
pub fn forwarded_channel_ids<'a>(channel_ids: &'a [&'a str]) -> &'a [&'a str] {
    channel_ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_prompt_with_the_editor_closed() {
        let state = PromptState::new();
        assert!(!state.group_editor_open);
        assert_eq!(state.view(), View::Prompt);
    }

    #[test]
    fn new_group_swaps_the_prompt_for_the_editor_without_emitting() {
        let mut state = PromptState::new();
        assert_eq!(state.handle(ChildEvent::ChipsNewGroup), None);
        assert!(state.group_editor_open);
        assert_eq!(state.view(), View::GroupEditor);
        // Asking again is a no-op; the editor stays open.
        assert_eq!(state.handle(ChildEvent::ChipsNewGroup), None);
        assert_eq!(state.view(), View::GroupEditor);
    }

    #[test]
    fn close_paths_emit_close() {
        for event in [
            ChildEvent::PromptClick,
            ChildEvent::CloseButtonClick,
            ChildEvent::EditorClose,
        ] {
            let mut state = PromptState::new();
            assert_eq!(state.handle(event), Some(Emitted::Close));
            // Closing does not itself flip the view; the parent
            // unmounts the prompt.
            assert_eq!(state.view(), View::Prompt);
        }
    }

    #[test]
    fn change_paths_emit_changed() {
        let mut state = PromptState::new();
        assert_eq!(
            state.handle(ChildEvent::ChipsChanged),
            Some(Emitted::Changed)
        );
        state.handle(ChildEvent::ChipsNewGroup);
        assert_eq!(
            state.handle(ChildEvent::EditorCreated),
            Some(Emitted::Changed)
        );
        // Creating a group leaves the editor open; its close follows.
        assert_eq!(state.view(), View::GroupEditor);
        assert_eq!(state.handle(ChildEvent::EditorClose), Some(Emitted::Close));
    }

    #[test]
    fn channel_ids_forward_unchanged() {
        let ids = ["UCa", "UCb", "UCa"];
        assert_eq!(forwarded_channel_ids(&ids), ["UCa", "UCb", "UCa"]);
        let empty: [&str; 0] = [];
        assert!(forwarded_channel_ids(&empty).is_empty());
        assert_eq!(forwarded_channel_ids(&[""]), [""]);
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(PROMPT_LABEL_KEY, "Subscription Groups.Add to Group");
        assert_eq!([PROMPT_AUTOSIZE], [true]);
        assert_eq!(CHANNEL_NAME_CLASS, "channelName");
        assert_eq!(CHANNEL_NAME_DIR, "auto");
        assert_eq!(CHIPS_ROLE, "group");
        assert_eq!(CHIPS_ARIA_LABEL_KEY, "Subscription Groups.Groups");
        assert_eq!(CHIPS_CLASS, "groupChips");
        assert_eq!(CLOSE_LABEL_KEY, "Close");
        assert_eq!(CLOSE_ICON, ["fas", "xmark"]);
    }
}
