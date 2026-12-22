//! The template structure of `NavigationCustomizer.vue`
//! (`src/renderer/components/NavigationCustomizer/NavigationCustomizer.vue`)
//! that `navigation_customizer` left in the markup: the action buttons,
//! the item picker's menu attributes, each selected row's drag handle
//! and move/remove actions, the reorder status line, and the fixed
//! options under the list.
//!
//! Caller boundary: Vue rendering, i18n translation of the label keys,
//! the store, pointer-drag reordering, and focus calls stay with the
//! caller, which supplies the state flags and executes the clicks.
//! Which items are selected or available, and whether the picker and
//! the phone-history select show, are decided in
//! `navigation_customizer`; this module only assembles what the
//! template binds. There is no direct JavaScript unit test for this
//! component, so the tests follow the template branches.

/// Class on the row holding the add and reset buttons.
pub const ACTIONS_CLASS: &str = "navigationActions";
/// Class on the anchor the item picker popover hangs from.
pub const PICKER_ANCHOR_CLASS: &str = "itemPickerAnchor";
/// Class on the picker popover itself.
pub const PICKER_POPOVER_CLASS: &str = "itemPickerPopover";
/// Class on the picker's scrolling list.
pub const PICKER_LIST_CLASS: &str = "itemPickerList";
/// Class on the picker's list content.
pub const PICKER_CONTENT_CLASS: &str = "itemPickerContent";
/// Class on each picker option button.
pub const PICKER_OPTION_CLASS: &str = "itemPickerOption";
/// Class on each picker option's icon, hidden from assistive tech.
pub const PICKER_ICON_CLASS: &str = "itemPickerIcon";
/// Class on the selected-items list, rendered only when it has items.
pub const SELECTED_ITEMS_CLASS: &str = "selectedItems";
/// Class on each selected row.
pub const SELECTED_ITEM_CLASS: &str = "selectedItem";
/// Extra class on the row being dragged.
pub const DRAGGING_CLASS: &str = "dragging";
/// Attribute naming a selected row's item id.
pub const ITEM_ID_ATTRIBUTE: &str = "data-navigation-item-id";
/// Class on a row's drag handle, hidden from assistive tech.
pub const DRAG_HANDLE_CLASS: &str = "dragHandle";
/// Class on a row's item icon, hidden from assistive tech.
pub const SELECTED_ITEM_ICON_CLASS: &str = "selectedItemIcon";
/// Class on the container of a row's move/remove buttons.
pub const ITEM_ACTIONS_CLASS: &str = "itemActions";
/// Class on each of a row's action buttons.
pub const ITEM_ACTION_CLASS: &str = "itemAction";
/// Class on the reorder announcement line.
pub const REORDER_STATUS_CLASS: &str = "reorderStatus";
/// Class on the fixed options under the list.
pub const FIXED_OPTIONS_CLASS: &str = "fixedNavigationOptions";
/// Class on the navigation-bar labels select.
pub const BAR_LABELS_SELECT_CLASS: &str = "navigationBarLabelsSelect";
/// Class on the phone history buttons select.
pub const PHONE_HISTORY_SELECT_CLASS: &str = "phoneHistoryButtonsSelect";

/// Label key of the add button and of the picker menu itself.
pub const ADD_ITEM_KEY: &str = "Settings.General Settings.Navigation.Add Item";
/// Label key of the reset button.
pub const RESET_KEY: &str = "KeyboardShortcutPrompt.Reset to Defaults";
/// Title key of a row's move-up button, with the item label as its
/// `section` placeholder.
pub const MOVE_UP_KEY: &str = "Home Page.Move section up";
/// Title key of a row's move-down button, likewise.
pub const MOVE_DOWN_KEY: &str = "Home Page.Move section down";
/// Title prefix key of a row's remove button; the item label follows
/// it after a space, untranslated.
pub const REMOVE_KEY: &str = "Search Bar.Remove";

/// The template state the bindings read. `mobile` is
/// `props.layout === 'mobile'`; any other layout takes the desktop
/// fixed option. `show_phone_history` is the picker's companion
/// decision from `navigation_customizer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TemplateState {
    pub picker_open: bool,
    pub available_count: usize,
    pub selected_count: usize,
    pub is_default: bool,
    pub mobile: bool,
    pub show_phone_history: bool,
}

/// The top-level blocks in template order. The selected list renders
/// only with items; the status line always renders, empty or not, so
/// screen readers keep watching it.
pub fn blocks(state: &TemplateState) -> Vec<&'static str> {
    let mut blocks = vec![ACTIONS_CLASS];
    if state.selected_count > 0 {
        blocks.push(SELECTED_ITEMS_CLASS);
    }
    blocks.push(REORDER_STATUS_CLASS);
    blocks.push(FIXED_OPTIONS_CLASS);
    blocks
}

/// The add button's bindings: it opens a menu, reports whether that
/// menu is open and which element it controls, and disables when
/// nothing is left to add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddButton<'a> {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub aria_haspopup: &'static str,
    pub aria_expanded: bool,
    pub aria_controls: &'a str,
    pub disabled: bool,
}

pub fn add_button<'a>(state: &TemplateState, picker_id: &'a str) -> AddButton<'a> {
    AddButton {
        label_key: ADD_ITEM_KEY,
        icon: ["fas", "plus"],
        aria_haspopup: "menu",
        aria_expanded: state.picker_open,
        aria_controls: picker_id,
        disabled: state.available_count == 0,
    }
}

/// The reset button's bindings: secondary theme, disabled while the
/// selection already is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetButton {
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub theme: &'static str,
    pub disabled: bool,
}

pub fn reset_button(state: &TemplateState) -> ResetButton {
    ResetButton {
        label_key: RESET_KEY,
        icon: ["fas", "arrow-rotate-left"],
        theme: "secondary",
        disabled: state.is_default,
    }
}

/// The picker popover's attributes. It is a menu the settings overlay
/// treats as its own escape scope, focusable only by script
/// (`tabindex="-1"`), and its list and content are presentational
/// (`role="none"`) so the options read as the menu's items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickerMenu {
    pub role: &'static str,
    pub tabindex: i32,
    pub aria_label_key: &'static str,
    pub escape_scope: bool,
    pub list_role: &'static str,
    pub content_role: &'static str,
    pub option_role: &'static str,
    pub option_type: &'static str,
}

pub const PICKER_MENU: PickerMenu = PickerMenu {
    role: "menu",
    tabindex: -1,
    aria_label_key: ADD_ITEM_KEY,
    escape_scope: true,
    list_role: "none",
    content_role: "none",
    option_role: "menuitem",
    option_type: "button",
};

/// One of a selected row's action buttons, in template order: move
/// up, move down, remove. The moves disable at the list ends; remove
/// never disables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowAction {
    pub title_key: &'static str,
    pub icon: [&'static str; 2],
    pub theme: &'static str,
    pub disabled: bool,
}

pub fn row_actions(index: usize, count: usize) -> [RowAction; 3] {
    [
        RowAction {
            title_key: MOVE_UP_KEY,
            icon: ["fas", "arrow-up"],
            theme: "base-no-default",
            disabled: index == 0,
        },
        RowAction {
            title_key: MOVE_DOWN_KEY,
            icon: ["fas", "arrow-down"],
            theme: "base-no-default",
            disabled: count == 0 || index + 1 >= count,
        },
        RowAction {
            title_key: REMOVE_KEY,
            icon: ["fas", "xmark"],
            theme: "base-no-default",
            disabled: false,
        },
    ]
}

/// The classes of a selected row: its own class, plus `dragging`
/// while that row is the one being dragged.
pub fn row_classes(dragging: bool) -> Vec<&'static str> {
    let mut classes = vec![SELECTED_ITEM_CLASS];
    if dragging {
        classes.push(DRAGGING_CLASS);
    }
    classes
}

/// The reorder status line's live-region attributes: polite, and the
/// whole line announced as one unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReorderStatus {
    pub role: &'static str,
    pub aria_live: &'static str,
    pub aria_atomic: bool,
}

pub const REORDER_STATUS: ReorderStatus = ReorderStatus {
    role: "status",
    aria_live: "polite",
    aria_atomic: true,
};

/// One fixed option under the list: a compact switch or a select,
/// with the setting it writes and the store action its change
/// dispatches. `inverted` marks the switches whose shown value is
/// the negation of the stored one, in both directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedOption {
    pub label_key: &'static str,
    pub class: Option<&'static str>,
    pub icon: Option<[&'static str; 2]>,
    pub setting_key: &'static str,
    pub dispatch: &'static str,
    pub inverted: bool,
}

/// The fixed options for a layout, in template order. Mobile gets the
/// navigation-bar switches and selects, the phone-history select
/// only where it shows; every other layout gets the single
/// subscriptions switch.
pub fn fixed_options(state: &TemplateState) -> Vec<FixedOption> {
    if !state.mobile {
        return vec![FixedOption {
            label_key: "Settings.General Settings.Navigation.Show Active Subscriptions",
            class: None,
            icon: None,
            setting_key: "hideActiveSubscriptions",
            dispatch: "updateHideActiveSubscriptions",
            inverted: true,
        }];
    }
    let mut options = vec![
        FixedOption {
            label_key: "Settings.General Settings.Navigation.Hide Navigation Bar On Scroll",
            class: None,
            icon: None,
            setting_key: "alwaysShowNavigationBar",
            dispatch: "updateAlwaysShowNavigationBar",
            inverted: true,
        },
        FixedOption {
            label_key: "Settings.General Settings.Navigation.Floating Navigation Bar",
            class: None,
            icon: None,
            setting_key: "floatingNavigationBar",
            dispatch: "updateFloatingNavigationBar",
            inverted: false,
        },
        FixedOption {
            label_key: "Settings.General Settings.Navigation.Navigation Bar Labels",
            class: Some(BAR_LABELS_SELECT_CLASS),
            icon: Some(["fas", "font"]),
            setting_key: "navigationBarLabels",
            dispatch: "updateNavigationBarLabels",
            inverted: false,
        },
    ];
    if state.show_phone_history {
        options.push(FixedOption {
            label_key:
                "Settings.General Settings.Navigation.Phone History Buttons.Phone History Buttons",
            class: Some(PHONE_HISTORY_SELECT_CLASS),
            icon: Some(["fas", "arrow-right"]),
            setting_key: "phoneHistoryButtons",
            dispatch: "updatePhoneHistoryButtons",
            inverted: false,
        });
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> TemplateState {
        TemplateState {
            picker_open: false,
            available_count: 3,
            selected_count: 2,
            is_default: false,
            mobile: false,
            show_phone_history: false,
        }
    }

    #[test]
    fn blocks_keep_the_status_line_without_items() {
        assert_eq!(
            blocks(&state()),
            [
                "navigationActions",
                "selectedItems",
                "reorderStatus",
                "fixedNavigationOptions"
            ]
        );
        let empty = TemplateState {
            selected_count: 0,
            ..state()
        };
        assert_eq!(
            blocks(&empty),
            [
                "navigationActions",
                "reorderStatus",
                "fixedNavigationOptions"
            ]
        );
    }

    #[test]
    fn add_button_reports_the_menu_it_controls() {
        let button = add_button(&state(), "navigation-item-picker-r1");
        assert_eq!(button.aria_haspopup, "menu");
        assert!(!button.aria_expanded);
        assert_eq!(button.aria_controls, "navigation-item-picker-r1");
        assert!(!button.disabled);
        let open = TemplateState {
            picker_open: true,
            available_count: 0,
            ..state()
        };
        let button = add_button(&open, "navigation-item-picker-r1");
        assert!(button.aria_expanded);
        assert!(button.disabled);
    }

    #[test]
    fn reset_button_disables_on_the_default_selection() {
        assert!(!reset_button(&state()).disabled);
        let default = TemplateState {
            is_default: true,
            ..state()
        };
        let button = reset_button(&default);
        assert!(button.disabled);
        assert_eq!(button.theme, "secondary");
        assert_eq!(button.icon, ["fas", "arrow-rotate-left"]);
    }

    #[test]
    fn picker_menu_is_a_script_focusable_escape_scope() {
        assert_eq!(PICKER_MENU.role, "menu");
        assert_eq!(PICKER_MENU.tabindex, -1);
        assert_eq!([PICKER_MENU.escape_scope], [true]);
        assert_eq!(PICKER_MENU.list_role, "none");
        assert_eq!(PICKER_MENU.option_role, "menuitem");
        assert_eq!(PICKER_MENU.aria_label_key, ADD_ITEM_KEY);
    }

    #[test]
    fn row_actions_disable_at_the_ends_only() {
        let first = row_actions(0, 3);
        assert!(first[0].disabled);
        assert!(!first[1].disabled);
        assert!(!first[2].disabled);
        let last = row_actions(2, 3);
        assert!(!last[0].disabled);
        assert!(last[1].disabled);
        // A lone row can move neither way but can still be removed.
        let only = row_actions(0, 1);
        assert!(only[0].disabled && only[1].disabled && !only[2].disabled);
        assert_eq!(only[2].title_key, REMOVE_KEY);
    }

    #[test]
    fn row_classes_mark_only_the_dragged_row() {
        assert_eq!(row_classes(false), ["selectedItem"]);
        assert_eq!(row_classes(true), ["selectedItem", "dragging"]);
    }

    #[test]
    fn reorder_status_is_a_polite_atomic_live_region() {
        assert_eq!(REORDER_STATUS.role, "status");
        assert_eq!(REORDER_STATUS.aria_live, "polite");
        assert_eq!([REORDER_STATUS.aria_atomic], [true]);
    }

    #[test]
    fn desktop_fixed_option_is_the_inverted_subscriptions_switch() {
        let options = fixed_options(&state());
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].setting_key, "hideActiveSubscriptions");
        assert!(options[0].inverted);
        assert_eq!(options[0].class, None);
    }

    #[test]
    fn mobile_fixed_options_follow_the_template_order() {
        let mobile = TemplateState {
            mobile: true,
            ..state()
        };
        let keys: Vec<&str> = fixed_options(&mobile)
            .iter()
            .map(|option| option.setting_key)
            .collect();
        assert_eq!(
            keys,
            [
                "alwaysShowNavigationBar",
                "floatingNavigationBar",
                "navigationBarLabels"
            ]
        );
        let with_history = TemplateState {
            show_phone_history: true,
            ..mobile
        };
        let options = fixed_options(&with_history);
        assert_eq!(options.len(), 4);
        assert_eq!(options[3].setting_key, "phoneHistoryButtons");
        assert_eq!(options[3].class, Some("phoneHistoryButtonsSelect"));
        assert!(options[0].inverted);
        assert!(!options[1].inverted);
    }
}
