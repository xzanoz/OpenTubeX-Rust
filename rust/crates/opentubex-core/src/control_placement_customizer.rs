//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/ControlPlacementCustomizer.vue`:
//! which section each player control sits in, where it can move, the
//! section lists, and the dispatches a move or reset makes.
//!
//! Caller boundary: Vue rendering, the store and its dispatches,
//! pointer dragging (`useOrderedItemReorder`), and i18n stay with the
//! caller, as do the definition lists (`controlBarButtons` and
//! `playerMenuControls`, ported in `control_bar_buttons` and
//! `player_menu_controls`) and normalizing the hidden list. Moving
//! within a section by a visible offset is the `ordered_items` port;
//! the caller passes its result in, with `None` for the original's
//! same-array no-op return. Labels arrive translated.

/// The setting keys placement is stored under, in reset order.
pub const PLACEMENT_KEYS: [&str; 3] = [
    "controlBarButtons",
    "playerMenuControls",
    "hiddenPlayerMenuControls",
];
/// Translation key of the reset button.
pub const RESET_LABEL_KEY: &str = "KeyboardShortcutPrompt.Reset to Defaults";
/// Translation key of an empty section's message.
pub const EMPTY_SECTION_KEY: &str = "Settings.Control Bar.Empty";
/// Translation key announcing a moved control.
pub const SECTION_MOVED_KEY: &str = "Home Page.Section moved";

/// Where a control sits. Each control moves one section up or down,
/// skipping the sections it has no place in: the fullscreen button
/// has no menu entry, and most menu controls have no control bar
/// button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Bar,
    Menu,
    Hidden,
}

impl Placement {
    pub fn as_str(self) -> &'static str {
        match self {
            Placement::Bar => "bar",
            Placement::Menu => "menu",
            Placement::Hidden => "hidden",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Placement::Bar => "Settings.Control Bar.Title",
            Placement::Menu => "Settings.Interface Customizer.Player Menu",
            Placement::Hidden => "Settings.Control Bar.Hidden",
        }
    }

    pub fn id_attribute(self) -> &'static str {
        match self {
            Placement::Bar => "data-control-bar-button-id",
            Placement::Menu => "data-player-menu-control-id",
            Placement::Hidden => "data-hidden-control-id",
        }
    }
}

/// One side's definition of a control. The bar definition wins over
/// the menu one for label, icon, and required, as the source's
/// `barDefinitions.get(id) ?? menuDefinitions.get(id)` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlDefinition {
    pub label: String,
    pub icon: Vec<String>,
    pub required: bool,
    /// The player setting that turns this control's feature on or
    /// off, from the menu definition; empty counts as none.
    pub setting_key: Option<String>,
    /// Whether that setting is inverted: the feature is on while
    /// the setting is off.
    pub inverted: bool,
}

impl ControlDefinition {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: Vec::new(),
            required: false,
            setting_key: None,
            inverted: false,
        }
    }
}

/// A control's definitions on both sides, either of which may be
/// missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlDefinitions {
    pub id: String,
    pub bar: Option<ControlDefinition>,
    pub menu: Option<ControlDefinition>,
}

impl ControlDefinitions {
    fn chosen(&self) -> Option<&ControlDefinition> {
        self.bar.as_ref().or(self.menu.as_ref())
    }
}

/// A settings value as far as availability reads it. The source
/// compares with strict inequality against a boolean, so a
/// non-boolean value never equals it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingValue {
    Bool(bool),
    Other,
}

/// Whether a control has anything to place: controls of features
/// turned off in the player settings are left out. A menu definition
/// with a setting key decides by that setting; voice-over
/// translation decides by its getter; everything else is available.
pub fn is_available(
    definitions: &ControlDefinitions,
    setting_value: Option<SettingValue>,
    use_voice_over_translation: bool,
) -> bool {
    if let Some(menu) = &definitions.menu {
        if menu
            .setting_key
            .as_deref()
            .is_some_and(|key| !key.is_empty())
        {
            return setting_value != Some(SettingValue::Bool(menu.inverted));
        }
    }
    definitions.id != "voiceOverTranslation" || use_voice_over_translation
}

/// The sections a control can sit in, in order, always including
/// where it sits now: a required control placed in Hidden stays
/// placeable there even though it cannot move there.
pub fn places(definitions: &ControlDefinitions, placement: Placement) -> Vec<Placement> {
    let required = definitions.chosen().is_some_and(|def| def.required);
    [Placement::Bar, Placement::Menu, Placement::Hidden]
        .into_iter()
        .filter(|place| {
            *place == placement
                || (*place == Placement::Bar && definitions.bar.is_some())
                || (*place == Placement::Menu && definitions.menu.is_some())
                || (*place == Placement::Hidden && !required)
        })
        .collect()
}

/// One placed control row, with where its move buttons take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementItem {
    pub id: String,
    pub label: String,
    pub icon: Vec<String>,
    pub higher: Option<Placement>,
    pub lower: Option<Placement>,
}

pub fn create_item(definitions: &ControlDefinitions, placement: Placement) -> PlacementItem {
    let chosen = definitions.chosen();
    let places = places(definitions, placement);
    let index = places
        .iter()
        .position(|place| *place == placement)
        .unwrap_or(0);
    PlacementItem {
        id: definitions.id.clone(),
        label: chosen.map_or_else(String::new, |def| def.label.clone()),
        icon: chosen.map_or_else(Vec::new, |def| def.icon.clone()),
        higher: index.checked_sub(1).and_then(|at| places.get(at).copied()),
        lower: places.get(index + 1).copied(),
    }
}

/// The move-up button's title key: to the control bar, or to the
/// player menu from Hidden.
pub fn higher_title_key(higher: Placement) -> &'static str {
    if higher == Placement::Bar {
        "Settings.Control Bar.Move to Control Bar"
    } else {
        "Settings.Control Bar.Move to Player Menu"
    }
}

/// The move-down button's title key: to the player menu, or hide.
pub fn lower_title_key(lower: Placement) -> &'static str {
    if lower == Placement::Menu {
        "Settings.Control Bar.Move to Player Menu"
    } else {
        "Settings.Control Bar.Hide"
    }
}

/// The move-down button's icon: an eye with a slash for hiding, a
/// minus for stepping down to the menu.
pub fn lower_icon(lower: Placement) -> &'static str {
    if lower == Placement::Hidden {
        "eye-slash"
    } else {
        "minus"
    }
}

/// The saved placement state, reduced to what the sections read.
/// `hidden_controls` is already normalized by the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlacementState {
    pub bar_buttons: Vec<String>,
    pub menu_order: Vec<String>,
    pub hidden_controls: Vec<String>,
}

impl PlacementState {
    pub fn is_shown_in_menu(&self, id: &str) -> bool {
        !self.hidden_controls.iter().any(|hidden| hidden == id)
    }

    /// On the bar and available. An unavailable control keeps its
    /// saved bar place but renders nowhere.
    pub fn is_on_bar(&self, id: &str, available: bool) -> bool {
        self.bar_buttons.iter().any(|button| button == id) && available
    }

    /// In the menu: it has a menu entry, is available, and is not on
    /// the bar. Whether it is shown or hidden there is separate.
    pub fn is_in_menu(&self, definitions: &ControlDefinitions, available: bool) -> bool {
        definitions.menu.is_some()
            && available
            && !self
                .bar_buttons
                .iter()
                .any(|button| button == &definitions.id)
    }
}

/// One list inside a section. The bar section splits into the fixed
/// chapters button, which stays next to the time and has no order,
/// and the reorderable rest; Hidden is one unordered list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementList {
    pub id: &'static str,
    pub items: Vec<PlacementItem>,
    pub reorderable: bool,
}

/// One placement section with its lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementSection {
    pub placement: Placement,
    pub lists: Vec<PlacementList>,
}

impl PlacementSection {
    /// Whether any list has items; an empty section shows the empty
    /// message instead of its lists.
    pub fn has_items(&self) -> bool {
        self.lists.iter().any(|list| !list.items.is_empty())
    }

    /// The lists that render: the empty ones are skipped.
    pub fn shown_lists(&self) -> Vec<&PlacementList> {
        self.lists
            .iter()
            .filter(|list| !list.items.is_empty())
            .collect()
    }
}

/// Builds the three sections. `definitions` holds every control by
/// ID in bar-definition order for the bar-only tail of Hidden, and
/// `available` gives each ID's availability verdict. IDs with no
/// definition at all are skipped; the source would fail reading
/// their label, which cannot happen for saved IDs the definitions
/// still cover.
pub fn build_sections(
    state: &PlacementState,
    definitions: &[ControlDefinitions],
    available: &dyn Fn(&str) -> bool,
) -> Vec<PlacementSection> {
    let find = |id: &str| definitions.iter().find(|def| def.id == id);
    let item = |id: &str, placement: Placement| find(id).map(|def| create_item(def, placement));

    let bar_items: Vec<PlacementItem> = state
        .bar_buttons
        .iter()
        .filter(|id| state.is_on_bar(id, available(id)))
        .filter_map(|id| item(id, Placement::Bar))
        .collect();
    let menu_items: Vec<PlacementItem> = state
        .menu_order
        .iter()
        .filter(|id| {
            find(id).is_some_and(|def| state.is_in_menu(def, available(id)))
                && state.is_shown_in_menu(id)
        })
        .filter_map(|id| item(id, Placement::Menu))
        .collect();
    let mut hidden_ids: Vec<String> = state
        .menu_order
        .iter()
        .filter(|id| {
            find(id).is_some_and(|def| state.is_in_menu(def, available(id)))
                && !state.is_shown_in_menu(id)
        })
        .cloned()
        .collect();
    // Bar-only controls off the bar are hidden, available or not:
    // the source does not check availability for this tail.
    hidden_ids.extend(
        definitions
            .iter()
            .filter(|def| {
                def.bar.is_some()
                    && def.menu.is_none()
                    && !state.bar_buttons.iter().any(|button| button == &def.id)
            })
            .map(|def| def.id.clone()),
    );
    let hidden_items: Vec<PlacementItem> = hidden_ids
        .iter()
        .filter_map(|id| item(id, Placement::Hidden))
        .collect();

    vec![
        PlacementSection {
            placement: Placement::Bar,
            lists: vec![
                PlacementList {
                    id: "fixed",
                    items: bar_items
                        .iter()
                        .filter(|item| item.id == "chapters")
                        .cloned()
                        .collect(),
                    reorderable: false,
                },
                PlacementList {
                    id: "ordered",
                    items: bar_items
                        .into_iter()
                        .filter(|item| item.id != "chapters")
                        .collect(),
                    reorderable: true,
                },
            ],
        },
        PlacementSection {
            placement: Placement::Menu,
            lists: vec![PlacementList {
                id: "ordered",
                items: menu_items,
                reorderable: true,
            }],
        },
        PlacementSection {
            placement: Placement::Hidden,
            lists: vec![PlacementList {
                id: "unordered",
                items: hidden_items,
                reorderable: false,
            }],
        },
    ]
}

/// The reorder announcement for a section: the moved control's label
/// (or its ID), its 1-based position, and the reorderable list's
/// length, which for the bar excludes the fixed chapters button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedAnnouncement {
    pub key: &'static str,
    pub section: String,
    pub position: usize,
    pub total: usize,
}

pub fn announce_moved(
    sections: &[PlacementSection],
    placement: Placement,
    id: &str,
    position: usize,
) -> Option<MovedAnnouncement> {
    let section = sections
        .iter()
        .find(|section| section.placement == placement)?;
    let list = section.lists.iter().find(|list| list.reorderable)?;
    let label = list
        .items
        .iter()
        .find(|item| item.id == id)
        .map_or_else(|| id.to_string(), |item| item.label.clone());
    Some(MovedAnnouncement {
        key: SECTION_MOVED_KEY,
        section: label,
        position: position + 1,
        total: list.items.len(),
    })
}

/// A move within a section the caller should save and announce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveWithinPlan {
    /// The store action for the section's order.
    pub dispatch: &'static str,
    pub items: Vec<String>,
    pub announcement: MovedAnnouncement,
}

/// Plans a move button inside the bar or menu section. `visible` are
/// the reorderable list's IDs and `reordered` is the
/// `ordered_items` result for the section's full order, `None` when
/// it returned the input unchanged.
pub fn move_within_section(
    sections: &[PlacementSection],
    placement: Placement,
    visible: &[String],
    id: &str,
    offset: isize,
    reordered: Option<Vec<String>>,
) -> Option<MoveWithinPlan> {
    let reordered = reordered?;
    let visible_index = visible.iter().position(|item| item == id)?;
    let target = usize::try_from(visible_index as isize + offset).ok()?;
    Some(MoveWithinPlan {
        dispatch: match placement {
            Placement::Bar => "updateControlBarButtons",
            Placement::Menu => "updatePlayerMenuControls",
            Placement::Hidden => return None,
        },
        items: reordered,
        announcement: announce_moved(sections, placement, id, target)?,
    })
}

/// A store dispatch a placement change makes, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacementDispatch {
    UpdateControlBarButtons(Vec<String>),
    UpdateHiddenPlayerMenuControls(Vec<String>),
}

/// The hidden list after showing or hiding a control in the menu:
/// showing removes it, hiding appends it at the end.
pub fn set_shown_in_menu(hidden_controls: &[String], id: &str, shown: bool) -> Vec<String> {
    let mut hidden: Vec<String> = hidden_controls
        .iter()
        .filter(|hidden_id| hidden_id.as_str() != id)
        .cloned()
        .collect();
    if !shown {
        hidden.push(id.to_string());
    }
    hidden
}

/// Moving a control to another section. Joining the bar appends it;
/// leaving the bar removes it, and it returns to the menu shown
/// unless it is being hidden. The hidden list only dispatches when
/// the shown state actually changes, and only for controls with a
/// menu entry.
pub fn place(
    state: &PlacementState,
    definitions: &ControlDefinitions,
    placement: Placement,
) -> Vec<PlacementDispatch> {
    let id = &definitions.id;
    let on_bar = state.bar_buttons.iter().any(|button| button == id);
    let mut dispatches = Vec::new();
    if placement == Placement::Bar {
        let mut buttons = state.bar_buttons.clone();
        buttons.push(id.clone());
        dispatches.push(PlacementDispatch::UpdateControlBarButtons(buttons));
    } else if on_bar {
        dispatches.push(PlacementDispatch::UpdateControlBarButtons(
            state
                .bar_buttons
                .iter()
                .filter(|button| *button != id)
                .cloned()
                .collect(),
        ));
    }
    let shown = placement != Placement::Hidden;
    if definitions.menu.is_some() && state.is_shown_in_menu(id) != shown {
        dispatches.push(PlacementDispatch::UpdateHiddenPlayerMenuControls(
            set_shown_in_menu(&state.hidden_controls, id, shown),
        ));
    }
    dispatches
}

/// What one row shows: move buttons only in a reorderable list, the
/// higher/lower buttons only where the control can go, and the
/// unordered styling without a drag handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowChrome {
    pub dragging: bool,
    pub unordered: bool,
    pub show_drag_handle: bool,
    pub show_move_buttons: bool,
    pub move_up_disabled: bool,
    pub move_down_disabled: bool,
    pub show_higher: bool,
    pub show_lower: bool,
}

pub fn row_chrome(
    list: &PlacementList,
    item: &PlacementItem,
    index: usize,
    dragged_item_id: Option<&str>,
) -> RowChrome {
    RowChrome {
        dragging: list.reorderable && dragged_item_id == Some(item.id.as_str()),
        unordered: !list.reorderable,
        show_drag_handle: list.reorderable,
        show_move_buttons: list.reorderable,
        move_up_disabled: index == 0,
        move_down_disabled: index + 1 == list.items.len(),
        show_higher: item.higher.is_some(),
        show_lower: item.lower.is_some(),
    }
}

/// Whether the placement is exactly the defaults, comparing each
/// key's serialized value as the source compares `JSON.stringify`
/// results, so order inside a list matters.
pub fn is_default_placement(current_serialized: &[&str], default_serialized: &[&str]) -> bool {
    current_serialized.len() == PLACEMENT_KEYS.len() && current_serialized == default_serialized
}

/// Resetting dispatches `resetSettingToDefault` for each placement
/// key in order, awaiting each before the next.
pub fn reset_placement() -> Vec<&'static str> {
    PLACEMENT_KEYS.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    fn both(id: &str, label: &str) -> ControlDefinitions {
        ControlDefinitions {
            id: id.to_string(),
            bar: Some(ControlDefinition::new(label)),
            menu: Some(ControlDefinition::new(label)),
        }
    }

    fn bar_only(id: &str, label: &str) -> ControlDefinitions {
        ControlDefinitions {
            id: id.to_string(),
            bar: Some(ControlDefinition::new(label)),
            menu: None,
        }
    }

    fn menu_only(id: &str, label: &str) -> ControlDefinitions {
        ControlDefinitions {
            id: id.to_string(),
            bar: None,
            menu: Some(ControlDefinition::new(label)),
        }
    }

    #[test]
    fn placement_names_labels_and_attributes() {
        assert_eq!(Placement::Bar.as_str(), "bar");
        assert_eq!(Placement::Menu.as_str(), "menu");
        assert_eq!(Placement::Hidden.as_str(), "hidden");
        assert_eq!(Placement::Bar.id_attribute(), "data-control-bar-button-id");
        assert_eq!(
            Placement::Menu.id_attribute(),
            "data-player-menu-control-id"
        );
        assert_eq!(Placement::Hidden.id_attribute(), "data-hidden-control-id");
    }

    #[test]
    fn availability_follows_the_feature_setting() {
        let mut definitions = menu_only("captions", "Captions");
        definitions.menu.as_mut().expect("menu").setting_key = Some("showCaptions".to_string());
        assert!(is_available(
            &definitions,
            Some(SettingValue::Bool(true)),
            false
        ));
        assert!(!is_available(
            &definitions,
            Some(SettingValue::Bool(false)),
            false
        ));
        // Strict inequality: a non-boolean never equals the boolean.
        assert!(is_available(&definitions, Some(SettingValue::Other), false));
        assert!(is_available(&definitions, None, false));

        definitions.menu.as_mut().expect("menu").inverted = true;
        assert!(!is_available(
            &definitions,
            Some(SettingValue::Bool(true)),
            false
        ));
        assert!(is_available(
            &definitions,
            Some(SettingValue::Bool(false)),
            false
        ));
    }

    #[test]
    fn availability_voice_over_and_empty_setting_key() {
        let voice = menu_only("voiceOverTranslation", "Voice-over");
        assert!(!is_available(&voice, None, false));
        assert!(is_available(&voice, None, true));
        let plain = both("quality", "Quality");
        assert!(is_available(&plain, None, false));
        let mut empty_key = menu_only("x", "X");
        empty_key.menu.as_mut().expect("menu").setting_key = Some(String::new());
        assert!(is_available(
            &empty_key,
            Some(SettingValue::Bool(false)),
            false
        ));
    }

    #[test]
    fn places_skip_sections_without_a_place() {
        // Fullscreen has no menu entry: bar and hidden only.
        let fullscreen = bar_only("fullscreen", "Fullscreen");
        assert_eq!(
            places(&fullscreen, Placement::Bar),
            [Placement::Bar, Placement::Hidden]
        );
        let item = create_item(&fullscreen, Placement::Bar);
        assert_eq!(item.higher, None);
        assert_eq!(item.lower, Some(Placement::Hidden));
        let item = create_item(&fullscreen, Placement::Hidden);
        assert_eq!(item.higher, Some(Placement::Bar));
        assert_eq!(item.lower, None);

        // A menu-only control skips the bar.
        let quality = menu_only("quality", "Quality");
        assert_eq!(
            places(&quality, Placement::Menu),
            [Placement::Menu, Placement::Hidden]
        );
        assert_eq!(
            create_item(&quality, Placement::Hidden).higher,
            Some(Placement::Menu)
        );
    }

    #[test]
    fn required_controls_cannot_be_hidden() {
        let mut play = both("play", "Play");
        play.bar.as_mut().expect("bar").required = true;
        assert_eq!(
            places(&play, Placement::Bar),
            [Placement::Bar, Placement::Menu]
        );
        assert_eq!(create_item(&play, Placement::Menu).lower, None);
        // But one already in Hidden keeps its place there.
        assert_eq!(
            places(&play, Placement::Hidden),
            [Placement::Bar, Placement::Menu, Placement::Hidden]
        );
        assert_eq!(
            create_item(&play, Placement::Hidden).higher,
            Some(Placement::Menu)
        );
    }

    #[test]
    fn bar_definition_wins_for_label_and_required() {
        let mut definitions = both("captions", "Menu label");
        definitions.bar.as_mut().expect("bar").label = "Bar label".to_string();
        definitions.menu.as_mut().expect("menu").required = true;
        let item = create_item(&definitions, Placement::Menu);
        assert_eq!(item.label, "Bar label");
        // Required reads from the bar definition, so hiding is open.
        assert_eq!(item.lower, Some(Placement::Hidden));
    }

    #[test]
    fn move_button_titles_and_icons() {
        assert_eq!(
            higher_title_key(Placement::Bar),
            "Settings.Control Bar.Move to Control Bar"
        );
        assert_eq!(
            higher_title_key(Placement::Menu),
            "Settings.Control Bar.Move to Player Menu"
        );
        assert_eq!(
            lower_title_key(Placement::Menu),
            "Settings.Control Bar.Move to Player Menu"
        );
        assert_eq!(
            lower_title_key(Placement::Hidden),
            "Settings.Control Bar.Hide"
        );
        assert_eq!(lower_icon(Placement::Hidden), "eye-slash");
        assert_eq!(lower_icon(Placement::Menu), "minus");
    }

    fn sample() -> (PlacementState, Vec<ControlDefinitions>) {
        let state = PlacementState {
            bar_buttons: ids(&["captions", "chapters", "fullscreen"]),
            menu_order: ids(&["quality", "captions", "speed", "chapters"]),
            hidden_controls: ids(&["speed"]),
        };
        let definitions = vec![
            both("chapters", "Chapters"),
            both("captions", "Captions"),
            bar_only("fullscreen", "Fullscreen"),
            menu_only("quality", "Quality"),
            menu_only("speed", "Speed"),
            bar_only("screenshot", "Screenshot"),
        ];
        (state, definitions)
    }

    #[test]
    fn sections_split_fixed_ordered_menu_and_hidden() {
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|_| true);
        assert_eq!(sections.len(), 3);
        let bar = &sections[0];
        assert_eq!(bar.lists[0].id, "fixed");
        assert_eq!(bar.lists[0].items[0].id, "chapters");
        assert!(!bar.lists[0].reorderable);
        let ordered: Vec<&str> = bar.lists[1]
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(ordered, ["captions", "fullscreen"]);
        // Captions and chapters are on the bar, so the menu holds
        // quality alone; speed is hidden in the menu.
        let menu: Vec<&str> = sections[1].lists[0]
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(menu, ["quality"]);
        // Hidden: speed from the menu, then the bar-only screenshot.
        let hidden: Vec<&str> = sections[2].lists[0]
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(hidden, ["speed", "screenshot"]);
        assert!(sections.iter().all(|section| section.has_items()));
    }

    #[test]
    fn unavailable_controls_render_nowhere_but_bar_only_tail_stays() {
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|id| id != "captions");
        let ordered: Vec<&str> = sections[0].lists[1]
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(ordered, ["fullscreen"]);
        // Captions is unavailable, so it is not in the menu either,
        // and the hidden tail still lists the screenshot.
        let hidden: Vec<&str> = sections[2].lists[0]
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(hidden, ["speed", "screenshot"]);
    }

    #[test]
    fn empty_sections_show_the_empty_message() {
        let state = PlacementState::default();
        let sections = build_sections(&state, &[], &|_| true);
        assert!(sections.iter().all(|section| !section.has_items()));
        assert!(sections[0].shown_lists().is_empty());
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|_| true);
        assert_eq!(sections[0].shown_lists().len(), 2);
        assert_eq!(sections[1].shown_lists().len(), 1);
    }

    #[test]
    fn announcement_counts_the_reorderable_list() {
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|_| true);
        let announcement =
            announce_moved(&sections, Placement::Bar, "fullscreen", 1).expect("announcement");
        assert_eq!(announcement.section, "Fullscreen");
        assert_eq!(announcement.position, 2);
        // Chapters is fixed, so the bar total is two, not three.
        assert_eq!(announcement.total, 2);
        let unknown = announce_moved(&sections, Placement::Menu, "gone", 0).expect("announcement");
        assert_eq!(unknown.section, "gone");
        assert_eq!(
            announce_moved(&sections, Placement::Hidden, "speed", 0),
            None
        );
    }

    #[test]
    fn move_within_section_plans_dispatch_and_announcement() {
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|_| true);
        let visible = ids(&["captions", "fullscreen"]);
        let plan = move_within_section(
            &sections,
            Placement::Bar,
            &visible,
            "captions",
            1,
            Some(ids(&["chapters", "fullscreen", "captions"])),
        )
        .expect("plan");
        assert_eq!(plan.dispatch, "updateControlBarButtons");
        assert_eq!(plan.announcement.position, 2);
        assert_eq!(
            move_within_section(&sections, Placement::Bar, &visible, "captions", 1, None),
            None
        );
        let menu_visible = ids(&["quality"]);
        assert_eq!(
            move_within_section(
                &sections,
                Placement::Hidden,
                &menu_visible,
                "quality",
                1,
                Some(ids(&["quality"]))
            ),
            None
        );
    }

    #[test]
    fn place_to_bar_appends_and_shows_in_menu() {
        let (state, definitions) = sample();
        let speed = &definitions[4];
        // Speed is hidden in the menu; joining the bar shows it there
        // for when it leaves again.
        let dispatches = place(&state, speed, Placement::Bar);
        assert_eq!(
            dispatches,
            [
                PlacementDispatch::UpdateControlBarButtons(ids(&[
                    "captions",
                    "chapters",
                    "fullscreen",
                    "speed"
                ])),
                PlacementDispatch::UpdateHiddenPlayerMenuControls(vec![]),
            ]
        );
    }

    #[test]
    fn place_down_from_bar_returns_to_menu_shown() {
        let (state, definitions) = sample();
        let captions = &definitions[1];
        let dispatches = place(&state, captions, Placement::Menu);
        // Already shown in the menu, so only the bar dispatches.
        assert_eq!(
            dispatches,
            [PlacementDispatch::UpdateControlBarButtons(ids(&[
                "chapters",
                "fullscreen"
            ]))]
        );
        // Hiding it from the bar also hides it in the menu.
        let dispatches = place(&state, captions, Placement::Hidden);
        assert_eq!(
            dispatches,
            [
                PlacementDispatch::UpdateControlBarButtons(ids(&["chapters", "fullscreen"])),
                PlacementDispatch::UpdateHiddenPlayerMenuControls(ids(&["speed", "captions"])),
            ]
        );
    }

    #[test]
    fn place_bar_only_and_already_hidden() {
        let (state, definitions) = sample();
        let fullscreen = &definitions[2];
        // No menu entry: hiding only leaves the bar.
        assert_eq!(
            place(&state, fullscreen, Placement::Hidden),
            [PlacementDispatch::UpdateControlBarButtons(ids(&[
                "captions", "chapters"
            ]))]
        );
        let speed = &definitions[4];
        // Already hidden and off the bar: nothing dispatches.
        assert!(place(&state, speed, Placement::Hidden).is_empty());
        // Showing it in the menu only touches the hidden list.
        assert_eq!(
            place(&state, speed, Placement::Menu),
            [PlacementDispatch::UpdateHiddenPlayerMenuControls(vec![])]
        );
        assert_eq!(
            set_shown_in_menu(&ids(&["a", "b"]), "a", false),
            ids(&["b", "a"])
        );
    }

    #[test]
    fn row_chrome_follows_list_and_item() {
        let (state, definitions) = sample();
        let sections = build_sections(&state, &definitions, &|_| true);
        let ordered = &sections[0].lists[1];
        let first = row_chrome(ordered, &ordered.items[0], 0, Some("captions"));
        assert!(first.dragging);
        assert!(!first.unordered);
        assert!(first.show_drag_handle);
        assert!(first.move_up_disabled);
        assert!(!first.move_down_disabled);
        let hidden = &sections[2].lists[0];
        let row = row_chrome(hidden, &hidden.items[0], 0, Some("speed"));
        assert!(!row.dragging);
        assert!(row.unordered);
        assert!(!row.show_move_buttons);
        assert!(row.show_higher);
        assert!(!row.show_lower);
    }

    #[test]
    fn default_placement_and_reset_order() {
        assert!(is_default_placement(
            &["[\"a\"]", "[\"b\"]", "[]"],
            &["[\"a\"]", "[\"b\"]", "[]"]
        ));
        assert!(!is_default_placement(
            &["[\"b\",\"a\"]", "[\"b\"]", "[]"],
            &["[\"a\",\"b\"]", "[\"b\"]", "[]"]
        ));
        assert!(!is_default_placement(&["[]"], &["[]"]));
        assert_eq!(
            reset_placement(),
            [
                "controlBarButtons",
                "playerMenuControls",
                "hiddenPlayerMenuControls"
            ]
        );
    }
}
