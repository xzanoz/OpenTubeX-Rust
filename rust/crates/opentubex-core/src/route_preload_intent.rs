//! Loading the code of internal link destinations while the pointer rests
//! on a link, keyboard focus stays on it, or a touch presses it, ported
//! from `src/renderer/helpers/routePreloadIntent.js`. The unit tests below
//! mirror `tests/unit/route-preload-intent.test.mjs` (the listener
//! registration itself stays with the caller's DOM code).
//!
//! There is no DOM or timer here: the caller passes the event target's
//! ancestor chain (itself first) and the current time in milliseconds, and
//! preloads each path a method returns. [`RoutePreloadIntent::deadline`]
//! tells the caller when to call [`RoutePreloadIntent::on_timer`]. Only the
//! route component's code is loaded: nothing mounts, fetches, or changes
//! the route before the click. A failed preload stays silent, so the caller
//! ignores preload errors and the click loads and reports the route itself.

/// Deliberate clicks follow a pointer rest of a few hundred milliseconds,
/// while pointers crossing a list stay on each link for less than this.
pub const ROUTE_PRELOAD_INTENT_DELAY_MS: i64 = 80;

/// The events the caller listens for, capture and passive.
pub const LISTENERS: [&str; 6] = [
    "pointermove",
    "pointerout",
    "focusin",
    "focusout",
    "scroll",
    "pointerdown",
];

/// An element of an event target's ancestor chain. `id` tells elements
/// apart the way object identity does in the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub id: u64,
    pub href: Option<String>,
    pub focus_visible: bool,
}

impl Element {
    pub fn new(id: u64, href: Option<&str>) -> Self {
        Self {
            id,
            href: href.map(str::to_string),
            focus_visible: false,
        }
    }
}

/// The original's `target.closest('a[href^="#/"]')`.
pub fn find_internal_link(chain: &[Element]) -> Option<&Element> {
    chain.iter().find(|element| {
        element
            .href
            .as_deref()
            .is_some_and(|href| href.starts_with("#/"))
    })
}

#[derive(Debug, Clone)]
pub struct RoutePreloadIntent {
    intent_link: Option<Element>,
    deadline: Option<i64>,
    delay: i64,
    removed: bool,
}

impl Default for RoutePreloadIntent {
    fn default() -> Self {
        Self::new(ROUTE_PRELOAD_INTENT_DELAY_MS)
    }
}

impl RoutePreloadIntent {
    pub fn new(delay: i64) -> Self {
        Self {
            intent_link: None,
            deadline: None,
            delay,
            removed: false,
        }
    }

    /// When the pending intent timer fires, if any.
    pub fn deadline(&self) -> Option<i64> {
        self.deadline
    }

    fn cancel(&mut self) {
        self.deadline = None;
        self.intent_link = None;
    }

    fn preload_link(link: &Element) -> String {
        link.href.as_deref().unwrap_or_default()[1..].to_string()
    }

    fn start_intent(&mut self, link: Option<&Element>, now: i64) {
        if link.map(|link| link.id) == self.intent_link.as_ref().map(|link| link.id) {
            return;
        }
        self.cancel();
        if let Some(link) = link {
            self.intent_link = Some(link.clone());
            self.deadline = Some(now + self.delay);
        }
    }

    pub fn on_pointer_move(&mut self, pointer_type: &str, chain: &[Element], now: i64) {
        // Touch and stylus taps have no hover phase before their click.
        if self.removed || pointer_type != "mouse" {
            return;
        }
        self.start_intent(find_internal_link(chain), now);
    }

    /// Returns the path to preload at once, for a touch or stylus press.
    pub fn on_pointer_down(&mut self, pointer_type: &str, chain: &[Element]) -> Option<String> {
        if self.removed {
            return None;
        }
        self.cancel();
        // A touch or stylus press is the first sign of a tap. Its click
        // follows within a few frames, too soon for a cold route to load,
        // and a thumbnail morph would then capture its loading placeholder
        // instead of the player. A press that starts a scroll loads code
        // that is only fetched once.
        if pointer_type == "mouse" {
            return None;
        }
        find_internal_link(chain).map(Self::preload_link)
    }

    pub fn on_focus_in(&mut self, chain: &[Element], now: i64) {
        if self.removed {
            return;
        }
        // Pointer clicks also focus links; only keyboard focus shows intent.
        if let Some(link) = find_internal_link(chain).filter(|link| link.focus_visible) {
            self.start_intent(Some(link), now);
        }
    }

    pub fn on_pointer_out(&mut self, related_target_is_null: bool) {
        if !self.removed && related_target_is_null {
            self.cancel();
        }
    }

    pub fn on_focus_out(&mut self, chain: &[Element]) {
        if self.removed {
            return;
        }
        if find_internal_link(chain).map(|link| link.id)
            == self.intent_link.as_ref().map(|link| link.id)
        {
            self.cancel();
        }
    }

    /// Content scrolling beneath a resting pointer is not intent.
    pub fn on_scroll(&mut self) {
        if !self.removed {
            self.cancel();
        }
    }

    /// The intent timer elapsed: preload the rested-on link's path. The
    /// link stays the intent, so resting longer does not load again.
    pub fn on_timer(&mut self, now: i64) -> Option<String> {
        if self.removed || self.deadline.is_none_or(|deadline| now < deadline) {
            return None;
        }
        self.deadline = None;
        self.intent_link.as_ref().map(Self::preload_link)
    }

    /// Removes the listeners.
    pub fn remove(&mut self) {
        self.cancel();
        self.removed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        intent: RoutePreloadIntent,
        now: i64,
        preloaded: Vec<String>,
    }

    impl Setup {
        fn new() -> Self {
            Self {
                intent: RoutePreloadIntent::default(),
                now: 0,
                preloaded: Vec::new(),
            }
        }

        fn pointer_move(&mut self, chain: &[Element]) {
            self.intent.on_pointer_move("mouse", chain, self.now);
        }

        fn wait(&mut self, ms: i64) {
            self.now += ms;
            if let Some(path) = self.intent.on_timer(self.now) {
                self.preloaded.push(path);
            }
        }
    }

    fn video_link() -> Element {
        Element::new(1, Some("#/watch/abc?timestamp=5"))
    }

    fn channel_link() -> Element {
        Element::new(2, Some("#/channel/UC123"))
    }

    #[test]
    fn loads_the_destination_once_the_pointer_rests_on_an_internal_link() {
        let mut setup = Setup::new();
        let title = [Element::new(3, None), video_link()];

        setup.pointer_move(&title);
        setup.wait(ROUTE_PRELOAD_INTENT_DELAY_MS - 1);
        // Moving within the same link keeps the original intent.
        setup.pointer_move(&[video_link()]);
        assert!(setup.preloaded.is_empty());
        setup.wait(1);
        assert_eq!(setup.preloaded, ["/watch/abc?timestamp=5"]);

        setup.pointer_move(&title);
        setup.wait(ROUTE_PRELOAD_INTENT_DELAY_MS);
        assert_eq!(
            setup.preloaded,
            ["/watch/abc?timestamp=5"],
            "resting longer does not load again"
        );
    }

    #[test]
    fn loads_the_destination_of_a_link_that_keeps_keyboard_focus() {
        let mut setup = Setup::new();
        let focused_channel = Element {
            focus_visible: true,
            ..channel_link()
        };
        let focused_playlist = Element {
            focus_visible: true,
            ..Element::new(4, Some("#/playlist/PL1"))
        };

        // Clicking a link also focuses it, without showing focus.
        setup.intent.on_focus_in(&[channel_link()], setup.now);
        setup.wait(ROUTE_PRELOAD_INTENT_DELAY_MS);
        assert!(setup.preloaded.is_empty());

        setup
            .intent
            .on_focus_in(&[focused_channel.clone()], setup.now);
        setup.wait(ROUTE_PRELOAD_INTENT_DELAY_MS / 2);
        setup.intent.on_focus_out(&[focused_channel]);
        setup.intent.on_focus_in(&[focused_playlist], setup.now);
        setup.wait(ROUTE_PRELOAD_INTENT_DELAY_MS);
        assert_eq!(setup.preloaded, ["/playlist/PL1"]);
    }

    #[test]
    fn failed_preloads_stay_silent_and_a_later_intent_tries_again() {
        let mut setup = Setup::new();
        let plain = [Element::new(5, None)];
        // Each preload fails, synchronously or not; the caller ignores the
        // failure either way, so nothing here can observe it.
        let mut attempts = 0;
        let mut preload = |path: &str| {
            attempts += 1;
            let _ = path;
        };

        setup.pointer_move(&[video_link()]);
        setup.now += ROUTE_PRELOAD_INTENT_DELAY_MS;
        if let Some(path) = setup.intent.on_timer(setup.now) {
            preload(&path);
        }
        setup.pointer_move(&plain);
        setup.pointer_move(&[video_link()]);
        setup.now += ROUTE_PRELOAD_INTENT_DELAY_MS;
        if let Some(path) = setup.intent.on_timer(setup.now) {
            preload(&path);
        }
        assert_eq!(attempts, 2);
    }
}
