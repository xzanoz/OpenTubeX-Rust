//! Port of the pure logic of
//! `src/renderer/components/TabBar/CapacitorTabSelectionControls.vue`:
//! which selection actions show, their label keys and icons, disabled
//! states, and the focus/escape decisions.
//!
//! Caller boundary: Vue reactivity, i18n (label keys plus the count to
//! interpolate are returned), DOM focus, and emitting stay with the
//! caller. `count` is a JS number, so negative values behave as in the
//! original (`count > 0` and `count === 1` checks).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionProps {
    pub count: i64,
    pub busy: bool,
    pub can_pin: bool,
    pub can_unpin: bool,
    pub can_load: bool,
    pub can_unload: bool,
    pub can_copy_links: bool,
    pub all_youtube_links: bool,
    /// The phone header offers Select All, the tablet strip has no room.
    pub can_select_all: bool,
    /// Phones show every action in a floating toolbar; the tablet tab
    /// strip keeps the compact row.
    pub floating: bool,
}

/// One menu/toolbar action. `label_count` is the count interpolated into
/// the plural label, when the label takes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionAction {
    pub name: &'static str,
    pub label_key: &'static str,
    pub label_count: Option<i64>,
    pub icon_pack: &'static str,
    pub icon: &'static str,
}

const fn action(
    name: &'static str,
    label_key: &'static str,
    icon: &'static str,
) -> SelectionAction {
    SelectionAction {
        name,
        label_key,
        label_count: None,
        icon_pack: "fas",
        icon,
    }
}

/// The primary actions, filtered to the enabled ones, in menu order.
pub fn actions(props: &SelectionProps) -> Vec<SelectionAction> {
    let candidates = [
        (
            props.can_pin,
            action("pin", "Context Menu.Pin Tabs", "thumbtack"),
        ),
        (
            props.can_unpin,
            action("unpin", "Context Menu.Unpin Tabs", "thumbtack-slash"),
        ),
        (
            props.can_load,
            action("load", "Context Menu.Load Tabs", "download"),
        ),
        (
            props.can_unload,
            action("unload", "Context Menu.Unload Tabs", "right-from-bracket"),
        ),
        (
            props.count > 0,
            action("reload", "Context Menu.Reload Tabs", "arrows-rotate"),
        ),
    ];
    candidates
        .into_iter()
        .filter(|(enabled, _)| *enabled)
        .map(|(_, action)| action)
        .collect()
}

/// Phones keep these in an overflow menu so the toolbar fits narrow
/// screens; the compact row appends them after the primary actions.
pub fn secondary_actions(props: &SelectionProps) -> Vec<SelectionAction> {
    let mut result = Vec::new();
    if props.count > 0 {
        let mut duplicate = action(
            "duplicate",
            if props.count == 1 {
                "Context Menu.Duplicate Tab"
            } else {
                "Context Menu.Duplicate Multiple Tabs"
            },
            "clone",
        );
        if props.count != 1 {
            duplicate.label_count = Some(props.count);
        }
        result.push(duplicate);
    }
    if props.can_copy_links {
        let label_key = match (props.all_youtube_links, props.count == 1) {
            (true, true) => "Context Menu.Copy YouTube Link",
            (true, false) => "Context Menu.Copy YouTube Links",
            (false, true) => "Context Menu.Copy Link",
            (false, false) => "Context Menu.Copy Links",
        };
        result.push(SelectionAction {
            name: "copy-links",
            label_key,
            label_count: None,
            icon_pack: if props.all_youtube_links {
                "fab"
            } else {
                "fas"
            },
            icon: if props.all_youtube_links {
                "youtube"
            } else {
                "link"
            },
        });
    }
    result
}

/// The compact row's menu: primary then secondary actions.
pub fn menu_actions(props: &SelectionProps) -> Vec<SelectionAction> {
    let mut all = actions(props);
    all.extend(secondary_actions(props));
    all
}

/// `closeLabel`: singular for exactly one tab, plural with the count
/// otherwise (including zero and negative counts).
pub fn close_label(count: i64) -> (&'static str, Option<i64>) {
    if count == 1 {
        ("Close Tab", None)
    } else {
        ("Context Menu.Close Multiple Tabs", Some(count))
    }
}

/// The floating toolbar's overflow button only exists when there are
/// secondary actions; the compact row's More button always exists.
pub fn floating_more_visible(props: &SelectionProps) -> bool {
    !secondary_actions(props).is_empty()
}

pub fn floating_more_disabled(props: &SelectionProps) -> bool {
    props.busy
}

pub fn compact_more_disabled(props: &SelectionProps) -> bool {
    props.busy || (props.count == 0 && !props.can_select_all)
}

pub fn close_disabled(props: &SelectionProps) -> bool {
    props.busy || props.count == 0
}

pub fn cancel_disabled(props: &SelectionProps) -> bool {
    props.busy
}

/// What Escape does: nothing while the menu is closed, otherwise stop
/// propagation, prevent default, and close the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeOutcome {
    Ignored,
    CloseMenu,
}

pub fn on_escape(show_actions: bool) -> EscapeOutcome {
    if show_actions {
        EscapeOutcome::CloseMenu
    } else {
        EscapeOutcome::Ignored
    }
}

/// `watch(count)`: an emptied floating selection closes its menu.
pub fn show_actions_after_count_change(props: &SelectionProps, show_actions: bool) -> bool {
    show_actions && !(props.floating && props.count == 0)
}

/// Where focus goes when the menu closes: the More button, or the
/// controls root when that button is disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseFocusTarget {
    MoreButton,
    ControlsRoot,
}

pub fn close_focus_target(more_button_disabled: bool) -> CloseFocusTarget {
    if more_button_disabled {
        CloseFocusTarget::ControlsRoot
    } else {
        CloseFocusTarget::MoreButton
    }
}

/// The toolbar refocus watcher. The running action disables the focused
/// button and pinning/loading swaps it for its opposite, so focus
/// returns to the first enabled toolbar button once buttons settle, but
/// only when focus fell back to the body. While busy the flag survives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefocusOutcome {
    /// Keep waiting (not requested, or still busy).
    Wait,
    /// Clear the flag; focus is somewhere deliberate.
    ClearOnly,
    /// Clear the flag and focus the first enabled toolbar button.
    FocusFirstEnabled,
}

pub fn refocus_outcome(
    refocus_requested: bool,
    busy: bool,
    active_is_body: bool,
) -> RefocusOutcome {
    if !refocus_requested || busy {
        RefocusOutcome::Wait
    } else if active_is_body {
        RefocusOutcome::FocusFirstEnabled
    } else {
        RefocusOutcome::ClearOnly
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(actions: &[SelectionAction]) -> Vec<&str> {
        actions.iter().map(|action| action.name).collect()
    }

    #[test]
    fn primary_actions_filter_and_order() {
        let props = SelectionProps {
            count: 2,
            can_pin: true,
            can_load: true,
            ..SelectionProps::default()
        };
        assert_eq!(names(&actions(&props)), ["pin", "load", "reload"]);
        let none = SelectionProps::default();
        assert!(actions(&none).is_empty());
    }

    #[test]
    fn reload_and_duplicate_need_a_positive_count() {
        for count in [0, -1] {
            let props = SelectionProps {
                count,
                ..SelectionProps::default()
            };
            assert!(actions(&props).is_empty());
            assert!(secondary_actions(&props).is_empty());
        }
    }

    #[test]
    fn duplicate_label_singular_and_plural() {
        let one = SelectionProps {
            count: 1,
            ..SelectionProps::default()
        };
        let duplicate = secondary_actions(&one)[0];
        assert_eq!(duplicate.label_key, "Context Menu.Duplicate Tab");
        assert_eq!(duplicate.label_count, None);

        let many = SelectionProps {
            count: 3,
            ..SelectionProps::default()
        };
        let duplicate = secondary_actions(&many)[0];
        assert_eq!(duplicate.label_key, "Context Menu.Duplicate Multiple Tabs");
        assert_eq!(duplicate.label_count, Some(3));
    }

    #[test]
    fn copy_links_label_and_icon_matrix() {
        let cases = [
            (true, 1, "Context Menu.Copy YouTube Link", "fab", "youtube"),
            (true, 2, "Context Menu.Copy YouTube Links", "fab", "youtube"),
            (false, 1, "Context Menu.Copy Link", "fas", "link"),
            (false, 0, "Context Menu.Copy Links", "fas", "link"),
        ];
        for (all_youtube_links, count, label, pack, icon) in cases {
            let props = SelectionProps {
                count,
                can_copy_links: true,
                all_youtube_links,
                ..SelectionProps::default()
            };
            let copy = *secondary_actions(&props).last().unwrap();
            assert_eq!(copy.label_key, label);
            assert_eq!((copy.icon_pack, copy.icon), (pack, icon));
        }
    }

    #[test]
    fn menu_appends_secondary_after_primary() {
        let props = SelectionProps {
            count: 1,
            can_unpin: true,
            can_copy_links: true,
            ..SelectionProps::default()
        };
        assert_eq!(
            names(&menu_actions(&props)),
            ["unpin", "reload", "duplicate", "copy-links"]
        );
    }

    #[test]
    fn close_label_pluralizes_except_exactly_one() {
        assert_eq!(close_label(1), ("Close Tab", None));
        assert_eq!(
            close_label(0),
            ("Context Menu.Close Multiple Tabs", Some(0))
        );
        assert_eq!(
            close_label(-2),
            ("Context Menu.Close Multiple Tabs", Some(-2))
        );
    }

    #[test]
    fn disabled_states() {
        let empty = SelectionProps::default();
        assert!(compact_more_disabled(&empty));
        assert!(close_disabled(&empty));
        assert!(!cancel_disabled(&empty));
        assert!(!floating_more_visible(&empty));

        let selectable = SelectionProps {
            can_select_all: true,
            ..SelectionProps::default()
        };
        assert!(!compact_more_disabled(&selectable));

        let busy = SelectionProps {
            count: 2,
            busy: true,
            ..SelectionProps::default()
        };
        assert!(floating_more_disabled(&busy));
        assert!(compact_more_disabled(&busy));
        assert!(close_disabled(&busy));
        assert!(cancel_disabled(&busy));
        assert!(floating_more_visible(&busy));
    }

    #[test]
    fn escape_only_closes_an_open_menu() {
        assert_eq!(on_escape(false), EscapeOutcome::Ignored);
        assert_eq!(on_escape(true), EscapeOutcome::CloseMenu);
    }

    #[test]
    fn emptied_floating_selection_closes_menu() {
        let floating_empty = SelectionProps {
            floating: true,
            ..SelectionProps::default()
        };
        assert!(!show_actions_after_count_change(&floating_empty, true));
        let compact_empty = SelectionProps::default();
        assert!(show_actions_after_count_change(&compact_empty, true));
        let floating_some = SelectionProps {
            count: 1,
            floating: true,
            ..SelectionProps::default()
        };
        assert!(show_actions_after_count_change(&floating_some, true));
        assert!(!show_actions_after_count_change(&floating_some, false));
    }

    #[test]
    fn close_focus_falls_back_to_root() {
        assert_eq!(close_focus_target(false), CloseFocusTarget::MoreButton);
        assert_eq!(close_focus_target(true), CloseFocusTarget::ControlsRoot);
    }

    #[test]
    fn refocus_waits_while_busy() {
        assert_eq!(refocus_outcome(false, false, true), RefocusOutcome::Wait);
        assert_eq!(refocus_outcome(true, true, true), RefocusOutcome::Wait);
        assert_eq!(
            refocus_outcome(true, false, true),
            RefocusOutcome::FocusFirstEnabled
        );
        assert_eq!(
            refocus_outcome(true, false, false),
            RefocusOutcome::ClearOnly
        );
    }
}
