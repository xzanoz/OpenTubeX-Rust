//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/CopyVideoUrlButton.js`.
//!
//! Caller boundary: the Shaka element, DOM, icon, clipboard, and
//! the per-player URL, label, and success-message callbacks stay
//! with the caller. This module holds the context registry's
//! identity rules, what a click does with and without a context,
//! and when the label refreshes. The registry is keyed by the
//! caller's `Controls` identity because Shaka's element registry
//! is global: resolving the owning player at click time keeps
//! several live players from sharing the last-registered video.
//! There is no JavaScript unit test for this file; the tests below
//! follow the source branches.

use std::collections::HashMap;

pub const BUTTON_CLASSES: [&str; 2] = ["copy-video-url-button", "shaka-no-propagation"];
pub const LABEL_CLASSES: [&str; 2] = [
    "shaka-overflow-button-label",
    "shaka-simple-overflow-button-label-inline",
];
/// Class added to the parent menu after a copy, closing it.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// Which backend's URL the button copies, passed unchanged to
/// every context callback together with the timestamp flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Youtube,
    Invidious,
}

impl Backend {
    pub fn as_str(&self) -> &'static str {
        match self {
            Backend::Youtube => "youtube",
            Backend::Invidious => "invidious",
        }
    }
}

/// Contexts by player identity. Each registration also carries the
/// context's own identity: cleanup removes the entry only while
/// that same context is still registered, so a stale cleanup
/// cannot remove a replacement, while re-registering the same
/// context lets either cleanup remove it, as the original's
/// identity comparison does.
#[derive(Debug)]
pub struct ContextRegistry<C> {
    entries: HashMap<u64, (u64, C)>,
}

impl<C> Default for ContextRegistry<C> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<C> ContextRegistry<C> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, controls_id: u64, context_id: u64, context: C) {
        self.entries.insert(controls_id, (context_id, context));
    }

    pub fn get(&self, controls_id: u64) -> Option<&C> {
        self.entries.get(&controls_id).map(|(_, context)| context)
    }

    /// The cleanup returned by registering: removes the entry only
    /// if `context_id` is still the registered context. Returns
    /// whether anything was removed.
    pub fn cleanup(&mut self, controls_id: u64, context_id: u64) -> bool {
        let is_current = matches!(
            self.entries.get(&controls_id),
            Some((registered, _)) if *registered == context_id
        );
        if is_current {
            self.entries.remove(&controls_id);
        }
        is_current
    }
}

/// What a click does. Without a context it does nothing at all,
/// and the parent menu stays open. With one, the URL is copied
/// with the context's success message (which may be `null`) and
/// the parent hides at once: the copy is not awaited, but a
/// synchronous throw from building the URL or message, or from
/// starting the copy, keeps the menu open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    DoNothing,
    CopyAndHideParent,
}

pub fn click_action(has_context: bool) -> ClickAction {
    if has_context {
        ClickAction::CopyAndHideParent
    } else {
        ClickAction::DoNothing
    }
}

/// The label shown and announced: the context's label, or empty
/// when no context is registered. Both the name span and the
/// button's accessible label receive the same value.
pub fn label(context_label: Option<&str>) -> &str {
    context_label.unwrap_or("")
}

/// What refreshes the label: construction, a context menu or
/// submenu opening on the controls, and Shaka's locale changed
/// and updated events. Clicking does not refresh it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelRefreshTrigger {
    Construction,
    ContextMenu,
    SubmenuOpen,
    LocaleChanged,
    LocaleUpdated,
}

pub fn refreshes_label(trigger: LabelRefreshTrigger) -> bool {
    matches!(
        trigger,
        LabelRefreshTrigger::Construction
            | LabelRefreshTrigger::ContextMenu
            | LabelRefreshTrigger::SubmenuOpen
            | LabelRefreshTrigger::LocaleChanged
            | LabelRefreshTrigger::LocaleUpdated
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_names_match_the_callbacks() {
        assert_eq!(Backend::Youtube.as_str(), "youtube");
        assert_eq!(Backend::Invidious.as_str(), "invidious");
    }

    #[test]
    fn stale_cleanup_cannot_remove_a_replacement() {
        let mut registry = ContextRegistry::new();
        registry.register(1, 10, "first");
        registry.register(1, 11, "second");
        assert_eq!(registry.get(1), Some(&"second"));
        assert!(!registry.cleanup(1, 10));
        assert_eq!(registry.get(1), Some(&"second"));
        assert!(registry.cleanup(1, 11));
        assert_eq!(registry.get(1), None);
        assert!(!registry.cleanup(1, 11));
    }

    #[test]
    fn reregistering_the_same_context_lets_either_cleanup_remove_it() {
        let mut registry = ContextRegistry::new();
        registry.register(1, 10, "same");
        registry.register(1, 10, "same");
        assert!(registry.cleanup(1, 10));
        assert_eq!(registry.get(1), None);
        // Players are independent of each other.
        registry.register(1, 10, "one");
        registry.register(2, 10, "two");
        assert!(registry.cleanup(1, 10));
        assert_eq!(registry.get(2), Some(&"two"));
    }

    #[test]
    fn click_and_label_without_a_context() {
        assert_eq!(click_action(false), ClickAction::DoNothing);
        assert_eq!(click_action(true), ClickAction::CopyAndHideParent);
        assert_eq!(label(None), "");
        assert_eq!(label(Some("Copy URL")), "Copy URL");
        assert_eq!(label(Some("")), "");
    }

    #[test]
    fn every_listed_trigger_refreshes_the_label() {
        for trigger in [
            LabelRefreshTrigger::Construction,
            LabelRefreshTrigger::ContextMenu,
            LabelRefreshTrigger::SubmenuOpen,
            LabelRefreshTrigger::LocaleChanged,
            LabelRefreshTrigger::LocaleUpdated,
        ] {
            assert!(refreshes_label(trigger));
        }
    }
}
