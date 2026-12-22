//! The multiple-tabs action confirmation key, ported from
//! `src/renderer/tabs/multipleTabsActionConfirmation.js`.
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover the branches of the source instead.
//!
//! Caller boundary: the app root provides the confirmation prompt and its
//! open state under this key, and mobile tab surfaces share the desktop
//! prompt for actions affecting several tabs. The prompt itself, and
//! deciding when an action affects enough tabs to need it, stay with the
//! caller; this module names the key and the actions it confirms.

/// The name of the injection key the app root provides the prompt under.
/// In JavaScript it is a `Symbol` with this description, so identity is
/// the key itself rather than the name; the caller keeps that identity.
pub const MULTIPLE_TABS_ACTION_CONFIRMATION_KEY: &str = "multipleTabsActionConfirmation";

/// An action affecting several tabs that the prompt can confirm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultipleTabsAction {
    Close,
    Load,
    Unload,
}

impl MultipleTabsAction {
    pub fn as_str(self) -> &'static str {
        match self {
            MultipleTabsAction::Close => "close",
            MultipleTabsAction::Load => "load",
            MultipleTabsAction::Unload => "unload",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "close" => Some(MultipleTabsAction::Close),
            "load" => Some(MultipleTabsAction::Load),
            "unload" => Some(MultipleTabsAction::Unload),
            _ => None,
        }
    }
}

/// One confirmation the prompt is asked for: how many tabs the action
/// affects, and which action it is. The prompt answers whether to go
/// ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultipleTabsConfirmationRequest {
    pub count: usize,
    pub action: MultipleTabsAction,
}

pub fn confirmation_request(
    count: usize,
    action: MultipleTabsAction,
) -> MultipleTabsConfirmationRequest {
    MultipleTabsConfirmationRequest { count, action }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_the_provided_prompt() {
        assert_eq!(
            MULTIPLE_TABS_ACTION_CONFIRMATION_KEY,
            "multipleTabsActionConfirmation"
        );
    }

    #[test]
    fn actions_round_trip_through_their_names() {
        for (action, name) in [
            (MultipleTabsAction::Close, "close"),
            (MultipleTabsAction::Load, "load"),
            (MultipleTabsAction::Unload, "unload"),
        ] {
            assert_eq!(action.as_str(), name);
            assert_eq!(MultipleTabsAction::parse(name), Some(action));
        }
        assert_eq!(MultipleTabsAction::parse(""), None);
        assert_eq!(MultipleTabsAction::parse("Close"), None);
        assert_eq!(MultipleTabsAction::parse("reload"), None);
    }

    #[test]
    fn request_carries_count_and_action() {
        assert_eq!(
            confirmation_request(12, MultipleTabsAction::Unload),
            MultipleTabsConfirmationRequest {
                count: 12,
                action: MultipleTabsAction::Unload,
            }
        );
    }
}
