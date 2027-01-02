//! Controller DOM layer: gamepad polling, TV-remote arrows, and
//! spatial focus for the web build. Decisions stay in
//! `opentubex-core` (`gamepad_navigation` / `gamepad_input`); this
//! module only reads the DOM and gamepads and applies them.
//!
//! Groups (calendar days, emote picker, stats chart) join by
//! marking their container `data-arrow-key-group`; no such surface
//! exists in the web build yet, so nothing is marked today. Menus
//! join with `role="menu"` fly-outs inside an entry that carries
//! `aria-haspopup="menu"`.

use opentubex_core::gamepad_input::moves_without_tab;
use opentubex_core::gamepad_navigation::{arrow_key_direction, GamepadAction};

/// Focus stops the spatial search considers.
pub const FOCUS_CANDIDATE_SELECTOR: &str = "a[href], button, input, select, textarea, \
    [tabindex]:not([tabindex=\"-1\"]), [role=\"button\"], [role=\"menuitem\"], \
    [role=\"slider\"], [role=\"tab\"], [role=\"checkbox\"], [role=\"radio\"]";

/// Whether a user agent string looks like a TV browser, whose
/// remote arrows have no Tab key to leave a group with.
pub fn is_television_user_agent(user_agent: &str) -> bool {
    let ua = user_agent.to_ascii_lowercase();
    [
        "smarttv",
        "smart-tv",
        "googletv",
        "google tv",
        "android tv",
        "bravia",
        "webos",
        "tizen",
        "viera",
        "philips tv",
        "hbbtv",
        "netcast",
        " tv;",
        " tv)",
    ]
    .iter()
    .any(|marker| ua.contains(marker))
}

/// A remote arrow key that should move focus spatially instead of
/// scrolling the page. Ordinary keyboard arrows keep their native
/// behavior (and any group handler sees them directly); only a TV
/// remote, which has no Tab, is intercepted, and never while
/// typing in a field.
pub fn remote_arrow_action(
    television: bool,
    gamepad_input_last: bool,
    key: &str,
    typing: bool,
    modified: bool,
) -> Option<GamepadAction> {
    if typing || modified || !moves_without_tab(television, gamepad_input_last) {
        return None;
    }
    if !television {
        return None;
    }
    arrow_key_direction(key)
}

#[cfg(target_arch = "wasm32")]
mod dom {
    use super::{is_television_user_agent, remote_arrow_action, FOCUS_CANDIDATE_SELECTOR};
    use opentubex_core::gamepad_input::{moves_without_tab, GamepadInputLast};
    use opentubex_core::gamepad_navigation::{
        arrow_key_dispatch, deactivates_active_range, direction_step, flyout_opener_available,
        is_better_candidate, is_candidate, is_on_screen, is_remote_activation_target,
        page_scroll_distance, pressed_actions, skipped_as_disabled, stick_scroll_delta,
        strongest_scroll_axis, submenu_click, submenu_first_target, toggled_range_active,
        CenteredAxes, DirectionContext, DirectionStep, GamepadAction, GamepadButton,
        GamepadReading, HeldActions, PageScroller, PollEvent, Rect, SubmenuClick,
        SubmenuFirstTarget, ARROW_KEY_GROUP_SELECTOR, GAMEPAD_ACTION_EVENT,
        GAMEPAD_ACTIVE_RANGE_ATTRIBUTE, GAMEPAD_SCROLL_AXIS,
    };
    use std::cell::RefCell;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsValue;

    type Obj = JsValue;

    fn get(object: &Obj, key: &str) -> Obj {
        leptos::web_sys::js_sys::Reflect::get(object, &JsValue::from_str(key))
            .unwrap_or(JsValue::UNDEFINED)
    }

    fn set(object: &Obj, key: &str, value: Obj) {
        let _ = leptos::web_sys::js_sys::Reflect::set(object, &JsValue::from_str(key), &value);
    }

    fn call(object: &Obj, method: &str, args: &[Obj]) -> Obj {
        let function = get(object, method);
        let Ok(function) = function.dyn_into::<leptos::web_sys::js_sys::Function>() else {
            return JsValue::UNDEFINED;
        };
        let array = leptos::web_sys::js_sys::Array::new();
        for arg in args {
            array.push(arg);
        }
        function.apply(object, &array).unwrap_or(JsValue::UNDEFINED)
    }

    use wasm_bindgen::JsCast;

    fn construct(constructor: &Obj, args: &leptos::web_sys::js_sys::Array) -> Obj {
        match constructor
            .clone()
            .dyn_into::<leptos::web_sys::js_sys::Function>()
        {
            Ok(function) => leptos::web_sys::js_sys::Reflect::construct(&function, args)
                .unwrap_or(JsValue::UNDEFINED),
            Err(_) => JsValue::UNDEFINED,
        }
    }

    fn text(value: &Obj) -> String {
        value.as_string().unwrap_or_default()
    }

    fn number(value: &Obj) -> f64 {
        value.as_f64().unwrap_or(0.0)
    }

    fn truthy(value: &Obj) -> bool {
        value.as_bool().unwrap_or(false)
    }

    fn present(value: &Obj) -> bool {
        !value.is_null() && !value.is_undefined()
    }

    fn window() -> Obj {
        leptos::web_sys::window()
            .map(JsValue::from)
            .unwrap_or(JsValue::UNDEFINED)
    }

    fn document() -> Obj {
        get(&window(), "document")
    }

    fn active_element() -> Obj {
        get(&document(), "activeElement")
    }

    fn is_body(element: &Obj) -> bool {
        !present(element) || text(&get(element, "tagName")) == "BODY"
    }

    fn rect_of(element: &Obj) -> Rect {
        let rect = call(element, "getBoundingClientRect", &[]);
        Rect {
            left: number(&get(&rect, "left")),
            top: number(&get(&rect, "top")),
            right: number(&get(&rect, "right")),
            bottom: number(&get(&rect, "bottom")),
        }
    }

    fn focus(element: &Obj) {
        call(element, "focus", &[]);
        let options = leptos::web_sys::js_sys::Object::new();
        set(&options, "block", JsValue::from_str("nearest"));
        set(&options, "inline", JsValue::from_str("nearest"));
        call(element, "scrollIntoView", &[options.into()]);
    }

    fn matches(element: &Obj, selector: &str) -> bool {
        truthy(&call(element, "matches", &[JsValue::from_str(selector)]))
    }

    fn closest(element: &Obj, selector: &str) -> Obj {
        call(element, "closest", &[JsValue::from_str(selector)])
    }

    fn query(root: &Obj, selector: &str) -> Obj {
        call(root, "querySelector", &[JsValue::from_str(selector)])
    }

    fn query_all(root: &Obj, selector: &str) -> Vec<Obj> {
        let list = call(root, "querySelectorAll", &[JsValue::from_str(selector)]);
        let length = number(&get(&list, "length")) as usize;
        (0..length)
            .map(|index| call(&list, "item", &[JsValue::from_f64(index as f64)]))
            .filter(present)
            .collect()
    }

    fn attribute(element: &Obj, name: &str) -> Option<String> {
        let value = call(element, "getAttribute", &[JsValue::from_str(name)]);
        value.as_string()
    }

    fn has_attribute(element: &Obj, name: &str) -> bool {
        truthy(&call(element, "hasAttribute", &[JsValue::from_str(name)]))
    }

    /// Dispatch a synthetic key; true when nobody called
    /// `preventDefault`, so the key went unused.
    fn dispatch_key(element: &Obj, key: &str, shift: bool) -> bool {
        let constructor = get(&window(), "KeyboardEvent");
        let options = leptos::web_sys::js_sys::Object::new();
        set(&options, "key", JsValue::from_str(key));
        set(&options, "shiftKey", JsValue::from_bool(shift));
        set(&options, "bubbles", JsValue::TRUE);
        set(&options, "cancelable", JsValue::TRUE);
        let event = construct(
            &constructor,
            &leptos::web_sys::js_sys::Array::of2(&JsValue::from_str("keydown"), &options.into()),
        );
        truthy(&call(element, "dispatchEvent", &[event]))
    }

    /// Offer the action to the focused element first (the video
    /// plays and seeks with it); true when a handler took it.
    fn offer_action(element: &Obj, action: GamepadAction, repeat: bool) -> bool {
        let constructor = get(&window(), "CustomEvent");
        let detail = leptos::web_sys::js_sys::Object::new();
        set(&detail, "action", JsValue::from_str(action.name()));
        set(&detail, "repeat", JsValue::from_bool(repeat));
        let options = leptos::web_sys::js_sys::Object::new();
        set(&options, "detail", detail.into());
        set(&options, "bubbles", JsValue::TRUE);
        set(&options, "cancelable", JsValue::TRUE);
        let event = construct(
            &constructor,
            &leptos::web_sys::js_sys::Array::of2(
                &JsValue::from_str(GAMEPAD_ACTION_EVENT),
                &options.into(),
            ),
        );
        !truthy(&call(element, "dispatchEvent", &[event]))
    }

    #[derive(Default)]
    struct State {
        held: HeldActions,
        axes: CenteredAxes,
        gamepad_last: GamepadInputLast,
        television: bool,
        polling: bool,
        last_frame: f64,
        scroll_target_picked: bool,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
    }

    fn mark_input(gamepad: bool) {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.gamepad_last.set(gamepad);
            let without_tab = moves_without_tab(state.television, gamepad);
            let root = get(&document(), "documentElement");
            let dataset = get(&root, "dataset");
            set(
                &dataset,
                "movesWithoutTab",
                JsValue::from_str(if without_tab { "true" } else { "false" }),
            );
        });
    }

    fn typing_in(element: &Obj) -> bool {
        if is_body(element) {
            return false;
        }
        let tag = text(&get(element, "tagName"));
        tag == "TEXTAREA"
            || tag == "SELECT"
            || truthy(&get(element, "isContentEditable"))
            || (tag == "INPUT"
                && !matches!(
                    attribute(element, "type").as_deref(),
                    Some("checkbox" | "radio" | "range" | "button" | "submit")
                ))
    }

    fn spatial_move(direction: GamepadAction, repeat: bool, remote: bool, group_unused: bool) {
        let focused = active_element();
        let has_focus = !is_body(&focused);
        if has_focus {
            let in_group = present(&closest(&focused, ARROW_KEY_GROUP_SELECTOR));
            // A fly-out's opener: the entry holding the nested menu.
            let nested_menu = closest(&focused, "[role=\"menu\"]");
            let (in_nested, opener) = if present(&nested_menu) {
                let parent = get(&nested_menu, "parentElement");
                let entry = if present(&parent)
                    && attribute(&parent, "aria-haspopup").as_deref() == Some("menu")
                {
                    parent.clone()
                } else if present(&parent) {
                    let found = query(&parent, ":scope > [aria-haspopup=\"menu\"]");
                    if present(&found) {
                        found
                    } else {
                        JsValue::NULL
                    }
                } else {
                    JsValue::NULL
                };
                // Nested only when another menu wraps this one.
                let outer = if present(&parent) {
                    closest(&parent, "[role=\"menu\"]")
                } else {
                    JsValue::NULL
                };
                (present(&outer) && present(&entry), entry)
            } else {
                (false, JsValue::NULL)
            };
            let submenu_position = if in_nested {
                let style = call(&window(), "getComputedStyle", &[nested_menu.clone()]);
                text(&get(&style, "position"))
            } else {
                String::new()
            };
            let focused_rect = rect_of(&focused);
            let opener_rect = present(&opener).then(|| rect_of(&opener));
            let context = DirectionContext {
                remote,
                repeat,
                focus_scrolled_away: false,
                area_slider_active: matches(&focused, "[role=\"slider\"]")
                    && has_attribute(&focused, GAMEPAD_ACTIVE_RANGE_ATTRIBUTE),
                in_arrow_key_group: in_group,
                group_key_unused: group_unused,
                flyout_opener: flyout_opener_available(
                    direction,
                    in_nested,
                    &submenu_position,
                    &focused_rect,
                    opener_rect.as_ref(),
                ),
            };
            match direction_step(&context) {
                DirectionStep::AreaSlider { shift_key } => {
                    let dispatch = arrow_key_dispatch(direction, shift_key);
                    dispatch_key(&focused, dispatch.key, dispatch.shift_key);
                    return;
                }
                DirectionStep::ArrowKeyGroup => {
                    let dispatch = arrow_key_dispatch(direction, false);
                    if dispatch_key(&focused, dispatch.key, dispatch.shift_key) {
                        // Unused: decide again without the group.
                        spatial_move(direction, repeat, remote, true);
                    }
                    return;
                }
                DirectionStep::FlyoutOpener => {
                    focus(&opener);
                    return;
                }
                DirectionStep::Spatial => {}
            }
        }

        let inner_width = number(&get(&window(), "innerWidth"));
        let inner_height = number(&get(&window(), "innerHeight"));
        let source = has_focus.then(|| rect_of(&focused));
        let mut best: Option<(Obj, Rect)> = None;
        for candidate in query_all(&document(), FOCUS_CANDIDATE_SELECTOR) {
            if has_focus && candidate == focused {
                continue;
            }
            let rect = rect_of(&candidate);
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                continue;
            }
            let in_group = present(&closest(&candidate, ARROW_KEY_GROUP_SELECTOR));
            if skipped_as_disabled(
                truthy(&get(&candidate, "disabled")),
                attribute(&candidate, "aria-disabled").as_deref() == Some("true"),
                in_group,
            ) {
                continue;
            }
            match &source {
                None => {
                    if is_on_screen(&rect, inner_width, inner_height) {
                        focus(&candidate);
                        return;
                    }
                }
                Some(source) => {
                    if !is_candidate(source, &rect, direction, false) {
                        continue;
                    }
                    let better = match &best {
                        None => true,
                        Some((_, best_rect)) => {
                            is_better_candidate(source, &rect, best_rect, direction, inner_height)
                        }
                    };
                    if better {
                        best = Some((candidate, rect));
                    }
                }
            }
        }
        if let Some((candidate, _)) = best {
            focus(&candidate);
            return;
        }
        // Nothing to focus that way: scroll the page on.
        let scroller_element = get(&document(), "scrollingElement");
        let scroller = present(&scroller_element).then(|| PageScroller {
            scroll_top: number(&get(&scroller_element, "scrollTop")),
            scroll_height: number(&get(&scroller_element, "scrollHeight")),
            client_height: number(&get(&scroller_element, "clientHeight")),
        });
        let distance =
            page_scroll_distance(direction, source.as_ref(), scroller.as_ref(), inner_height);
        if distance > 0.0 {
            let signed = if direction == GamepadAction::Up {
                -distance
            } else {
                distance
            };
            call(
                &window(),
                "scrollBy",
                &[JsValue::from_f64(0.0), JsValue::from_f64(signed)],
            );
        }
    }

    fn primary() {
        let focused = active_element();
        if is_body(&focused) {
            spatial_move(GamepadAction::Down, false, false, false);
            return;
        }
        // Submenu entry: gamepad clicks have no count, so focus
        // moves into the fly-out instead of running the entry.
        let nested = query(&focused, "[role=\"menu\"]");
        let has_submenu =
            attribute(&focused, "aria-haspopup").as_deref() == Some("menu") || present(&nested);
        if has_submenu && present(&nested) {
            let decision = submenu_click(has_attribute(&focused, "data-has-own-action"), None, 0);
            match decision {
                SubmenuClick::FocusSubmenu => {
                    let near = query(&nested, "[data-near-anchor]:not([disabled])");
                    let first = query(
                        &nested,
                        "button:not([disabled]), [role=\"menuitem\"]:not([aria-disabled=\"true\"])",
                    );
                    match submenu_first_target(present(&near), present(&first)) {
                        SubmenuFirstTarget::NearAnchor => focus(&near),
                        SubmenuFirstTarget::FirstEnabled => focus(&first),
                        SubmenuFirstTarget::None => {}
                    }
                    return;
                }
                SubmenuClick::FocusOpener => {
                    focus(&focused);
                    return;
                }
                SubmenuClick::Run => {}
            }
        }
        // Range inputs and area sliders are selected, then let go.
        let is_range = text(&get(&focused, "tagName")) == "INPUT"
            && attribute(&focused, "type").as_deref() == Some("range");
        let is_slider = matches(&focused, "[role=\"slider\"]");
        if let Some(active) = toggled_range_active(
            is_range || is_slider,
            has_attribute(&focused, GAMEPAD_ACTIVE_RANGE_ATTRIBUTE),
        ) {
            if active {
                call(
                    &focused,
                    "setAttribute",
                    &[
                        JsValue::from_str(GAMEPAD_ACTIVE_RANGE_ATTRIBUTE),
                        JsValue::from_str("true"),
                    ],
                );
            } else {
                call(
                    &focused,
                    "removeAttribute",
                    &[JsValue::from_str(GAMEPAD_ACTIVE_RANGE_ATTRIBUTE)],
                );
            }
            return;
        }
        call(&focused, "click", &[]);
    }

    fn back() {
        let focused = active_element();
        if deactivates_active_range(
            !is_body(&focused),
            has_attribute(&focused, GAMEPAD_ACTIVE_RANGE_ATTRIBUTE),
        ) {
            call(
                &focused,
                "removeAttribute",
                &[JsValue::from_str(GAMEPAD_ACTIVE_RANGE_ATTRIBUTE)],
            );
            return;
        }
        let target = if is_body(&focused) {
            get(&document(), "body")
        } else {
            focused
        };
        dispatch_key(&target, "Escape", false);
    }

    fn run_action(action: GamepadAction, repeat: bool) {
        mark_input(true);
        let focused = active_element();
        let target = if is_body(&focused) {
            get(&document(), "body")
        } else {
            focused
        };
        if present(&target) && offer_action(&target, action, repeat) {
            return;
        }
        match action {
            GamepadAction::Up
            | GamepadAction::Down
            | GamepadAction::Left
            | GamepadAction::Right => {
                // A selected range input takes left/right itself.
                let active = active_element();
                if !is_body(&active)
                    && has_attribute(&active, GAMEPAD_ACTIVE_RANGE_ATTRIBUTE)
                    && text(&get(&active, "tagName")) == "INPUT"
                {
                    let dispatch = arrow_key_dispatch(action, repeat);
                    dispatch_key(&active, dispatch.key, dispatch.shift_key);
                    return;
                }
                spatial_move(action, repeat, false, false);
            }
            GamepadAction::Primary => primary(),
            GamepadAction::Back => back(),
            GamepadAction::Menu => {
                let constructor = get(&window(), "MouseEvent");
                let options = leptos::web_sys::js_sys::Object::new();
                set(&options, "bubbles", JsValue::TRUE);
                set(&options, "cancelable", JsValue::TRUE);
                let event = construct(
                    &constructor,
                    &leptos::web_sys::js_sys::Array::of2(
                        &JsValue::from_str("contextmenu"),
                        &options.into(),
                    ),
                );
                call(&target, "dispatchEvent", &[event]);
            }
            GamepadAction::PlayPause => {
                let video = query(&document(), "video");
                if present(&video) {
                    if truthy(&get(&video, "paused")) {
                        call(&video, "play", &[]);
                    } else {
                        call(&video, "pause", &[]);
                    }
                }
            }
        }
    }

    fn read_gamepads() -> (Vec<GamepadReading>, Vec<f64>, Vec<i64>) {
        let navigator = get(&window(), "navigator");
        let pads = call(&navigator, "getGamepads", &[]);
        let length = number(&get(&pads, "length")) as usize;
        let mut readings = Vec::new();
        let mut scroll_axes = Vec::new();
        let mut connected = Vec::new();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            for index in 0..length {
                let pad = get(&pads, &index.to_string());
                if !present(&pad) || !truthy(&get(&pad, "connected")) {
                    continue;
                }
                connected.push(index as i64);
                let id = text(&get(&pad, "id"));
                let buttons_js = get(&pad, "buttons");
                let button_count = number(&get(&buttons_js, "length")) as usize;
                let buttons = (0..button_count)
                    .map(|button| {
                        let entry = get(&buttons_js, &button.to_string());
                        present(&entry).then(|| GamepadButton {
                            pressed: truthy(&get(&entry, "pressed")),
                            value: number(&get(&entry, "value")),
                        })
                    })
                    .collect();
                let axes = get(&pad, "axes");
                let axis = |state: &mut State, axis_index: usize| {
                    state.axes.read_axis(
                        index as i64,
                        &id,
                        axis_index,
                        number(&get(&axes, &axis_index.to_string())),
                    )
                };
                let horizontal = axis(&mut state, 0);
                let vertical = axis(&mut state, 1);
                scroll_axes.push(axis(&mut state, GAMEPAD_SCROLL_AXIS));
                readings.push(GamepadReading {
                    buttons,
                    horizontal_axis: horizontal,
                    vertical_axis: vertical,
                });
            }
            state.axes.retain_connected(&connected);
        });
        (readings, scroll_axes, connected)
    }

    fn poll_frame(timestamp: f64) {
        let (readings, scroll_axes, connected) = read_gamepads();
        if connected.is_empty() {
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                state.polling = false;
                state.held.clear();
            });
            return;
        }
        let pressed = pressed_actions(&readings);
        let mut to_run = Vec::new();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            for action in GamepadAction::ORDER {
                if let PollEvent::Run { repeat } =
                    state
                        .held
                        .poll(action, pressed.contains(&action), timestamp)
                {
                    to_run.push((action, repeat));
                }
            }
            // Right stick scrolls; the first tilted frame only
            // picks the target and does not scroll.
            let axis = strongest_scroll_axis(&scroll_axes);
            let elapsed = timestamp - state.last_frame;
            state.last_frame = timestamp;
            match stick_scroll_delta(axis, elapsed) {
                Some(delta) if state.scroll_target_picked => {
                    call(
                        &window(),
                        "scrollBy",
                        &[JsValue::from_f64(0.0), JsValue::from_f64(delta)],
                    );
                }
                Some(_) => state.scroll_target_picked = true,
                None => state.scroll_target_picked = false,
            }
        });
        for (action, repeat) in to_run {
            run_action(action, repeat);
        }
        request_frame();
    }

    fn request_frame() {
        let callback = Closure::once_into_js(poll_frame);
        call(&window(), "requestAnimationFrame", &[callback]);
    }

    fn start_polling() {
        let start = STATE.with(|state| {
            let mut state = state.borrow_mut();
            if state.polling {
                false
            } else {
                state.polling = true;
                true
            }
        });
        if start {
            request_frame();
        }
    }

    fn listen(target: &Obj, event: &str, handler: impl FnMut(Obj) + 'static) {
        let callback = Closure::wrap(Box::new(handler) as Box<dyn FnMut(Obj)>);
        call(
            target,
            "addEventListener",
            &[JsValue::from_str(event), callback.as_ref().clone()],
        );
        callback.forget();
    }

    pub fn install() {
        let navigator = get(&window(), "navigator");
        let television = is_television_user_agent(&text(&get(&navigator, "userAgent")));
        STATE.with(|state| state.borrow_mut().television = television);
        mark_input(false);

        listen(&window(), "gamepadconnected", |_| start_polling());
        listen(&window(), "pointerdown", |_| mark_input(false));
        listen(&window(), "keydown", move |event| {
            let key = text(&get(&event, "key"));
            let gamepad_last = STATE.with(|state| state.borrow().gamepad_last.get());
            let focused = active_element();
            let modified = truthy(&get(&event, "ctrlKey"))
                || truthy(&get(&event, "metaKey"))
                || truthy(&get(&event, "altKey"));
            if let Some(action) = remote_arrow_action(
                television,
                gamepad_last,
                &key,
                typing_in(&focused),
                modified,
            ) {
                call(&event, "preventDefault", &[]);
                mark_input(true);
                spatial_move(action, truthy(&get(&event, "repeat")), true, false);
                return;
            }
            if television && matches!(key.as_str(), "GoBack" | "BrowserBack" | "XF86Back") {
                call(&event, "preventDefault", &[]);
                mark_input(true);
                back();
                return;
            }
            if television && key == "Enter" && !typing_in(&focused) {
                // Range inputs and area sliders are selected by
                // Enter instead of clicked through.
                let rect = rect_of(&focused);
                let input_type = attribute(&focused, "type");
                if is_remote_activation_target(
                    !is_body(&focused),
                    is_body(&focused),
                    rect.width() > 0.0 && rect.height() > 0.0,
                    matches(&focused, "[role=\"slider\"]"),
                    input_type.as_deref(),
                ) && (matches(&focused, "[role=\"slider\"]")
                    || input_type.as_deref() == Some("range"))
                {
                    call(&event, "preventDefault", &[]);
                    primary();
                    return;
                }
            }
            mark_input(false);
        });

        // A gamepad may already be connected before install.
        let (_, _, connected) = read_gamepads();
        if !connected.is_empty() {
            start_polling();
        }
    }
}

/// Install the controller DOM layer once at startup. A no-op off
/// wasm, where there is no DOM to drive.
pub fn install() {
    #[cfg(target_arch = "wasm32")]
    dom::install();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn television_user_agents_are_recognized() {
        assert!(is_television_user_agent(
            "Mozilla/5.0 (SMART-TV; Linux; Tizen 6.5) AppleWebkit/537.36"
        ));
        assert!(is_television_user_agent(
            "Mozilla/5.0 (Linux; Android TV 12; BRAVIA) Chrome/120"
        ));
        assert!(!is_television_user_agent(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120 Mobile"
        ));
        assert!(!is_television_user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/120"
        ));
    }

    #[test]
    fn only_remote_arrows_move_focus() {
        // TV remote: intercepted.
        assert_eq!(
            remote_arrow_action(true, false, "ArrowDown", false, false),
            Some(GamepadAction::Down)
        );
        // Typing and modified keys keep their meaning.
        assert_eq!(
            remote_arrow_action(true, false, "ArrowDown", true, false),
            None
        );
        assert_eq!(
            remote_arrow_action(true, false, "ArrowDown", false, true),
            None
        );
        // Ordinary keyboard arrows stay native, even after gamepad
        // use; groups and fields see them directly.
        assert_eq!(
            remote_arrow_action(false, true, "ArrowDown", false, false),
            None
        );
        assert_eq!(
            remote_arrow_action(false, false, "ArrowDown", false, false),
            None
        );
        assert_eq!(
            remote_arrow_action(true, false, "Enter", false, false),
            None
        );
    }
}
