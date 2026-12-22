//! Port of the pure presentation logic of
//! `src/renderer/components/WatchSidebarPanel/WatchSidebarPanel.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below cover the branches of its template and prop defaults.
//!
//! The caller owns Vue, the teleport target element, and the phone
//! panel: it renders from the returned presentation and re-emits
//! the panel's `close` payload unchanged.

/// Teleport target used while no dock target is set.
pub const FALLBACK_TARGET: &str = "body";
/// Default transition name; an explicitly passed `null` or empty
/// string disables the transition instead of falling back to this.
pub const DEFAULT_TRANSITION: &str = "sidebar-panel";

/// A prop as Vue delivers it: absent (`undefined`, so the declared
/// default applies) or present with a value, which may itself be
/// `null` for the nullable props.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prop<T> {
    Absent,
    Present(T),
}

/// The component's props after Vue applies the defaults: `icon` and
/// `dockTarget` default to `null`, `phoneEnabled`, `phoneOpen`, and
/// `customHeader` to `false`, and `transition` to
/// [`DEFAULT_TRANSITION`]. `title` is required.
///
/// The dock target is the caller's element identity as a string; an
/// empty string stands for a falsy JavaScript value, which the
/// template's `dockTarget || 'body'` and `!dockTarget` treat the
/// same as `null`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSidebarPanelProps {
    pub title: String,
    pub icon: Option<Vec<String>>,
    pub dock_target: Option<String>,
    pub phone_enabled: bool,
    pub phone_open: bool,
    pub custom_header: bool,
    pub transition: Option<String>,
}

impl WatchSidebarPanelProps {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        title: String,
        icon: Prop<Option<Vec<String>>>,
        dock_target: Prop<Option<String>>,
        phone_enabled: Prop<bool>,
        phone_open: Prop<bool>,
        custom_header: Prop<bool>,
        transition: Prop<Option<String>>,
    ) -> Self {
        Self {
            title,
            icon: match icon {
                Prop::Absent => None,
                Prop::Present(icon) => icon,
            },
            dock_target: match dock_target {
                Prop::Absent => None,
                Prop::Present(target) => target,
            },
            phone_enabled: match phone_enabled {
                Prop::Absent => false,
                Prop::Present(value) => value,
            },
            phone_open: match phone_open {
                Prop::Absent => false,
                Prop::Present(value) => value,
            },
            custom_header: match custom_header {
                Prop::Absent => false,
                Prop::Present(value) => value,
            },
            transition: match transition {
                Prop::Absent => Some(DEFAULT_TRANSITION.to_string()),
                Prop::Present(transition) => transition,
            },
        }
    }

    /// What the template renders for these props.
    pub fn presentation(&self) -> WatchSidebarPanelPresentation<'_> {
        let docked = self
            .dock_target
            .as_deref()
            .is_some_and(|target| !target.is_empty());
        WatchSidebarPanelPresentation {
            teleport_to: if docked {
                self.dock_target.as_deref().unwrap_or(FALLBACK_TARGET)
            } else {
                FALLBACK_TARGET
            },
            teleport_disabled: !docked,
            // `fill` is passed unconditionally.
            fill: true,
            phone_enabled: self.phone_enabled,
            phone_open: self.phone_open,
            custom_header: self.custom_header,
            transition: self
                .transition
                .as_deref()
                .filter(|transition| !transition.is_empty()),
        }
    }
}

/// What the caller renders for the current props.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchSidebarPanelPresentation<'a> {
    /// The teleport `to`: the dock target, or `body` while unset.
    pub teleport_to: &'a str,
    /// The teleport `disabled`: true exactly while undocked.
    pub teleport_disabled: bool,
    /// The phone panel's `fill` prop, always true.
    pub fill: bool,
    pub phone_enabled: bool,
    pub phone_open: bool,
    pub custom_header: bool,
    /// The transition wrapping the slot, when `v-if="transition"`
    /// passes; `None` renders the slot directly.
    pub transition: Option<&'a str>,
}

/// The `close` re-emit: the payload passes through untouched,
/// including `null`.
pub fn close_payload<T>(payload: T) -> T {
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> WatchSidebarPanelProps {
        WatchSidebarPanelProps::new(
            "Chapters".to_string(),
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
        )
    }

    #[test]
    fn defaults_are_undocked_with_the_default_transition() {
        let props = props();
        assert_eq!(props.icon, None);
        assert_eq!(props.dock_target, None);
        assert_eq!(props.transition.as_deref(), Some("sidebar-panel"));
        let presentation = props.presentation();
        assert_eq!(presentation.teleport_to, "body");
        assert!(presentation.teleport_disabled);
        assert!(presentation.fill);
        assert!(!presentation.phone_enabled);
        assert!(!presentation.phone_open);
        assert!(!presentation.custom_header);
        assert_eq!(presentation.transition, Some("sidebar-panel"));
    }

    #[test]
    fn dock_target_enables_the_teleport() {
        let mut props = props();
        props.dock_target = Some("#player-dock".to_string());
        let presentation = props.presentation();
        assert_eq!(presentation.teleport_to, "#player-dock");
        assert!(!presentation.teleport_disabled);
    }

    #[test]
    fn empty_dock_target_is_falsy_like_null() {
        let mut props = props();
        props.dock_target = Some(String::new());
        let presentation = props.presentation();
        assert_eq!(presentation.teleport_to, "body");
        assert!(presentation.teleport_disabled);
    }

    #[test]
    fn explicit_null_transition_disables_it() {
        // Passing null does not trigger the default in Vue.
        let props = WatchSidebarPanelProps::new(
            "Chapters".to_string(),
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Absent,
            Prop::Present(None),
        );
        assert_eq!(props.transition, None);
        assert_eq!(props.presentation().transition, None);
    }

    #[test]
    fn empty_transition_renders_the_slot_directly() {
        let mut props = props();
        props.transition = Some(String::new());
        assert_eq!(props.presentation().transition, None);
    }

    #[test]
    fn custom_transition_and_phone_flags_pass_through() {
        let props = WatchSidebarPanelProps::new(
            "Queue".to_string(),
            Prop::Present(Some(vec!["fas".to_string(), "list".to_string()])),
            Prop::Present(None),
            Prop::Present(true),
            Prop::Present(true),
            Prop::Present(true),
            Prop::Present(Some("fade".to_string())),
        );
        assert_eq!(
            props.icon,
            Some(vec!["fas".to_string(), "list".to_string()])
        );
        let presentation = props.presentation();
        assert_eq!(presentation.transition, Some("fade"));
        assert!(presentation.phone_enabled);
        assert!(presentation.phone_open);
        assert!(presentation.custom_header);
        assert!(presentation.teleport_disabled);
    }

    #[test]
    fn close_payload_passes_through_unchanged() {
        assert_eq!(close_payload(Some("escape")), Some("escape"));
        assert_eq!(close_payload::<Option<&str>>(None), None);
        assert_eq!(close_payload(0), 0);
    }
}
