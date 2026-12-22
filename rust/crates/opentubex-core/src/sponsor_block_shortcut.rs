//! What the SponsorBlock Enter shortcut can act on, ported from
//! `src/renderer/helpers/player/sponsorBlockShortcut.js`.
//!
//! Caller boundary: the player reports which SponsorBlock UI is on
//! screen and performs the action for the chosen target; this module
//! only orders the targets. No JavaScript unit test covers this module,
//! so the tests below are derived from the branches of the source.

/// What the Enter shortcut can act on while SponsorBlock UI is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SponsorBlockEnterTarget {
    Prompt,
    Toast,
    Highlight,
}

impl SponsorBlockEnterTarget {
    /// The JavaScript string for this target.
    pub fn as_str(&self) -> &'static str {
        match self {
            SponsorBlockEnterTarget::Prompt => "prompt",
            SponsorBlockEnterTarget::Toast => "toast",
            SponsorBlockEnterTarget::Highlight => "highlight",
        }
    }
}

/// Lists what the Enter shortcut can act on while SponsorBlock UI is on
/// screen, most preferred first.
///
/// Toasts take priority over the highlight button, because the highlight
/// button sticks around for the whole video while a toast is a
/// short-lived notification the user is reacting to.
///
/// More than one target is returned so the caller can fall through when
/// the preferred one turns out to be a no-op, rather than swallowing the
/// key press.
pub fn resolve_sponsor_block_enter_targets(
    has_prompt_toast: bool,
    has_skipped_toast: bool,
    has_highlight: bool,
) -> Vec<SponsorBlockEnterTarget> {
    let mut targets = Vec::new();

    if has_prompt_toast {
        targets.push(SponsorBlockEnterTarget::Prompt);
    }

    if has_skipped_toast {
        targets.push(SponsorBlockEnterTarget::Toast);
    }

    if has_highlight {
        targets.push(SponsorBlockEnterTarget::Highlight);
    }

    targets
}

/// The target the Enter shortcut advertises itself on, i.e. the one whose
/// label gets the hint.
pub fn resolve_sponsor_block_enter_target(
    has_prompt_toast: bool,
    has_skipped_toast: bool,
    has_highlight: bool,
) -> Option<SponsorBlockEnterTarget> {
    resolve_sponsor_block_enter_targets(has_prompt_toast, has_skipped_toast, has_highlight)
        .first()
        .copied()
}

#[cfg(test)]
mod tests {
    use super::SponsorBlockEnterTarget::{Highlight, Prompt, Toast};
    use super::*;

    #[test]
    fn targets_are_ordered_prompt_toast_highlight() {
        assert_eq!(
            resolve_sponsor_block_enter_targets(true, true, true),
            vec![Prompt, Toast, Highlight]
        );
        assert_eq!(
            resolve_sponsor_block_enter_targets(false, true, true),
            vec![Toast, Highlight]
        );
        assert_eq!(
            resolve_sponsor_block_enter_targets(true, false, true),
            vec![Prompt, Highlight]
        );
        assert_eq!(
            resolve_sponsor_block_enter_targets(false, false, true),
            vec![Highlight]
        );
        assert!(resolve_sponsor_block_enter_targets(false, false, false).is_empty());
    }

    #[test]
    fn advertised_target_is_the_first_or_none() {
        assert_eq!(
            resolve_sponsor_block_enter_target(true, true, true),
            Some(Prompt)
        );
        assert_eq!(
            resolve_sponsor_block_enter_target(false, true, true),
            Some(Toast)
        );
        assert_eq!(
            resolve_sponsor_block_enter_target(false, false, true),
            Some(Highlight)
        );
        assert_eq!(
            resolve_sponsor_block_enter_target(false, false, false),
            None
        );
    }

    #[test]
    fn target_strings_match_the_javascript() {
        assert_eq!(Prompt.as_str(), "prompt");
        assert_eq!(Toast.as_str(), "toast");
        assert_eq!(Highlight.as_str(), "highlight");
    }
}
