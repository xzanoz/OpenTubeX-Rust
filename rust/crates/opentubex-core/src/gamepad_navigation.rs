//! Port of the pure logic in `src/renderer/helpers/gamepadNavigation.js`:
//! pressed-action detection, centered-axis tracking, repeat scheduling,
//! right-stick scroll math, and the spatial focus-candidate geometry.
//!
//! Caller boundary: the DOM stays with the caller. It supplies gamepad
//! button/axis readings and element rectangles ([`Rect`], the fields of a
//! `DOMRect` this logic reads), and owns focus movement, event dispatch,
//! layer/toast/section lookup, and scrolling. `window.innerHeight` is a
//! parameter where the original reads it. There is no JS unit test for this
//! module; the tests below come from the source branches.

pub const GAMEPAD_AXIS_THRESHOLD: f64 = 0.55;
pub const GAMEPAD_REPEAT_DELAY: f64 = 350.0;
pub const GAMEPAD_REPEAT_INTERVAL: f64 = 110.0;
pub const GAMEPAD_ACTIVE_RANGE_ATTRIBUTE: &str = "data-gamepad-active";
pub const GAMEPAD_SCROLL_AXIS: usize = 3;
/// Below this, an axis is at rest and does not scroll.
pub const GAMEPAD_AXIS_DEAD_ZONE: f64 = 0.2;
/// Pixels per second at full tilt of the right stick.
pub const GAMEPAD_SCROLL_SPEED: f64 = 1800.0;
/// Keeps a long frame from jumping the page.
pub const GAMEPAD_SCROLL_MAX_FRAME: f64 = 50.0;
/// Asks the focused element to handle a gamepad action first, for example
/// the video, which plays and seeks with it. Handlers call preventDefault().
pub const GAMEPAD_ACTION_EVENT: &str = "opentubex:gamepad-action";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamepadAction {
    Up,
    Down,
    Left,
    Right,
    Primary,
    Back,
    Menu,
    PlayPause,
}

impl GamepadAction {
    /// `ACTION_ORDER`: the order the poll loop runs pressed actions in.
    pub const ORDER: [GamepadAction; 8] = [
        GamepadAction::Up,
        GamepadAction::Down,
        GamepadAction::Left,
        GamepadAction::Right,
        GamepadAction::Primary,
        GamepadAction::Back,
        GamepadAction::Menu,
        GamepadAction::PlayPause,
    ];

    pub fn is_direction(self) -> bool {
        matches!(
            self,
            GamepadAction::Up | GamepadAction::Down | GamepadAction::Left | GamepadAction::Right
        )
    }

    /// The standard-mapping button index (`GAMEPAD_BUTTONS`); the menu
    /// button is Y on Xbox layouts, which opens what a right click or long
    /// press opens.
    pub fn button_index(self) -> usize {
        match self {
            GamepadAction::Primary => 0,
            GamepadAction::Back => 1,
            GamepadAction::Menu => 3,
            GamepadAction::PlayPause => 9,
            GamepadAction::Up => 12,
            GamepadAction::Down => 13,
            GamepadAction::Left => 14,
            GamepadAction::Right => 15,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GamepadAction::Up => "up",
            GamepadAction::Down => "down",
            GamepadAction::Left => "left",
            GamepadAction::Right => "right",
            GamepadAction::Primary => "primary",
            GamepadAction::Back => "back",
            GamepadAction::Menu => "menu",
            GamepadAction::PlayPause => "playPause",
        }
    }
}

/// One gamepad button reading; a missing button is `None` at the call site,
/// mirroring `button?.pressed || button?.value > 0.5`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadButton {
    pub pressed: bool,
    pub value: f64,
}

/// One connected gamepad as `getPressedActions` reads it: `buttons` by
/// standard-mapping index and the two left-stick axes already read through
/// the caller's centered-axis filter (see [`CenteredAxes`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GamepadReading {
    pub buttons: Vec<Option<GamepadButton>>,
    pub horizontal_axis: f64,
    pub vertical_axis: f64,
}

/// `getPressedActions`: the set of actions any gamepad currently presses,
/// returned in [`GamepadAction::ORDER`] (the original returns a `Set` the
/// caller only tests membership of, in that order).
pub fn pressed_actions(gamepads: &[GamepadReading]) -> Vec<GamepadAction> {
    let mut actions: Vec<GamepadAction> = Vec::new();
    let mut add = |action: GamepadAction| {
        if !actions.contains(&action) {
            actions.push(action);
        }
    };
    for gamepad in gamepads {
        for action in GamepadAction::ORDER {
            let button = gamepad
                .buttons
                .get(action.button_index())
                .copied()
                .flatten();
            if button.is_some_and(|button| button.pressed || button.value > 0.5) {
                add(action);
            }
        }
        if gamepad.horizontal_axis.abs() >= GAMEPAD_AXIS_THRESHOLD {
            add(if gamepad.horizontal_axis < 0.0 {
                GamepadAction::Left
            } else {
                GamepadAction::Right
            });
        }
        if gamepad.vertical_axis.abs() >= GAMEPAD_AXIS_THRESHOLD {
            add(if gamepad.vertical_axis < 0.0 {
                GamepadAction::Up
            } else {
                GamepadAction::Down
            });
        }
    }
    GamepadAction::ORDER
        .into_iter()
        .filter(|action| actions.contains(action))
        .collect()
}

/// The centered-axis filter from `initializeGamepadNavigation`: controllers
/// without the standard mapping can report pedals, triggers and throttles
/// that rest at one end where a stick is expected, and a stick can be
/// stuck, so an axis counts only once it has been centered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CenteredAxes {
    gamepads: Vec<(i64, String, Vec<usize>)>,
}

impl CenteredAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// `readAxis`: the axis's value, or 0 until it has been centered. A
    /// different gamepad id at the same index starts over.
    pub fn read_axis(&mut self, index: i64, id: &str, axis_index: usize, value: f64) -> f64 {
        let entry = match self.gamepads.iter_mut().find(|(i, _, _)| *i == index) {
            Some(entry) if entry.1 == id => entry,
            Some(entry) => {
                *entry = (index, id.to_string(), Vec::new());
                entry
            }
            None => {
                self.gamepads.push((index, id.to_string(), Vec::new()));
                self.gamepads.last_mut().expect("just pushed")
            }
        };
        if value.abs() < GAMEPAD_AXIS_DEAD_ZONE && !entry.2.contains(&axis_index) {
            entry.2.push(axis_index);
        }
        if entry.2.contains(&axis_index) {
            value
        } else {
            0.0
        }
    }

    /// A gamepad that connects again has to center its axes again.
    pub fn retain_connected(&mut self, connected_indexes: &[i64]) {
        self.gamepads
            .retain(|(index, _, _)| connected_indexes.contains(index));
    }
}

/// What one poll of one action decides, mirroring the `heldActions` loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollEvent {
    /// Run the action; `repeat` is true for held repeats.
    Run { repeat: bool },
    /// A held direction was released (a held direction can wait for its
    /// release, such as a seek).
    Release,
    /// Nothing to do this poll.
    Idle,
}

/// The `heldActions` map: action to the timestamp its next repeat is due.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeldActions {
    held: Vec<(GamepadAction, f64)>,
}

impl HeldActions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.held.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// One action of one poll at `timestamp` (the caller's
    /// `requestAnimationFrame` clock).
    pub fn poll(&mut self, action: GamepadAction, pressed: bool, timestamp: f64) -> PollEvent {
        let position = self.held.iter().position(|(held, _)| *held == action);
        if !pressed {
            return match position {
                Some(position) => {
                    self.held.remove(position);
                    if action.is_direction() {
                        PollEvent::Release
                    } else {
                        PollEvent::Idle
                    }
                }
                None => PollEvent::Idle,
            };
        }
        match position {
            None => {
                let next_repeat = if action.is_direction() {
                    timestamp + GAMEPAD_REPEAT_DELAY
                } else {
                    f64::INFINITY
                };
                self.held.push((action, next_repeat));
                PollEvent::Run { repeat: false }
            }
            Some(position) if timestamp >= self.held[position].1 => {
                self.held[position].1 = timestamp + GAMEPAD_REPEAT_INTERVAL;
                PollEvent::Run { repeat: true }
            }
            Some(_) => PollEvent::Idle,
        }
    }
}

/// The right-stick scroll axis value across gamepads: the strongest tilt
/// wins (`scrollWithStick`).
pub fn strongest_scroll_axis(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |axis, value| {
        if value.abs() > axis.abs() {
            *value
        } else {
            axis
        }
    })
}

/// How far the right stick scrolls in one frame, or `None` inside the dead
/// zone (the caller then drops its scroll target). `elapsed_ms` is capped
/// at [`GAMEPAD_SCROLL_MAX_FRAME`]; the tilt is squared, so a light tilt
/// scrolls slowly enough to read. The first tilted frame only picks the
/// target in the original and does not scroll; that stays with the caller.
pub fn stick_scroll_delta(axis: f64, elapsed_ms: f64) -> Option<f64> {
    if axis.abs() < GAMEPAD_AXIS_DEAD_ZONE {
        return None;
    }
    let elapsed = elapsed_ms.min(GAMEPAD_SCROLL_MAX_FRAME);
    let tilt = (axis.abs() - GAMEPAD_AXIS_DEAD_ZONE) / (1.0 - GAMEPAD_AXIS_DEAD_ZONE);
    Some(axis.signum() * tilt * tilt * GAMEPAD_SCROLL_SPEED * elapsed / 1000.0)
}

/// The fields of a `DOMRect` the candidate geometry reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

pub fn ranges_overlap(
    first_start: f64,
    first_end: f64,
    second_start: f64,
    second_end: f64,
) -> bool {
    first_start < second_end && second_start < first_end
}

pub fn rects_overlap(first: &Rect, second: &Rect) -> bool {
    first.width() > 0.0
        && first.height() > 0.0
        && second.width() > 0.0
        && second.height() > 0.0
        && ranges_overlap(first.left, first.right, second.left, second.right)
        && ranges_overlap(first.top, first.bottom, second.top, second.bottom)
}

pub fn contains_rect(outer: &Rect, inner: &Rect) -> bool {
    inner.left >= outer.left
        && inner.right <= outer.right
        && inner.top >= outer.top
        && inner.bottom <= outer.bottom
}

/// `isOnScreen` against the caller's `window.innerWidth`/`innerHeight`.
pub fn is_on_screen(rect: &Rect, inner_width: f64, inner_height: f64) -> bool {
    rect.bottom > 0.0 && rect.right > 0.0 && rect.top < inner_height && rect.left < inner_width
}

pub fn rect_center(rect: &Rect) -> (f64, f64) {
    (
        rect.left + rect.width() / 2.0,
        rect.top + rect.height() / 2.0,
    )
}

/// The page scroller's metrics (`document.scrollingElement`); `None` at the
/// call site mirrors a missing scrolling element.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PageScroller {
    pub scroll_top: f64,
    pub scroll_height: f64,
    pub client_height: f64,
}

/// How far the page scrolls on when a press finds nothing to focus in it.
/// `focus` stays in view when given.
pub fn page_scroll_distance(
    direction: GamepadAction,
    focus: Option<&Rect>,
    scroller: Option<&PageScroller>,
    inner_height: f64,
) -> f64 {
    let Some(scroller) = scroller else {
        return 0.0;
    };
    if direction != GamepadAction::Up && direction != GamepadAction::Down {
        return 0.0;
    }
    let available = if direction == GamepadAction::Up {
        scroller.scroll_top
    } else {
        scroller.scroll_height - scroller.client_height - scroller.scroll_top
    };
    let mut distance = available.min(inner_height / 2.0);
    if let Some(focus) = focus {
        // Up to a quarter of the window from its other edge, clear of the
        // bars there.
        distance = distance.min(if direction == GamepadAction::Up {
            inner_height * 3.0 / 4.0 - focus.bottom
        } else {
            focus.top - inner_height / 4.0
        });
    }
    if distance >= 1.0 {
        distance
    } else {
        0.0
    }
}

/// Whether the destination lies in the direction from the source. A control
/// in the video, or over a text field, counts by its center (`inside`).
pub fn is_candidate(
    source: &Rect,
    destination: &Rect,
    direction: GamepadAction,
    inside: bool,
) -> bool {
    if inside {
        let (source_x, source_y) = rect_center(source);
        let (destination_x, destination_y) = rect_center(destination);
        return match direction {
            GamepadAction::Left => destination_x < source_x - 1.0,
            GamepadAction::Right => destination_x > source_x + 1.0,
            GamepadAction::Up => destination_y < source_y - 1.0,
            GamepadAction::Down => destination_y > source_y + 1.0,
            _ => false,
        };
    }
    match direction {
        GamepadAction::Left => {
            (source.right > destination.right || source.left >= destination.right)
                && source.left > destination.left
        }
        GamepadAction::Right => {
            (source.left < destination.left || source.right <= destination.left)
                && source.right < destination.right
        }
        GamepadAction::Up => {
            (source.bottom > destination.bottom || source.top >= destination.bottom)
                && source.top > destination.top
        }
        GamepadAction::Down => {
            (source.top < destination.top || source.bottom <= destination.top)
                && source.bottom < destination.bottom
        }
        _ => false,
    }
}

/// Whether the first rectangle is the better destination.
pub fn is_better_candidate(
    source: &Rect,
    first: &Rect,
    second: &Rect,
    direction: GamepadAction,
    inner_height: f64,
) -> bool {
    if beam_beats(source, first, second, direction, inner_height) {
        return true;
    }
    if beam_beats(source, second, first, direction, inner_height) {
        return false;
    }
    weighted_distance(source, first, direction) < weighted_distance(source, second, direction)
}

/// An element in line with the source beats one that isn't, unless that one
/// lies entirely before it up or down and it is more than half a window
/// away. Android also lets the nearer one win within that half, which would
/// move diagonally into another column instead of to the control right
/// above.
pub fn beam_beats(
    source: &Rect,
    first: &Rect,
    second: &Rect,
    direction: GamepadAction,
    inner_height: f64,
) -> bool {
    if !in_beam(source, first, direction) || in_beam(source, second, direction) {
        return false;
    }
    if !lies_beyond(source, second, direction) {
        return true;
    }
    if direction == GamepadAction::Left || direction == GamepadAction::Right {
        return true;
    }
    major_axis_distance(source, first, direction)
        < major_axis_distance_to_far_edge(source, second, direction).max(inner_height / 2.0)
}

pub fn in_beam(source: &Rect, destination: &Rect, direction: GamepadAction) -> bool {
    if direction == GamepadAction::Left || direction == GamepadAction::Right {
        ranges_overlap(
            source.top,
            source.bottom,
            destination.top,
            destination.bottom,
        )
    } else {
        ranges_overlap(
            source.left,
            source.right,
            destination.left,
            destination.right,
        )
    }
}

/// Whether the destination lies entirely beyond the source's edge.
pub fn lies_beyond(source: &Rect, destination: &Rect, direction: GamepadAction) -> bool {
    match direction {
        GamepadAction::Left => source.left >= destination.right,
        GamepadAction::Right => source.right <= destination.left,
        GamepadAction::Up => source.top >= destination.bottom,
        GamepadAction::Down => source.bottom <= destination.top,
        _ => false,
    }
}

pub fn major_axis_distance(source: &Rect, destination: &Rect, direction: GamepadAction) -> f64 {
    match direction {
        GamepadAction::Left => (source.left - destination.right).max(0.0),
        GamepadAction::Right => (destination.left - source.right).max(0.0),
        GamepadAction::Up => (source.top - destination.bottom).max(0.0),
        GamepadAction::Down => (destination.top - source.bottom).max(0.0),
        _ => 0.0,
    }
}

pub fn major_axis_distance_to_far_edge(
    source: &Rect,
    destination: &Rect,
    direction: GamepadAction,
) -> f64 {
    match direction {
        GamepadAction::Left => (source.left - destination.left).max(1.0),
        GamepadAction::Right => (destination.right - source.right).max(1.0),
        GamepadAction::Up => (source.top - destination.top).max(1.0),
        GamepadAction::Down => (destination.bottom - source.bottom).max(1.0),
        _ => 1.0,
    }
}

/// Distance in the direction counts more than the offset across it.
pub fn weighted_distance(source: &Rect, destination: &Rect, direction: GamepadAction) -> f64 {
    let (source_x, source_y) = rect_center(source);
    let (destination_x, destination_y) = rect_center(destination);
    let horizontal = direction == GamepadAction::Left || direction == GamepadAction::Right;
    let major = major_axis_distance(source, destination, direction);
    let minor = if horizontal {
        (source_y - destination_y).abs()
    } else {
        (source_x - destination_x).abs()
    };
    13.0 * major * major + minor * minor
}

/// The direction that lines of the element's text run toward, from the
/// nearest `dir` attribute value the caller found (`getLineEndDirection`).
/// Like `:dir(rtl)`, which WebViews before Chrome 120 reject, this follows
/// the dir attribute, not a direction that CSS forces.
pub fn line_end_direction(dir_attribute: Option<&str>) -> GamepadAction {
    if dir_attribute == Some("rtl") {
        GamepadAction::Left
    } else {
        GamepadAction::Right
    }
}

/// `isPinned` from the computed `position` the caller read.
pub fn is_pinned(position: &str) -> bool {
    position == "fixed" || position == "sticky"
}

/// `ARROW_KEY_DIRECTIONS`.
pub fn arrow_key_direction(key: &str) -> Option<GamepadAction> {
    match key {
        "ArrowUp" => Some(GamepadAction::Up),
        "ArrowDown" => Some(GamepadAction::Down),
        "ArrowLeft" => Some(GamepadAction::Left),
        "ArrowRight" => Some(GamepadAction::Right),
        _ => None,
    }
}

/// `adjustRangeInput`'s next value. The caller parses the input's
/// attributes the way the original does (`Number(input.min || 0)`,
/// `Number(input.max || 100)`, `Number(input.step)`, `input.valueAsNumber`)
/// and dispatches the `input`/`change` events.
pub fn adjusted_range_value(
    minimum: f64,
    maximum: f64,
    configured_step: f64,
    value_as_number: f64,
    direction: GamepadAction,
) -> f64 {
    let step = if configured_step.is_finite() && configured_step > 0.0 {
        configured_step
    } else {
        (maximum - minimum) / 100.0
    };
    let increase = direction == GamepadAction::Right || direction == GamepadAction::Up;
    let current = if value_as_number.is_finite() {
        value_as_number
    } else {
        minimum
    };
    (current + if increase { step } else { -step })
        .min(maximum)
        .max(minimum)
}

/// Sliders with two axes, such as the color picker's area. Like range
/// inputs, they take the directions only once activated.
pub const AREA_SLIDER_SELECTOR: &str = "[role=\"slider\"]";
/// Groups with a single focus stop, whose items the arrow keys move
/// between, such as a calendar's days.
pub const ARROW_KEY_GROUP_SELECTOR: &str = "[data-arrow-key-group]";
/// A menu's fly-out, which its entry holds.
pub const NESTED_MENU_SELECTOR: &str = "[role=\"menu\"] [role=\"menu\"]";

/// `isInlineMenu`: narrow windows show the entries of a fly-out below
/// the one that opened it, as one menu in their own order.
pub fn is_inline_menu(position: &str) -> bool {
    position == "static"
}

/// Whether the navigation root of a nested menu is its parent menu
/// instead: entries that show within their menu move along with its
/// other ones. A real fly-out keeps its own root.
pub fn navigation_root_is_parent_menu(in_nested_menu: bool, position: &str) -> bool {
    in_nested_menu && is_inline_menu(position)
}

/// Whether a fly-out is positioned beside its entry at all. An inline
/// submenu keeps its rows' order below the entry, unpositioned.
pub fn should_position_submenu(position: &str) -> bool {
    !is_inline_menu(position)
}

/// `findFlyoutOpener`'s decision: a fly-out keeps the focus to itself,
/// except toward the menu it opened from, where the focus returns to
/// the entry that opened it. A fly-out can cover part of its menu, so
/// the centers tell its side (`is_candidate` with inside counting).
/// Inline submenus are one menu already and never hand focus back here.
pub fn flyout_opener_available(
    direction: GamepadAction,
    in_nested_menu: bool,
    submenu_position: &str,
    focused: &Rect,
    opener: Option<&Rect>,
) -> bool {
    if direction != GamepadAction::Left && direction != GamepadAction::Right {
        return false;
    }
    if !in_nested_menu || is_inline_menu(submenu_position) {
        return false;
    }
    match opener {
        Some(opener) => is_candidate(focused, opener, direction, true),
        None => false,
    }
}

/// What activating a submenu entry does (`openSubmenuOrRun`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuClick {
    /// The entry's own action runs.
    Run,
    /// Focus moves into the submenu.
    FocusSubmenu,
    /// The opener itself takes focus, showing its submenu.
    FocusOpener,
}

/// Entries with their own action run it. Touch has no hover, so a tap
/// opens their submenu instead. Keys and gamepads, whose clicks have
/// no count (`detail` 0), move into the submenu; a counted pointer
/// click only focuses the opener.
pub fn submenu_click(
    has_own_action: bool,
    pointer_type: Option<&str>,
    detail: i64,
) -> SubmenuClick {
    let touch_like = matches!(pointer_type, Some("touch") | Some("pen"));
    if has_own_action && !touch_like {
        return SubmenuClick::Run;
    }
    if detail == 0 {
        SubmenuClick::FocusSubmenu
    } else {
        SubmenuClick::FocusOpener
    }
}

/// Which submenu button `focusSubmenu` focuses first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuFirstTarget {
    /// The first enabled button marked near the anchor.
    NearAnchor,
    /// The first enabled button.
    FirstEnabled,
    /// No enabled button; focus stays where it is.
    None,
}

pub fn submenu_first_target(near_anchor_enabled: bool, any_enabled: bool) -> SubmenuFirstTarget {
    if near_anchor_enabled {
        SubmenuFirstTarget::NearAnchor
    } else if any_enabled {
        SubmenuFirstTarget::FirstEnabled
    } else {
        SubmenuFirstTarget::None
    }
}

/// Which side a fly-out shows on, from its container's classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlyoutSide {
    OpenStart,
    OpenEnd,
    Unknown,
}

/// What a horizontal arrow key does in a context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuKey {
    /// Back out of the submenu to the entry that opened it.
    LeaveToOpener,
    /// Forward into the focused entry's submenu.
    EnterSubmenu,
    /// Not a submenu key; the menu's other handling decides.
    None,
}

/// The menu keydown decision: forward enters a submenu, backward
/// leaves it. A TV remote's arrows follow the side the fly-out shows
/// on, physically in both text directions; without a known side, and
/// for every other input, the text direction decides.
pub fn submenu_key(
    direction: GamepadAction,
    rtl: bool,
    television: bool,
    flyout_side: FlyoutSide,
    in_submenu: bool,
    focused_in_menu: bool,
    focused_has_submenu: bool,
) -> SubmenuKey {
    let opens_left = if television {
        flyout_side == FlyoutSide::OpenStart || (rtl && flyout_side != FlyoutSide::OpenEnd)
    } else {
        rtl
    };
    let forward = direction
        == if opens_left {
            GamepadAction::Left
        } else {
            GamepadAction::Right
        };
    let backward = direction
        == if opens_left {
            GamepadAction::Right
        } else {
            GamepadAction::Left
        };
    if in_submenu && backward {
        SubmenuKey::LeaveToOpener
    } else if forward && focused_in_menu && focused_has_submenu {
        SubmenuKey::EnterSubmenu
    } else {
        SubmenuKey::None
    }
}

/// The arrow key a direction sends, and how it is contained: the
/// boundary stops its propagation, so page shortcuts listening for
/// the same arrows never see a key meant for the control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrowKeyDispatch {
    pub key: &'static str,
    pub shift_key: bool,
    pub stop_at_boundary: bool,
}

pub fn arrow_key_dispatch(direction: GamepadAction, shift_key: bool) -> ArrowKeyDispatch {
    ArrowKeyDispatch {
        key: match direction {
            GamepadAction::Up => "ArrowUp",
            GamepadAction::Down => "ArrowDown",
            GamepadAction::Left => "ArrowLeft",
            _ => "ArrowRight",
        },
        shift_key,
        stop_at_boundary: true,
    }
}

/// The state `moveGamepadFocus` decides from, before spatial lookup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectionContext {
    /// A TV remote, whose own arrow key already reached any group.
    pub remote: bool,
    /// The direction is held, so this is a repeat.
    pub repeat: bool,
    pub focus_scrolled_away: bool,
    /// The focused element is an area slider the controller selected.
    pub area_slider_active: bool,
    /// The focused element sits in an arrow-key group.
    pub in_arrow_key_group: bool,
    /// The group was sent the key and did not use it.
    pub group_key_unused: bool,
    /// `flyout_opener_available` for this direction.
    pub flyout_opener: bool,
}

/// The first thing a controller direction does. Exactly one step runs
/// per press: a control that takes the key never also moves focus,
/// and a remote never re-sends a key its own press already delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionStep {
    /// Send the arrow key to the selected area slider; holding the
    /// direction takes the larger steps of Shift.
    AreaSlider { shift_key: bool },
    /// Send the arrow key into the group (calendar, emote picker,
    /// stats chart). If it goes unused, decide again with
    /// `group_key_unused` set.
    ArrowKeyGroup,
    /// Focus returns to the fly-out's opener.
    FlyoutOpener,
    /// Ordinary spatial focus movement.
    Spatial,
}

pub fn direction_step(context: &DirectionContext) -> DirectionStep {
    if context.area_slider_active && !context.focus_scrolled_away {
        return DirectionStep::AreaSlider {
            shift_key: context.repeat,
        };
    }
    if !context.remote
        && context.in_arrow_key_group
        && !context.focus_scrolled_away
        && !context.group_key_unused
    {
        return DirectionStep::ArrowKeyGroup;
    }
    if context.flyout_opener {
        return DirectionStep::FlyoutOpener;
    }
    DirectionStep::Spatial
}

/// `isRemoteActivationTarget`: what a remote's Enter activates
/// directly instead of clicking through. An area slider is selected
/// and let go like a range input.
pub fn is_remote_activation_target(
    is_html_element: bool,
    is_body: bool,
    visible: bool,
    is_area_slider: bool,
    input_type: Option<&str>,
) -> bool {
    !is_html_element
        || is_body
        || !visible
        || is_area_slider
        || matches!(input_type, Some("checkbox") | Some("radio") | Some("range"))
}

/// Activating a range input or area slider selects it, or lets it go
/// when it is already selected. Returns the new selected state, or
/// `None` when the element is neither.
pub fn toggled_range_active(is_range_or_area_slider: bool, currently_active: bool) -> Option<bool> {
    is_range_or_area_slider.then_some(!currently_active)
}

/// Back lets go of a selected range or area slider before it closes
/// anything: true when there was one to deactivate.
pub fn deactivates_active_range(is_html_element: bool, has_active_attribute: bool) -> bool {
    is_html_element && has_active_attribute
}

/// Whether a disabled element is skipped as a focus stop. A group's
/// `aria-disabled` items keep the focus arrow keys gave them, such as
/// locked emotes; a truly disabled element never takes focus.
pub fn skipped_as_disabled(disabled: bool, aria_disabled: bool, in_arrow_key_group: bool) -> bool {
    disabled || (aria_disabled && !in_arrow_key_group)
}

/// `getArrowKeyGroupRect`: what shows of the group whose arrow keys
/// lead to the element. Its other items are no stops, so the one that
/// is stands for the whole group, clipped to the visible area.
pub fn arrow_key_group_rect(group: &Rect, visible_area: &Rect) -> Option<Rect> {
    if !rects_overlap(group, visible_area) {
        return None;
    }
    Some(Rect {
        left: group.left.max(visible_area.left),
        top: group.top.max(visible_area.top),
        right: group.right.min(visible_area.right),
        bottom: group.bottom.min(visible_area.bottom),
    })
}

/// Whether a calendar grid key leaves the days instead of moving in
/// the month: at the ends, up and down move on to the buttons around
/// the days for input without Tab. With Tab, the month turns instead.
pub fn calendar_key_leaves_days(
    direction: GamepadAction,
    moves_without_tab: bool,
    next_month_differs: bool,
    next_out_of_range: bool,
) -> bool {
    (direction == GamepadAction::Up || direction == GamepadAction::Down)
        && moves_without_tab
        && (next_month_differs || next_out_of_range)
}

/// Where a stats chart key lands: past either end, input without Tab
/// leaves the chart; otherwise the focus clamps to the end point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatsPointKey {
    LeaveChart,
    FocusPoint(i64),
}

pub fn stats_point_key(target: i64, last: i64, moves_without_tab: bool) -> StatsPointKey {
    if (target < 0 || target > last) && moves_without_tab {
        StatsPointKey::LeaveChart
    } else {
        StatsPointKey::FocusPoint(target.clamp(0, last))
    }
}

/// The color area's step for an arrow key, or `None` when the key is
/// a TV remote moving past the unselected area. Remotes have no Shift
/// key, so with it a keyboard still takes the larger steps; the
/// synthetic key a selected area receives is untrusted and moves it.
pub fn saturation_value_step(is_trusted: bool, shift_key: bool, television: bool) -> Option<f64> {
    if is_trusted && !shift_key && television {
        None
    } else if shift_key {
        Some(10.0)
    } else {
        Some(1.0)
    }
}

/// `adjustSaturationValue`'s next saturation and value, each clamped
/// to 0..=100. Left/right move saturation, up/down the value.
pub fn adjusted_saturation_value(
    saturation: f64,
    value: f64,
    direction: GamepadAction,
    step: f64,
) -> (f64, f64) {
    let clamp = |number: f64| number.clamp(0.0, 100.0);
    match direction {
        GamepadAction::Left => (clamp(saturation - step), value),
        GamepadAction::Right => (clamp(saturation + step), value),
        GamepadAction::Up => (saturation, clamp(value + step)),
        GamepadAction::Down => (saturation, clamp(value - step)),
        _ => (saturation, value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn pressed_actions_from_buttons_and_axes() {
        let mut buttons = vec![None; 16];
        buttons[0] = Some(GamepadButton {
            pressed: true,
            value: 0.0,
        });
        buttons[12] = Some(GamepadButton {
            pressed: false,
            value: 0.5,
        });
        buttons[13] = Some(GamepadButton {
            pressed: false,
            value: 0.51,
        });
        let gamepad = GamepadReading {
            buttons,
            horizontal_axis: -0.55,
            vertical_axis: 0.54,
        };
        assert_eq!(
            pressed_actions(&[gamepad]),
            vec![
                GamepadAction::Down,
                GamepadAction::Left,
                GamepadAction::Primary
            ]
        );
        assert!(pressed_actions(&[]).is_empty());
        let tilted = GamepadReading {
            buttons: Vec::new(),
            horizontal_axis: 1.0,
            vertical_axis: -1.0,
        };
        assert_eq!(
            pressed_actions(&[tilted]),
            vec![GamepadAction::Up, GamepadAction::Right]
        );
    }

    #[test]
    fn axes_count_only_once_centered() {
        let mut centered = CenteredAxes::new();
        assert_eq!(centered.read_axis(0, "pad", 0, 1.0), 0.0);
        assert_eq!(centered.read_axis(0, "pad", 0, 0.1), 0.1);
        assert_eq!(centered.read_axis(0, "pad", 0, 1.0), 1.0);
        // Another axis and another pad at the same index start uncentered.
        assert_eq!(centered.read_axis(0, "pad", 1, 1.0), 0.0);
        assert_eq!(centered.read_axis(0, "other", 0, 1.0), 0.0);
        centered.read_axis(1, "pad", 0, 0.0);
        centered.retain_connected(&[1]);
        assert_eq!(centered.read_axis(0, "other", 0, 0.0), 0.0);
        assert_eq!(centered.read_axis(1, "pad", 0, 0.9), 0.9);
    }

    #[test]
    fn held_directions_repeat_and_release() {
        let mut held = HeldActions::new();
        assert_eq!(
            held.poll(GamepadAction::Down, true, 1000.0),
            PollEvent::Run { repeat: false }
        );
        assert_eq!(
            held.poll(GamepadAction::Down, true, 1349.0),
            PollEvent::Idle
        );
        assert_eq!(
            held.poll(GamepadAction::Down, true, 1350.0),
            PollEvent::Run { repeat: true }
        );
        assert_eq!(
            held.poll(GamepadAction::Down, true, 1459.0),
            PollEvent::Idle
        );
        assert_eq!(
            held.poll(GamepadAction::Down, false, 1500.0),
            PollEvent::Release
        );
        assert_eq!(
            held.poll(GamepadAction::Down, false, 1500.0),
            PollEvent::Idle
        );
        // Non-directions never repeat and never release.
        assert_eq!(
            held.poll(GamepadAction::Primary, true, 0.0),
            PollEvent::Run { repeat: false }
        );
        assert_eq!(
            held.poll(GamepadAction::Primary, true, 1e9),
            PollEvent::Idle
        );
        assert_eq!(
            held.poll(GamepadAction::Primary, false, 1e9),
            PollEvent::Idle
        );
        assert!(held.is_empty());
    }

    #[test]
    fn stick_scroll_math() {
        assert_eq!(strongest_scroll_axis(&[0.3, -0.8, 0.8]), -0.8);
        assert_eq!(strongest_scroll_axis(&[]), 0.0);
        assert_eq!(stick_scroll_delta(0.19, 16.0), None);
        assert_eq!(stick_scroll_delta(0.2, 16.0), Some(0.0));
        // Full tilt for a capped 50ms frame: 1800 * 0.05 = 90px.
        assert_eq!(stick_scroll_delta(1.0, 500.0), Some(90.0));
        assert_eq!(stick_scroll_delta(-1.0, 50.0), Some(-90.0));
        let half = stick_scroll_delta(0.6, 1000.0).expect("outside dead zone");
        assert!((half - 22.5).abs() < 1e-9);
    }

    #[test]
    fn rect_geometry() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert!(rects_overlap(&a, &rect(5.0, 5.0, 15.0, 15.0)));
        assert!(!rects_overlap(&a, &rect(10.0, 0.0, 20.0, 10.0)));
        assert!(!rects_overlap(&a, &rect(5.0, 5.0, 5.0, 15.0)));
        assert!(contains_rect(&a, &rect(0.0, 0.0, 10.0, 10.0)));
        assert!(!contains_rect(&a, &rect(-1.0, 0.0, 10.0, 10.0)));
        assert_eq!(rect_center(&a), (5.0, 5.0));
        assert!(is_on_screen(&rect(-5.0, -5.0, 5.0, 5.0), 100.0, 100.0));
        assert!(!is_on_screen(&rect(-5.0, 0.0, 0.0, 5.0), 100.0, 100.0));
        assert!(!is_on_screen(&rect(0.0, 100.0, 5.0, 105.0), 100.0, 100.0));
    }

    #[test]
    fn page_scroll_distance_branches() {
        let scroller = PageScroller {
            scroll_top: 300.0,
            scroll_height: 2000.0,
            client_height: 800.0,
        };
        assert_eq!(
            page_scroll_distance(GamepadAction::Down, None, None, 800.0),
            0.0
        );
        assert_eq!(
            page_scroll_distance(GamepadAction::Left, None, Some(&scroller), 800.0),
            0.0
        );
        assert_eq!(
            page_scroll_distance(GamepadAction::Up, None, Some(&scroller), 800.0),
            300.0
        );
        assert_eq!(
            page_scroll_distance(GamepadAction::Down, None, Some(&scroller), 800.0),
            400.0
        );
        // The focus stays clear of the far quarter.
        let focus = rect(0.0, 500.0, 10.0, 700.0);
        assert_eq!(
            page_scroll_distance(GamepadAction::Down, Some(&focus), Some(&scroller), 800.0),
            300.0
        );
        assert_eq!(
            page_scroll_distance(GamepadAction::Up, Some(&focus), Some(&scroller), 800.0),
            0.0
        );
        let at_end = PageScroller {
            scroll_top: 1200.0,
            ..scroller
        };
        assert_eq!(
            page_scroll_distance(GamepadAction::Down, None, Some(&at_end), 800.0),
            0.0
        );
    }

    #[test]
    fn candidate_directions() {
        let source = rect(100.0, 100.0, 200.0, 200.0);
        assert!(is_candidate(
            &source,
            &rect(0.0, 100.0, 90.0, 200.0),
            GamepadAction::Left,
            false
        ));
        assert!(!is_candidate(
            &source,
            &rect(210.0, 100.0, 300.0, 200.0),
            GamepadAction::Left,
            false
        ));
        assert!(is_candidate(
            &source,
            &rect(210.0, 100.0, 300.0, 200.0),
            GamepadAction::Right,
            false
        ));
        assert!(is_candidate(
            &source,
            &rect(100.0, 0.0, 200.0, 90.0),
            GamepadAction::Up,
            false
        ));
        assert!(is_candidate(
            &source,
            &rect(100.0, 210.0, 200.0, 300.0),
            GamepadAction::Down,
            false
        ));
        // Inside counts by center, with a 1px margin.
        assert!(is_candidate(
            &source,
            &rect(110.0, 110.0, 130.0, 130.0),
            GamepadAction::Left,
            true
        ));
        assert!(!is_candidate(
            &source,
            &rect(140.0, 110.0, 160.0, 130.0),
            GamepadAction::Left,
            true
        ));
        assert!(is_candidate(
            &source,
            &rect(110.0, 160.0, 130.0, 180.0),
            GamepadAction::Down,
            true
        ));
    }

    #[test]
    fn better_candidate_prefers_the_beam() {
        let source = rect(100.0, 100.0, 200.0, 200.0);
        let in_line = rect(100.0, 300.0, 200.0, 400.0);
        let nearer_diagonal = rect(300.0, 210.0, 400.0, 300.0);
        assert!(in_beam(&source, &in_line, GamepadAction::Down));
        assert!(lies_beyond(&source, &nearer_diagonal, GamepadAction::Down));
        assert!(is_better_candidate(
            &source,
            &in_line,
            &nearer_diagonal,
            GamepadAction::Down,
            800.0
        ));
        assert!(!is_better_candidate(
            &source,
            &nearer_diagonal,
            &in_line,
            GamepadAction::Down,
            800.0
        ));
        // Far below, the diagonal entirely before it wins instead.
        let far = rect(100.0, 900.0, 200.0, 1000.0);
        assert!(!beam_beats(
            &source,
            &far,
            &nearer_diagonal,
            GamepadAction::Down,
            800.0
        ));
        // Left/right beam wins regardless of distance.
        let far_left = rect(-900.0, 100.0, -800.0, 200.0);
        let diagonal_left = rect(0.0, 300.0, 90.0, 400.0);
        assert!(beam_beats(
            &source,
            &far_left,
            &diagonal_left,
            GamepadAction::Left,
            800.0
        ));
        // Same beam: weighted distance decides.
        let near = rect(100.0, 210.0, 200.0, 300.0);
        assert!(is_better_candidate(
            &source,
            &near,
            &in_line,
            GamepadAction::Down,
            800.0
        ));
        assert_eq!(
            major_axis_distance(&source, &near, GamepadAction::Down),
            10.0
        );
        assert_eq!(
            major_axis_distance_to_far_edge(&source, &near, GamepadAction::Down),
            100.0
        );
        assert_eq!(
            weighted_distance(&source, &near, GamepadAction::Down),
            1300.0
        );
    }

    #[test]
    fn small_helpers() {
        assert_eq!(line_end_direction(Some("rtl")), GamepadAction::Left);
        assert_eq!(line_end_direction(Some("ltr")), GamepadAction::Right);
        assert_eq!(line_end_direction(None), GamepadAction::Right);
        assert!(is_pinned("fixed") && is_pinned("sticky") && !is_pinned("absolute"));
        assert_eq!(arrow_key_direction("ArrowUp"), Some(GamepadAction::Up));
        assert_eq!(arrow_key_direction("Enter"), None);
        assert_eq!(GamepadAction::Menu.button_index(), 3);
        assert_eq!(GamepadAction::PlayPause.name(), "playPause");
    }

    #[test]
    fn range_input_adjustment() {
        assert_eq!(
            adjusted_range_value(0.0, 100.0, 5.0, 50.0, GamepadAction::Right),
            55.0
        );
        assert_eq!(
            adjusted_range_value(0.0, 100.0, 5.0, 50.0, GamepadAction::Left),
            45.0
        );
        assert_eq!(
            adjusted_range_value(0.0, 100.0, 5.0, 98.0, GamepadAction::Up),
            100.0
        );
        // No usable step: a hundredth of the range.
        assert_eq!(
            adjusted_range_value(0.0, 200.0, f64::NAN, 50.0, GamepadAction::Down),
            48.0
        );
        assert_eq!(
            adjusted_range_value(10.0, 20.0, 0.0, f64::NAN, GamepadAction::Right),
            10.1
        );
    }

    #[test]
    fn flyout_leaves_toward_its_opener_only() {
        // Fly-out right of its menu: left returns, right stays inside.
        let focused = rect(300.0, 100.0, 420.0, 130.0);
        let opener = rect(100.0, 100.0, 280.0, 130.0);
        assert!(flyout_opener_available(
            GamepadAction::Left,
            true,
            "fixed",
            &focused,
            Some(&opener)
        ));
        assert!(!flyout_opener_available(
            GamepadAction::Right,
            true,
            "fixed",
            &focused,
            Some(&opener)
        ));
        // Vertical directions never leave through the opener.
        assert!(!flyout_opener_available(
            GamepadAction::Up,
            true,
            "fixed",
            &focused,
            Some(&opener)
        ));
        // A fly-out covering part of its menu: centers tell the side.
        let covering = rect(200.0, 100.0, 420.0, 130.0);
        assert!(flyout_opener_available(
            GamepadAction::Left,
            true,
            "fixed",
            &covering,
            Some(&opener)
        ));
        // Inline narrow submenu is one menu: no hand-back, no positioning,
        // and its navigation root is the parent menu.
        assert!(!flyout_opener_available(
            GamepadAction::Left,
            true,
            "static",
            &focused,
            Some(&opener)
        ));
        assert!(is_inline_menu("static") && !should_position_submenu("static"));
        assert!(should_position_submenu("fixed"));
        assert!(navigation_root_is_parent_menu(true, "static"));
        assert!(!navigation_root_is_parent_menu(true, "fixed"));
        assert!(!navigation_root_is_parent_menu(false, "static"));
        // No nested menu or no opener entry: spatial movement decides.
        assert!(!flyout_opener_available(
            GamepadAction::Left,
            false,
            "fixed",
            &focused,
            Some(&opener)
        ));
        assert!(!flyout_opener_available(
            GamepadAction::Left,
            true,
            "fixed",
            &focused,
            None
        ));
    }

    #[test]
    fn submenu_entry_click_detail_zero_enters() {
        // Own action runs for keys, gamepads, and mouse alike.
        assert_eq!(submenu_click(true, None, 0), SubmenuClick::Run);
        assert_eq!(submenu_click(true, Some("mouse"), 1), SubmenuClick::Run);
        // Touch and pen open the submenu instead of running.
        assert_eq!(
            submenu_click(true, Some("touch"), 1),
            SubmenuClick::FocusOpener
        );
        assert_eq!(
            submenu_click(true, Some("pen"), 1),
            SubmenuClick::FocusOpener
        );
        // No own action: detail 0 (keys, gamepads) moves in, a counted
        // pointer click only focuses the opener.
        assert_eq!(submenu_click(false, None, 0), SubmenuClick::FocusSubmenu);
        assert_eq!(
            submenu_click(false, Some("mouse"), 1),
            SubmenuClick::FocusOpener
        );
        assert_eq!(
            submenu_first_target(true, true),
            SubmenuFirstTarget::NearAnchor
        );
        assert_eq!(
            submenu_first_target(false, true),
            SubmenuFirstTarget::FirstEnabled
        );
        assert_eq!(submenu_first_target(false, false), SubmenuFirstTarget::None);
    }

    #[test]
    fn submenu_keys_follow_side_for_television() {
        use FlyoutSide::*;
        // Plain LTR: right enters, left leaves.
        assert_eq!(
            submenu_key(
                GamepadAction::Right,
                false,
                false,
                Unknown,
                false,
                true,
                true
            ),
            SubmenuKey::EnterSubmenu
        );
        assert_eq!(
            submenu_key(
                GamepadAction::Left,
                false,
                false,
                Unknown,
                true,
                true,
                false
            ),
            SubmenuKey::LeaveToOpener
        );
        // RTL mirrors both.
        assert_eq!(
            submenu_key(GamepadAction::Left, true, false, Unknown, false, true, true),
            SubmenuKey::EnterSubmenu
        );
        assert_eq!(
            submenu_key(
                GamepadAction::Right,
                true,
                false,
                Unknown,
                true,
                true,
                false
            ),
            SubmenuKey::LeaveToOpener
        );
        // Television follows the fly-out's physical side, even in RTL:
        // opened to the end (right), right enters and left leaves.
        assert_eq!(
            submenu_key(GamepadAction::Right, true, true, OpenEnd, false, true, true),
            SubmenuKey::EnterSubmenu
        );
        assert_eq!(
            submenu_key(GamepadAction::Left, true, true, OpenEnd, true, true, false),
            SubmenuKey::LeaveToOpener
        );
        assert_eq!(
            submenu_key(
                GamepadAction::Left,
                false,
                true,
                OpenStart,
                false,
                true,
                true
            ),
            SubmenuKey::EnterSubmenu
        );
        // Television with no known side falls back to text direction.
        assert_eq!(
            submenu_key(GamepadAction::Left, true, true, Unknown, false, true, true),
            SubmenuKey::EnterSubmenu
        );
        // Vertical keys and entries without a submenu are not submenu keys.
        assert_eq!(
            submenu_key(GamepadAction::Down, false, false, Unknown, true, true, true),
            SubmenuKey::None
        );
        assert_eq!(
            submenu_key(
                GamepadAction::Right,
                false,
                false,
                Unknown,
                false,
                true,
                false
            ),
            SubmenuKey::None
        );
    }

    #[test]
    fn direction_precedence_never_double_handles() {
        let base = DirectionContext::default();
        // Selected area slider wins over group and fly-out; holding the
        // direction is Shift, a fresh press is not.
        let area = DirectionContext {
            area_slider_active: true,
            in_arrow_key_group: true,
            flyout_opener: true,
            ..base
        };
        assert_eq!(
            direction_step(&area),
            DirectionStep::AreaSlider { shift_key: false }
        );
        assert_eq!(
            direction_step(&DirectionContext {
                repeat: true,
                ..area
            }),
            DirectionStep::AreaSlider { shift_key: true }
        );
        // Scrolled away, the slider lets go instead of changing.
        assert_eq!(
            direction_step(&DirectionContext {
                focus_scrolled_away: true,
                ..area
            }),
            DirectionStep::FlyoutOpener
        );
        // Group before fly-out; unused group key falls through once.
        let group = DirectionContext {
            in_arrow_key_group: true,
            flyout_opener: true,
            ..base
        };
        assert_eq!(direction_step(&group), DirectionStep::ArrowKeyGroup);
        assert_eq!(
            direction_step(&DirectionContext {
                group_key_unused: true,
                ..group
            }),
            DirectionStep::FlyoutOpener
        );
        // A remote's own key already reached the group: never re-sent,
        // so the fly-out (or spatial) is next, even on repeat.
        assert_eq!(
            direction_step(&DirectionContext {
                remote: true,
                repeat: true,
                ..group
            }),
            DirectionStep::FlyoutOpener
        );
        // Repeat does not gate leaving a fly-out.
        assert_eq!(
            direction_step(&DirectionContext {
                repeat: true,
                flyout_opener: true,
                ..base
            }),
            DirectionStep::FlyoutOpener
        );
        assert_eq!(direction_step(&base), DirectionStep::Spatial);
        // The dispatched key stops at its boundary either way.
        let dispatch = arrow_key_dispatch(GamepadAction::Left, true);
        assert_eq!(dispatch.key, "ArrowLeft");
        assert!(dispatch.shift_key && dispatch.stop_at_boundary);
    }

    #[test]
    fn area_slider_activation_and_disabled_group_items() {
        assert!(is_remote_activation_target(true, false, true, true, None));
        assert!(is_remote_activation_target(
            true,
            false,
            true,
            false,
            Some("range")
        ));
        assert!(!is_remote_activation_target(
            true,
            false,
            true,
            false,
            Some("text")
        ));
        assert_eq!(toggled_range_active(true, false), Some(true));
        assert_eq!(toggled_range_active(true, true), Some(false));
        assert_eq!(toggled_range_active(false, false), None);
        assert!(deactivates_active_range(true, true));
        assert!(!deactivates_active_range(true, false));
        // Locked emotes keep arrow-key focus; disabled never does.
        assert!(!skipped_as_disabled(false, true, true));
        assert!(skipped_as_disabled(false, true, false));
        assert!(skipped_as_disabled(true, false, true));
        // The group stands for its one stop, clipped to what shows.
        let group = rect(0.0, 0.0, 400.0, 300.0);
        let area = rect(100.0, 50.0, 500.0, 200.0);
        assert_eq!(
            arrow_key_group_rect(&group, &area),
            Some(rect(100.0, 50.0, 400.0, 200.0))
        );
        assert_eq!(
            arrow_key_group_rect(&group, &rect(500.0, 0.0, 600.0, 100.0)),
            None
        );
    }

    #[test]
    fn arrow_groups_leave_at_their_ends_without_tab() {
        // Calendar: up/down past the month leave only without Tab.
        assert!(calendar_key_leaves_days(
            GamepadAction::Up,
            true,
            true,
            false
        ));
        assert!(calendar_key_leaves_days(
            GamepadAction::Down,
            true,
            false,
            true
        ));
        assert!(!calendar_key_leaves_days(
            GamepadAction::Up,
            false,
            true,
            false
        ));
        assert!(!calendar_key_leaves_days(
            GamepadAction::Left,
            true,
            true,
            true
        ));
        assert!(!calendar_key_leaves_days(
            GamepadAction::Down,
            true,
            false,
            false
        ));
        // Stats chart: past either end leaves, otherwise clamps.
        assert_eq!(stats_point_key(-1, 9, true), StatsPointKey::LeaveChart);
        assert_eq!(stats_point_key(10, 9, true), StatsPointKey::LeaveChart);
        assert_eq!(stats_point_key(-1, 9, false), StatsPointKey::FocusPoint(0));
        assert_eq!(stats_point_key(10, 9, false), StatsPointKey::FocusPoint(9));
        assert_eq!(stats_point_key(4, 9, true), StatsPointKey::FocusPoint(4));
    }

    #[test]
    fn color_area_moves_only_once_selected() {
        // A trusted remote arrow passes the unselected area by.
        assert_eq!(saturation_value_step(true, false, true), None);
        // Shift still means a keyboard's larger steps on television.
        assert_eq!(saturation_value_step(true, true, true), Some(10.0));
        // The synthetic key for a selected area is untrusted and moves.
        assert_eq!(saturation_value_step(false, false, true), Some(1.0));
        assert_eq!(saturation_value_step(false, true, true), Some(10.0));
        assert_eq!(saturation_value_step(true, false, false), Some(1.0));
        assert_eq!(
            adjusted_saturation_value(50.0, 50.0, GamepadAction::Right, 1.0),
            (51.0, 50.0)
        );
        assert_eq!(
            adjusted_saturation_value(50.0, 50.0, GamepadAction::Down, 10.0),
            (50.0, 40.0)
        );
        assert_eq!(
            adjusted_saturation_value(99.0, 1.0, GamepadAction::Right, 10.0),
            (100.0, 1.0)
        );
        assert_eq!(
            adjusted_saturation_value(0.0, 100.0, GamepadAction::Up, 1.0),
            (0.0, 100.0)
        );
    }
}
