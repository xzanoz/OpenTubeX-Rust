//! Pure rules of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/PictureInPictureButton.js`:
//! Shaka's picture-in-picture button with the player menu's switch
//! attached to it.
//!
//! Caller boundary: the Shaka `PipButton` base class, DOM elements,
//! and `appendMenuSwitch` stay with the caller. This module only
//! decides where the switch attaches and the release order.

/// One step of releasing the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseStep {
    /// Release the appended menu switch first.
    MenuSwitch,
    /// Then release the Shaka base button.
    BaseButton,
}

/// Shaka appends the button last and keeps it in a private field, so
/// the switch host is the parent's last element child. With no
/// children there is no host.
pub fn switch_host_index(child_count: usize) -> Option<usize> {
    child_count.checked_sub(1)
}

/// Release order: the menu switch is released before the base button,
/// so the switch never outlives the element it was appended to.
pub fn release_steps() -> [ReleaseStep; 2] {
    [ReleaseStep::MenuSwitch, ReleaseStep::BaseButton]
}

/// Construction plan for the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Construction {
    /// Index of the child that receives the menu switch, if any.
    pub switch_host: Option<usize>,
}

/// Plan construction from the parent's child count after Shaka has
/// appended its button.
pub fn plan_construction(child_count_after_append: usize) -> Construction {
    Construction {
        switch_host: switch_host_index(child_count_after_append),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_attaches_to_last_child() {
        assert_eq!(switch_host_index(1), Some(0));
        assert_eq!(switch_host_index(5), Some(4));
    }

    #[test]
    fn no_children_no_host() {
        assert_eq!(switch_host_index(0), None);
        assert_eq!(plan_construction(0).switch_host, None);
    }

    #[test]
    fn release_switch_before_base() {
        assert_eq!(
            release_steps(),
            [ReleaseStep::MenuSwitch, ReleaseStep::BaseButton]
        );
    }
}
