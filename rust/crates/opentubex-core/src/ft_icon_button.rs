//! Port of the pure decisions in
//! `src/renderer/components/FtIconButton/FtIconButton.vue`.
//!
//! Caller boundary: Vue rendering, DOM measurement, popup placement,
//! focus, timers (the long press), and the mobile context sheet stay
//! with the caller, which passes their verdicts in and carries out the
//! outcomes returned here. An icon prop is the tuple form the template
//! reads (`['fas', 'ellipsis-vertical']`); an object icon, or none, is
//! `None` where a tuple is taken. There is no JS unit test for this
//! component; the tests below follow the source branches.

/// The events the component emits.
pub const EMITS: [&str; 3] = ["click", "disabled-click", "dropdown-open"];

/// The `icon` prop default.
pub const DEFAULT_ICON: [&str; 2] = ["fas", "ellipsis-vertical"];

/// The `theme` prop default.
pub const DEFAULT_THEME: &str = "base";

/// The `padding` prop default, in pixels.
pub const DEFAULT_PADDING: f64 = 10.0;

/// The `size` prop default, in pixels.
pub const DEFAULT_SIZE: f64 = 20.0;

/// The `dropdownPositionX` prop default.
pub const DEFAULT_DROPDOWN_POSITION_X: &str = "center";

/// The `dropdownPositionY` prop default.
pub const DEFAULT_DROPDOWN_POSITION_Y: &str = "bottom";

/// The `dropdownClass` prop default.
pub const DEFAULT_DROPDOWN_CLASS: &str = "";

/// The media query that switches the dropdown to a modal.
pub const MODAL_LAYOUT_QUERY: &str = "(max-width: 900px), (max-height: 600px)";

/// JS truthiness of a number: zero and `NaN` are falsy.
fn truthy_number(value: f64) -> bool {
    value != 0.0 && !value.is_nan()
}

/// A JS number in a template string or style value.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// One `dropdownOptions` entry, as the template and the mobile sheet
/// read it. `active` keeps its JS number form: any nonzero value is
/// truthy, and it is passed through as the checked state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropdownOption {
    /// `'divider'` for a divider; anything else (including the absent
    /// type) is a label/value entry.
    pub kind: Option<String>,
    pub label: Option<String>,
    pub value: Option<String>,
    pub icon: Option<Vec<String>>,
    pub active: Option<f64>,
    pub disabled: Option<bool>,
    pub wrap_label: Option<bool>,
}

impl DropdownOption {
    pub fn is_divider(&self) -> bool {
        self.kind.as_deref() == Some("divider")
    }

    /// `option.active` as a boolean.
    pub fn is_active(&self) -> bool {
        self.active.is_some_and(truthy_number)
    }

    /// `!option.disabled`.
    pub fn is_enabled(&self) -> bool {
        self.disabled != Some(true)
    }
}

/// One action of the phone bottom sheet (`mobileDropdownActions`).
#[derive(Clone, Debug, PartialEq)]
pub enum MobileAction {
    Separator,
    Item {
        label: Option<String>,
        icon: Option<Vec<String>>,
        checked: Option<f64>,
        enabled: bool,
        /// The dropdown value choosing this action emits as `click`.
        value: Option<String>,
    },
}

/// The check icon an active option shows instead of its own.
pub fn check_icon() -> Vec<String> {
    vec!["fas".to_string(), "check".to_string()]
}

/// The icon an option shows: a check while active, else its own.
pub fn option_icon(option: &DropdownOption) -> Option<Vec<String>> {
    if option.is_active() {
        Some(check_icon())
    } else {
        option.icon.clone()
    }
}

/// `mobileDropdownActions`: the caller's own `mobileActions` when
/// given (even an empty list, which is truthy in JS), else the
/// dropdown options mapped to sheet actions.
pub fn mobile_dropdown_actions(
    mobile_actions: Option<Vec<MobileAction>>,
    dropdown_options: &[DropdownOption],
) -> Vec<MobileAction> {
    if let Some(actions) = mobile_actions {
        return actions;
    }
    dropdown_options
        .iter()
        .map(|option| {
            if option.is_divider() {
                MobileAction::Separator
            } else {
                MobileAction::Item {
                    label: option.label.clone(),
                    icon: option_icon(option),
                    checked: option.active,
                    enabled: option.is_enabled(),
                    value: option.value.clone(),
                }
            }
        })
        .collect()
}

/// Whether the button is the kebab menu (`isKebabMenu`): a tuple icon
/// whose name is `ellipsis-vertical`.
pub fn is_kebab_menu(icon: Option<&[&str]>) -> bool {
    icon.is_some_and(|icon| icon.get(1) == Some(&"ellipsis-vertical"))
}

/// Whether this button owns the phone sheet (`ownsPhoneSheet`).
pub fn owns_phone_sheet(mobile_sheet: bool, phone_layout: bool) -> bool {
    mobile_sheet && phone_layout
}

/// Whether the dropdown is portaled out of the button (`portaledDropdown`).
pub fn portaled_dropdown(dropdown_portal: bool, has_fullscreen_target: bool) -> bool {
    dropdown_portal || has_fullscreen_target
}

/// Whether CSS anchor positioning places the dropdown
/// (`usesDropdownAnchor`): supported, portaled, and not fullscreen.
pub fn uses_dropdown_anchor(
    supports_anchor_positioning: bool,
    portaled: bool,
    has_fullscreen_target: bool,
) -> bool {
    supports_anchor_positioning && portaled && !has_fullscreen_target
}

/// Whether the dropdown becomes a modal (`useModal`).
pub fn use_modal(
    dropdown_modal_on_mobile: bool,
    modal_layout: bool,
    has_fullscreen_target: bool,
) -> bool {
    dropdown_modal_on_mobile && modal_layout && !has_fullscreen_target
}

/// The state and verdicts `handleIconClick` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconClickInput {
    pub settings_overlay_active: bool,
    pub disabled: bool,
    pub open_on_right_or_long_click: bool,
    pub is_right_or_long_click: bool,
    pub force_dropdown: bool,
    pub dropdown_option_count: usize,
    pub dropdown_shown: bool,
    /// `props.mobileActions` is set (an empty list counts: it is
    /// truthy in JS).
    pub has_mobile_actions: bool,
    pub has_default_slot: bool,
    /// `usesMobileContextSheet()`.
    pub uses_mobile_context_sheet: bool,
    pub dropdown_modal_on_mobile: bool,
    pub use_modal: bool,
    pub owns_phone_sheet: bool,
}

/// What `handleIconClick` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconClickOutcome {
    /// A settings overlay covers the button: nothing happens, not even
    /// the disabled click.
    Ignored,
    /// Emit `disabled-click`.
    DisabledClick,
    /// Open the phone context sheet and emit `dropdown-open`.
    OpenMobileSheet,
    /// Toggle the dropdown. `look_up_fullscreen_target` tells the
    /// caller to resolve the fullscreen ancestor before opening, as
    /// the source does for modal-on-mobile dropdowns; `focus_dropdown`
    /// is the next-tick focus of a plain dropdown.
    ToggleDropdown {
        shown: bool,
        emit_open: bool,
        look_up_fullscreen_target: bool,
        focus_dropdown: bool,
    },
    /// Emit `click`.
    Click,
}

/// `handleIconClick`. The caller cancels any long press first when the
/// outcome is not [`IconClickOutcome::Ignored`] or
/// [`IconClickOutcome::DisabledClick`], as the source does.
pub fn handle_icon_click(input: IconClickInput) -> IconClickOutcome {
    if !input.settings_overlay_active {
        return IconClickOutcome::Ignored;
    }
    if input.disabled {
        return IconClickOutcome::DisabledClick;
    }
    let opens_dropdown = (!input.open_on_right_or_long_click || input.is_right_or_long_click)
        && (input.force_dropdown || input.dropdown_option_count > 0);
    if !opens_dropdown {
        return IconClickOutcome::Click;
    }
    if !input.dropdown_shown
        && (input.has_mobile_actions || !input.has_default_slot)
        && input.uses_mobile_context_sheet
    {
        return IconClickOutcome::OpenMobileSheet;
    }
    let shown = !input.dropdown_shown;
    IconClickOutcome::ToggleDropdown {
        shown,
        emit_open: shown,
        look_up_fullscreen_target: !input.dropdown_shown && input.dropdown_modal_on_mobile,
        focus_dropdown: shown && !input.use_modal && !input.owns_phone_sheet,
    }
}

/// Whether a context-menu event opens the menu (`handleIconContextMenu`):
/// the Menu key and a gamepad's menu button report button `-1`, which
/// pointerdown does not handle.
pub fn context_menu_opens(open_on_right_or_long_click: bool, button: i64) -> bool {
    open_on_right_or_long_click && button == -1
}

/// What a pointerdown on the button starts (`handleIconPointerDown`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerDownOutcome {
    Ignored,
    /// Right button: open what a right click opens, at once.
    OpenRightClick,
    /// Anything else arms the long press.
    ArmLongPress,
}

/// `handleIconPointerDown`.
pub fn handle_icon_pointer_down(
    settings_overlay_active: bool,
    open_on_right_or_long_click: bool,
    button: i64,
) -> PointerDownOutcome {
    if !settings_overlay_active || !open_on_right_or_long_click {
        return PointerDownOutcome::Ignored;
    }
    if button == 2 {
        PointerDownOutcome::OpenRightClick
    } else {
        PointerDownOutcome::ArmLongPress
    }
}

/// Whether the long press may fire: only while no settings overlay
/// covers the button.
pub fn long_press_may_fire(settings_overlay_active: bool) -> bool {
    settings_overlay_active
}

/// Which edge of the button the menu lines up with, by the side it
/// extends to (`DROPDOWN_ALIGNMENTS`); `center` and anything else align
/// to neither.
pub fn dropdown_alignment(dropdown_position_x: &str) -> &'static str {
    match dropdown_position_x {
        "left" => "-end",
        "right" => "-start",
        _ => "",
    }
}

/// The placement string handed to the popup placer: `top` only for the
/// top position, `bottom` otherwise, plus the alignment suffix.
pub fn dropdown_placement(dropdown_position_x: &str, dropdown_position_y: &str) -> String {
    let side = if dropdown_position_y == "top" {
        "top"
    } else {
        "bottom"
    };
    format!("{side}{}", dropdown_alignment(dropdown_position_x))
}

/// The gap between button and menu: a fixed 4px for portaled menus,
/// else the distance the in-page classes already leave.
pub fn dropdown_gap(
    portaled: bool,
    dropdown_position_y: &str,
    container_top: f64,
    container_bottom: f64,
    rect_top: f64,
    rect_bottom: f64,
) -> f64 {
    if portaled {
        4.0
    } else if dropdown_position_y == "top" {
        container_top - rect_bottom
    } else {
        rect_top - container_bottom
    }
}

/// The horizontal shift that keeps an in-page menu in the viewport.
pub fn dropdown_offset_x(placed_left: f64, min_left: f64, max_left: f64) -> f64 {
    placed_left.clamp(min_left, max_left) - placed_left
}

/// The transform that moves an in-page menu to its placed position.
pub fn dropdown_transform(offset_x: f64, top: f64, placed_top: f64) -> String {
    format!(
        "translate({}px, {}px)",
        js_number(offset_x),
        js_number(top - placed_top)
    )
}

/// The top a placed menu gets: a fullscreen player docks its menus to
/// the bottom edge (`placement.limits.maxTop`).
pub fn dropdown_top(fullscreen: bool, placed_top: f64, max_top: f64) -> f64 {
    if fullscreen {
        max_top
    } else {
        placed_top
    }
}

/// Whether a placement result is still applied: the latest request,
/// with the dropdown still shown and still the same element.
pub fn placement_applies(request: u64, latest_request: u64, shown: bool, same_menu: bool) -> bool {
    request == latest_request && shown && same_menu
}

/// Whether focus leaving closes the dropdown (`handleDropdownFocusOut`).
/// Focus inside the control, or inside a context menu opened over it,
/// keeps it open; modal and phone-sheet dropdowns close their own way.
pub fn focus_out_closes(
    use_modal: bool,
    owns_phone_sheet: bool,
    dropdown_shown: bool,
    focus_stays_in_control: bool,
) -> bool {
    !use_modal && !owns_phone_sheet && dropdown_shown && !focus_stays_in_control
}

/// What choosing a dropdown option does (`handleDropdownClick`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropdownClickOutcome {
    /// A settings overlay covers the button.
    Ignored,
    /// A disabled option: in a modal the click also stops propagating,
    /// so the modal stays open.
    Disabled { stop_propagation: bool },
    /// Emit `click` with the value, and close.
    Choose { value: Option<String> },
}

/// `handleDropdownClick`.
pub fn handle_dropdown_click(
    settings_overlay_active: bool,
    option: &DropdownOption,
    use_modal: bool,
) -> DropdownClickOutcome {
    if !settings_overlay_active {
        return DropdownClickOutcome::Ignored;
    }
    if option.disabled == Some(true) {
        return DropdownClickOutcome::Disabled {
            stop_propagation: use_modal,
        };
    }
    DropdownClickOutcome::Choose {
        value: option.value.clone(),
    }
}

/// Whether Escape returns focus to the button (`handleDropdownEscape`):
/// only while no settings overlay covers it.
pub fn escape_restores_focus(settings_overlay_active: bool) -> bool {
    settings_overlay_active
}

/// Whether the exposed `hideDropdown` also closes the phone sheet:
/// when the caller supplied its own mobile actions.
pub fn hide_closes_mobile_sheet(has_mobile_actions: bool) -> bool {
    has_mobile_actions
}

/// Whether unmounting closes the phone sheet: when there are mobile
/// actions or dropdown options to have opened it with.
pub fn unmount_closes_mobile_sheet(has_mobile_actions: bool, dropdown_option_count: usize) -> bool {
    has_mobile_actions || dropdown_option_count > 0
}

/// What the `dropdownShown` watcher settles: a plain dropdown stays
/// rendered for its close animation; modal and phone-sheet dropdowns
/// drop the fullscreen target instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownWatchOutcome {
    pub rendered: bool,
    pub clear_fullscreen_target: bool,
}

/// The `dropdownShown` watcher.
pub fn shown_watch(shown: bool, use_modal: bool, owns_phone_sheet: bool) -> ShownWatchOutcome {
    if shown && !use_modal && !owns_phone_sheet {
        ShownWatchOutcome {
            rendered: true,
            clear_fullscreen_target: false,
        }
    } else {
        ShownWatchOutcome {
            rendered: false,
            clear_fullscreen_target: true,
        }
    }
}

/// Whether a dropdown transition is animated by the caller or finishes
/// at once (`finishDropdownTransition`).
pub fn transition_is_animated(animated_dropdown: bool) -> bool {
    animated_dropdown
}

/// The CSS anchor name for the dropdown.
pub fn dropdown_anchor(id: &str) -> String {
    format!("--icon-menu-{id}")
}

/// The button's `anchorName` style: set while the dropdown is shown or
/// still rendered for its close animation.
pub fn button_anchor_name(id: &str, shown: bool, rendered: bool) -> Option<String> {
    (shown || rendered).then(|| dropdown_anchor(id))
}

/// The button's `padding` style (`padding + 'px'`).
pub fn padding_style(padding: f64) -> String {
    format!("{}px", js_number(padding))
}

/// The button's `fontSize` style (`size + 'px'`).
pub fn font_size_style(size: f64) -> String {
    format!("{}px", js_number(size))
}

/// Whether the button carries the `pressed` class.
pub fn button_pressed(open_on_right_or_long_click: bool, dropdown_shown: bool) -> bool {
    open_on_right_or_long_click && dropdown_shown
}

/// The button's `aria-expanded`: the prop when given, else the
/// dropdown state (`ariaExpanded ?? dropdownShown`).
pub fn aria_expanded(aria_expanded: Option<bool>, dropdown_shown: bool) -> bool {
    aria_expanded.unwrap_or(dropdown_shown)
}

/// The button's `data-dropdown-open`: `dropdownShown || null`.
pub fn data_dropdown_open(dropdown_shown: bool) -> Option<bool> {
    dropdown_shown.then_some(true)
}

/// Which dropdown surface renders, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropdownSurface {
    /// Nothing: a settings overlay covers the button, or it is closed.
    None,
    /// The caller's slot in the phone sheet.
    PhoneSheetSlot,
    /// The modal prompt.
    ModalPrompt,
    /// The teleported (or in-page) dropdown layer.
    Layer,
}

/// The template's surface choice. The layer also renders while closing
/// (`dropdownRendered`), but the modal and phone sheet only while
/// shown.
pub fn dropdown_surface(
    settings_overlay_active: bool,
    shown: bool,
    rendered: bool,
    owns_phone_sheet: bool,
    use_modal: bool,
) -> DropdownSurface {
    if !settings_overlay_active {
        return DropdownSurface::None;
    }
    if shown && owns_phone_sheet {
        DropdownSurface::PhoneSheetSlot
    } else if shown && use_modal {
        DropdownSurface::ModalPrompt
    } else if (shown || rendered) && !owns_phone_sheet && !use_modal {
        DropdownSurface::Layer
    } else {
        DropdownSurface::None
    }
}

/// The dropdown layer's role: a dialog only in fullscreen.
pub fn layer_role(has_fullscreen_target: bool) -> Option<&'static str> {
    has_fullscreen_target.then_some("dialog")
}

/// Whether the options list renders inside a surface: only with
/// options to show.
pub fn shows_options_list(dropdown_option_count: usize) -> bool {
    dropdown_option_count > 0
}

/// An option row's role in the layer list.
pub fn option_role(option: &DropdownOption) -> &'static str {
    if option.is_divider() {
        "separator"
    } else {
        "option"
    }
}

/// An option row's `tabindex` in the layer list: dividers and disabled
/// options are skipped by Tab. In the modal list every row is `-1`.
pub fn option_tab_index(option: &DropdownOption, modal: bool) -> i64 {
    if modal || option.is_divider() || option.disabled == Some(true) {
        -1
    } else {
        0
    }
}

/// Whether an option row shows its icon column (`option.icon ||
/// option.active`).
pub fn option_shows_icon_column(option: &DropdownOption) -> bool {
    option.icon.is_some() || option.is_active()
}

/// The classes an option row carries, by the template's bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionClasses {
    pub divider: bool,
    pub item: bool,
    pub has_icon: bool,
    pub active: bool,
    pub disabled: bool,
}

/// An option row's classes.
pub fn option_classes(option: &DropdownOption) -> OptionClasses {
    OptionClasses {
        divider: option.is_divider(),
        item: !option.is_divider(),
        has_icon: option.icon.is_some(),
        active: option.is_active(),
        disabled: option.disabled == Some(true),
    }
}

/// Whether an option's label wraps (`wrapLabel`).
pub fn option_wraps_label(option: &DropdownOption) -> bool {
    option.wrap_label == Some(true)
}

/// The dropdown's position classes, by the template's bindings. A
/// position outside the known values sets none of its axis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropdownClasses {
    pub kebab_menu: bool,
    pub left: bool,
    pub right: bool,
    pub center: bool,
    pub bottom: bool,
    pub top: bool,
    pub portal: bool,
    pub has_fixed_header: bool,
    /// The custom `dropdownClass`, when non-empty.
    pub custom: Option<String>,
}

/// The dropdown element's classes.
pub fn dropdown_classes(
    icon: Option<&[&str]>,
    dropdown_position_x: &str,
    dropdown_position_y: &str,
    portaled: bool,
    has_dropdown_header_slot: bool,
    dropdown_class: &str,
) -> DropdownClasses {
    DropdownClasses {
        kebab_menu: is_kebab_menu(icon),
        left: dropdown_position_x == "left",
        right: dropdown_position_x == "right",
        center: dropdown_position_x == "center",
        bottom: dropdown_position_y == "bottom",
        top: dropdown_position_y == "top",
        portal: portaled,
        has_fixed_header: has_dropdown_header_slot,
        custom: (!dropdown_class.is_empty()).then(|| dropdown_class.to_string()),
    }
}

/// The teleport target: the fullscreen element when there is one, else
/// the app root. `None` here means the app root (`.app`).
pub fn teleport_target(has_fullscreen_target: bool) -> Option<&'static str> {
    if has_fullscreen_target {
        None
    } else {
        Some(".app")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(value: &str) -> DropdownOption {
        DropdownOption {
            label: Some(value.to_string()),
            value: Some(value.to_string()),
            ..DropdownOption::default()
        }
    }

    fn click_input() -> IconClickInput {
        IconClickInput {
            settings_overlay_active: true,
            dropdown_option_count: 2,
            has_default_slot: true,
            ..IconClickInput::default()
        }
    }

    #[test]
    fn mobile_actions_map_options_unless_the_caller_supplies_them() {
        let mut active = option("a");
        active.active = Some(1.0);
        active.icon = Some(vec!["fas".to_string(), "star".to_string()]);
        let mut disabled = option("b");
        disabled.disabled = Some(true);
        let divider = DropdownOption {
            kind: Some("divider".to_string()),
            ..DropdownOption::default()
        };
        let actions = mobile_dropdown_actions(None, &[active, disabled, divider]);
        assert_eq!(
            actions[0],
            MobileAction::Item {
                label: Some("a".to_string()),
                // An active option shows a check, not its own icon.
                icon: Some(check_icon()),
                checked: Some(1.0),
                enabled: true,
                value: Some("a".to_string()),
            }
        );
        assert_eq!(
            actions[1],
            MobileAction::Item {
                label: Some("b".to_string()),
                icon: None,
                checked: None,
                enabled: false,
                value: Some("b".to_string()),
            }
        );
        assert_eq!(actions[2], MobileAction::Separator);
        // The caller's list wins, even when empty.
        assert!(mobile_dropdown_actions(Some(Vec::new()), &[option("a")]).is_empty());
        // `active: 0` and `NaN` are falsy: no check, checked passes through.
        let mut zero = option("z");
        zero.active = Some(0.0);
        assert!(!zero.is_active());
        assert_eq!(option_icon(&zero), None);
        zero.active = Some(f64::NAN);
        assert!(!zero.is_active());
        zero.active = Some(-1.0);
        assert!(zero.is_active());
    }

    #[test]
    fn kebab_menu_needs_the_ellipsis_tuple() {
        assert!(is_kebab_menu(Some(&DEFAULT_ICON)));
        assert!(!is_kebab_menu(Some(&["fas", "star"])));
        assert!(!is_kebab_menu(Some(&["fas"])));
        assert!(!is_kebab_menu(Some(&[])));
        assert!(!is_kebab_menu(None));
    }

    #[test]
    fn surface_verdicts_combine_their_flags() {
        assert!(owns_phone_sheet(true, true));
        assert!(!owns_phone_sheet(true, false));
        assert!(portaled_dropdown(false, true));
        assert!(!portaled_dropdown(false, false));
        assert!(uses_dropdown_anchor(true, true, false));
        assert!(!uses_dropdown_anchor(true, true, true));
        assert!(!uses_dropdown_anchor(false, true, false));
        assert!(use_modal(true, true, false));
        assert!(!use_modal(true, true, true));
        assert!(!use_modal(false, true, false));
    }

    #[test]
    fn icon_click_opens_toggles_and_clicks() {
        assert_eq!(
            handle_icon_click(click_input()),
            IconClickOutcome::ToggleDropdown {
                shown: true,
                emit_open: true,
                look_up_fullscreen_target: false,
                focus_dropdown: true,
            }
        );
        let mut shown = click_input();
        shown.dropdown_shown = true;
        assert_eq!(
            handle_icon_click(shown),
            IconClickOutcome::ToggleDropdown {
                shown: false,
                emit_open: false,
                look_up_fullscreen_target: false,
                focus_dropdown: false,
            }
        );
        // No options and no forced dropdown: a plain click.
        let mut plain = click_input();
        plain.dropdown_option_count = 0;
        assert_eq!(handle_icon_click(plain), IconClickOutcome::Click);
        plain.force_dropdown = true;
        assert!(matches!(
            handle_icon_click(plain),
            IconClickOutcome::ToggleDropdown { shown: true, .. }
        ));
        // Modal and phone-sheet dropdowns are not focused on open, and
        // modal-on-mobile looks up its fullscreen target first.
        let mut modal = click_input();
        modal.dropdown_modal_on_mobile = true;
        modal.use_modal = true;
        assert_eq!(
            handle_icon_click(modal),
            IconClickOutcome::ToggleDropdown {
                shown: true,
                emit_open: true,
                look_up_fullscreen_target: true,
                focus_dropdown: false,
            }
        );
    }

    #[test]
    fn icon_click_respects_disabled_overlay_and_right_click_mode() {
        let mut disabled = click_input();
        disabled.disabled = true;
        assert_eq!(handle_icon_click(disabled), IconClickOutcome::DisabledClick);
        // The overlay check comes first, even over disabled.
        disabled.settings_overlay_active = false;
        assert_eq!(handle_icon_click(disabled), IconClickOutcome::Ignored);

        let mut right_only = click_input();
        right_only.open_on_right_or_long_click = true;
        assert_eq!(handle_icon_click(right_only), IconClickOutcome::Click);
        right_only.is_right_or_long_click = true;
        assert!(matches!(
            handle_icon_click(right_only),
            IconClickOutcome::ToggleDropdown { shown: true, .. }
        ));
        // A plain click in right-click mode stays a click with no options.
        right_only.is_right_or_long_click = false;
        right_only.dropdown_option_count = 0;
        assert_eq!(handle_icon_click(right_only), IconClickOutcome::Click);
    }

    #[test]
    fn icon_click_opens_the_phone_sheet_where_the_source_does() {
        let mut phone = click_input();
        phone.uses_mobile_context_sheet = true;
        phone.has_default_slot = false;
        assert_eq!(handle_icon_click(phone), IconClickOutcome::OpenMobileSheet);
        // With a default slot and no mobile actions, the dropdown opens.
        phone.has_default_slot = true;
        assert!(matches!(
            handle_icon_click(phone),
            IconClickOutcome::ToggleDropdown { .. }
        ));
        // Mobile actions route to the sheet even with a slot.
        phone.has_mobile_actions = true;
        assert_eq!(handle_icon_click(phone), IconClickOutcome::OpenMobileSheet);
        // An already-open dropdown toggles shut instead.
        phone.dropdown_shown = true;
        assert!(matches!(
            handle_icon_click(phone),
            IconClickOutcome::ToggleDropdown { shown: false, .. }
        ));
    }

    #[test]
    fn context_menu_and_pointer_down_follow_the_button() {
        assert!(context_menu_opens(true, -1));
        assert!(!context_menu_opens(true, 2));
        assert!(!context_menu_opens(false, -1));
        assert_eq!(
            handle_icon_pointer_down(true, true, 2),
            PointerDownOutcome::OpenRightClick
        );
        assert_eq!(
            handle_icon_pointer_down(true, true, 0),
            PointerDownOutcome::ArmLongPress
        );
        assert_eq!(
            handle_icon_pointer_down(true, false, 2),
            PointerDownOutcome::Ignored
        );
        assert_eq!(
            handle_icon_pointer_down(false, true, 2),
            PointerDownOutcome::Ignored
        );
        assert!(long_press_may_fire(true));
        assert!(!long_press_may_fire(false));
    }

    #[test]
    fn placement_strings_gap_and_offsets() {
        assert_eq!(dropdown_alignment("left"), "-end");
        assert_eq!(dropdown_alignment("right"), "-start");
        assert_eq!(dropdown_alignment("center"), "");
        assert_eq!(dropdown_alignment("bogus"), "");
        assert_eq!(dropdown_placement("left", "top"), "top-end");
        assert_eq!(dropdown_placement("right", "bottom"), "bottom-start");
        assert_eq!(dropdown_placement("center", "bottom"), "bottom");
        // Any Y other than top places below.
        assert_eq!(dropdown_placement("center", "bogus"), "bottom");

        assert_eq!(dropdown_gap(true, "bottom", 0.0, 40.0, 44.0, 100.0), 4.0);
        assert_eq!(dropdown_gap(false, "bottom", 0.0, 40.0, 44.0, 100.0), 4.0);
        assert_eq!(dropdown_gap(false, "top", 100.0, 140.0, 0.0, 92.0), 8.0);

        assert_eq!(dropdown_offset_x(50.0, 0.0, 100.0), 0.0);
        assert_eq!(dropdown_offset_x(-10.0, 0.0, 100.0), 10.0);
        assert_eq!(dropdown_offset_x(150.0, 0.0, 100.0), -50.0);
        assert_eq!(dropdown_transform(10.0, 44.0, 40.0), "translate(10px, 4px)");
        assert_eq!(
            dropdown_transform(-2.5, 40.0, 44.0),
            "translate(-2.5px, -4px)"
        );
        assert_eq!(dropdown_top(false, 44.0, 900.0), 44.0);
        assert_eq!(dropdown_top(true, 44.0, 900.0), 900.0);
        assert!(placement_applies(2, 2, true, true));
        assert!(!placement_applies(1, 2, true, true));
        assert!(!placement_applies(2, 2, false, true));
        assert!(!placement_applies(2, 2, true, false));
    }

    #[test]
    fn focus_out_escape_and_hide_decisions() {
        assert!(focus_out_closes(false, false, true, false));
        assert!(!focus_out_closes(false, false, true, true));
        assert!(!focus_out_closes(true, false, true, false));
        assert!(!focus_out_closes(false, true, true, false));
        assert!(!focus_out_closes(false, false, false, false));
        assert!(escape_restores_focus(true));
        assert!(!escape_restores_focus(false));
        assert!(hide_closes_mobile_sheet(true));
        assert!(!hide_closes_mobile_sheet(false));
        assert!(unmount_closes_mobile_sheet(true, 0));
        assert!(unmount_closes_mobile_sheet(false, 1));
        assert!(!unmount_closes_mobile_sheet(false, 0));
    }

    #[test]
    fn dropdown_click_chooses_or_stops_in_a_modal() {
        assert_eq!(
            handle_dropdown_click(true, &option("a"), false),
            DropdownClickOutcome::Choose {
                value: Some("a".to_string())
            }
        );
        let mut disabled = option("a");
        disabled.disabled = Some(true);
        assert_eq!(
            handle_dropdown_click(true, &disabled, true),
            DropdownClickOutcome::Disabled {
                stop_propagation: true
            }
        );
        assert_eq!(
            handle_dropdown_click(true, &disabled, false),
            DropdownClickOutcome::Disabled {
                stop_propagation: false
            }
        );
        assert_eq!(
            handle_dropdown_click(false, &option("a"), false),
            DropdownClickOutcome::Ignored
        );
    }

    #[test]
    fn shown_watcher_and_transition() {
        assert_eq!(
            shown_watch(true, false, false),
            ShownWatchOutcome {
                rendered: true,
                clear_fullscreen_target: false
            }
        );
        assert_eq!(
            shown_watch(true, true, false),
            ShownWatchOutcome {
                rendered: false,
                clear_fullscreen_target: true
            }
        );
        assert!(shown_watch(false, false, false).clear_fullscreen_target);
        assert!(transition_is_animated(true));
        assert!(!transition_is_animated(false));
    }

    #[test]
    fn button_attributes_and_styles() {
        assert_eq!(dropdown_anchor("v1"), "--icon-menu-v1");
        assert_eq!(
            button_anchor_name("v1", true, false).as_deref(),
            Some("--icon-menu-v1")
        );
        assert_eq!(
            button_anchor_name("v1", false, true).as_deref(),
            Some("--icon-menu-v1")
        );
        assert_eq!(button_anchor_name("v1", false, false), None);
        assert_eq!(padding_style(DEFAULT_PADDING), "10px");
        assert_eq!(font_size_style(DEFAULT_SIZE), "20px");
        assert_eq!(padding_style(2.5), "2.5px");
        assert!(button_pressed(true, true));
        assert!(!button_pressed(false, true));
        assert!(aria_expanded(None, true));
        assert!(!aria_expanded(Some(false), true));
        assert!(aria_expanded(Some(true), false));
        assert_eq!(data_dropdown_open(true), Some(true));
        assert_eq!(data_dropdown_open(false), None);
    }

    #[test]
    fn surface_choice_follows_template_order() {
        assert_eq!(
            dropdown_surface(true, true, false, true, true),
            DropdownSurface::PhoneSheetSlot
        );
        assert_eq!(
            dropdown_surface(true, true, false, false, true),
            DropdownSurface::ModalPrompt
        );
        assert_eq!(
            dropdown_surface(true, false, true, false, false),
            DropdownSurface::Layer
        );
        // The modal and sheet do not linger for a close animation.
        assert_eq!(
            dropdown_surface(true, false, true, false, true),
            DropdownSurface::None
        );
        assert_eq!(
            dropdown_surface(true, false, true, true, false),
            DropdownSurface::None
        );
        assert_eq!(
            dropdown_surface(false, true, true, false, false),
            DropdownSurface::None
        );
        assert_eq!(layer_role(true), Some("dialog"));
        assert_eq!(layer_role(false), None);
        assert!(shows_options_list(1));
        assert!(!shows_options_list(0));
        assert_eq!(teleport_target(false), Some(".app"));
        assert_eq!(teleport_target(true), None);
    }

    #[test]
    fn option_rows_roles_tabindex_and_classes() {
        let divider = DropdownOption {
            kind: Some("divider".to_string()),
            ..DropdownOption::default()
        };
        assert_eq!(option_role(&divider), "separator");
        assert_eq!(option_role(&option("a")), "option");
        assert_eq!(option_tab_index(&option("a"), false), 0);
        assert_eq!(option_tab_index(&option("a"), true), -1);
        assert_eq!(option_tab_index(&divider, false), -1);
        let mut disabled = option("a");
        disabled.disabled = Some(true);
        assert_eq!(option_tab_index(&disabled, false), -1);

        assert!(!option_shows_icon_column(&option("a")));
        let mut active = option("a");
        active.active = Some(2.0);
        active.wrap_label = Some(true);
        assert!(option_shows_icon_column(&active));
        assert!(option_wraps_label(&active));
        assert!(!option_wraps_label(&option("a")));
        assert_eq!(
            option_classes(&active),
            OptionClasses {
                divider: false,
                item: true,
                has_icon: false,
                active: true,
                disabled: false,
            }
        );
        assert!(option_classes(&divider).divider);
    }

    #[test]
    fn dropdown_classes_follow_positions() {
        let classes = dropdown_classes(Some(&DEFAULT_ICON), "left", "top", true, true, "wide");
        assert!(classes.kebab_menu);
        assert!(classes.left);
        assert!(!classes.right);
        assert!(classes.top);
        assert!(!classes.bottom);
        assert!(classes.portal);
        assert!(classes.has_fixed_header);
        assert_eq!(classes.custom.as_deref(), Some("wide"));
        let plain = dropdown_classes(
            None,
            DEFAULT_DROPDOWN_POSITION_X,
            DEFAULT_DROPDOWN_POSITION_Y,
            false,
            false,
            DEFAULT_DROPDOWN_CLASS,
        );
        assert!(plain.center);
        assert!(plain.bottom);
        assert_eq!(plain.custom, None);
        // Unknown positions set no axis class.
        let bogus = dropdown_classes(None, "bogus", "bogus", false, false, "");
        assert!(!bogus.left && !bogus.right && !bogus.center);
        assert!(!bogus.top && !bogus.bottom);
        assert_eq!(DEFAULT_THEME, "base");
        assert_eq!(EMITS, ["click", "disabled-click", "dropdown-open"]);
        assert_eq!(
            MODAL_LAYOUT_QUERY,
            "(max-width: 900px), (max-height: 600px)"
        );
    }
}
