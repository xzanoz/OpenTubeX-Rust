//! Video prefetch intent, ported from
//! `src/renderer/helpers/videoPrefetchIntent.js`. The unit tests mirror
//! `tests/unit/video-prefetch-intent.test.mjs`.
//!
//! The DOM listeners and timer become this state machine: the caller
//! resolves the event target to its closest watch link's `href` (the
//! `a[href^="#/watch/"]` selector), feeds pointer and key events, calls
//! [`VideoPrefetchIntent::touch_timer_fired`] after
//! [`TOUCH_PRESS_DELAY_MS`], and prefetches the returned video IDs.

/// A touch that rests this long without moving presses the link, while one
/// that starts a scroll moves sooner. Taps usually release before it.
pub const TOUCH_PRESS_DELAY_MS: u64 = 90;

const TOUCH_MOVE_TOLERANCE_PX: f64 = 10.0;

/// The ID of the video a watch link opens, from its `href`.
pub fn find_watch_link_video_id(href: Option<&str>) -> Option<String> {
    let rest = href?.strip_prefix("#/watch/")?;
    let (id, tail) = rest.split_at_checked(11)?;
    let valid = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let boundary = tail.is_empty() || tail.starts_with(['?', '#', '/']);
    (valid && boundary).then(|| id.to_string())
}

#[derive(Debug, Clone, PartialEq)]
struct Touch {
    pointer_id: i64,
    video_id: String,
    x: f64,
    y: f64,
}

/// Starts loading a video's streams when the viewer presses a link to it, a
/// moment before the click opens it. Unlike hovering, pressing shows the
/// intent to watch it, so YouTube only hears about videos the viewer
/// opens: mouse presses count at once, touches once they rest or lift
/// without scrolling, and keys when Enter activates the link.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct VideoPrefetchIntent {
    touch: Option<Touch>,
}

impl VideoPrefetchIntent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a touch timer is running and must be scheduled or canceled.
    pub fn touch_pending(&self) -> bool {
        self.touch.is_some()
    }

    fn press_touch(&mut self) -> Option<String> {
        self.touch.take().map(|touch| touch.video_id)
    }

    /// `href` is the closest watch link's href for the event target.
    pub fn pointer_down(
        &mut self,
        pointer_type: &str,
        button: i64,
        pointer_id: i64,
        client_x: f64,
        client_y: f64,
        href: Option<&str>,
    ) -> Option<String> {
        self.touch = None;
        let video_id = find_watch_link_video_id(href)?;
        if pointer_type == "mouse" {
            // The primary button opens the video here, the middle one in a
            // new tab.
            return (button == 0 || button == 1).then_some(video_id);
        }
        self.touch = Some(Touch {
            pointer_id,
            video_id,
            x: client_x,
            y: client_y,
        });
        None
    }

    pub fn pointer_move(&mut self, pointer_id: i64, client_x: f64, client_y: f64) {
        if let Some(touch) = &self.touch {
            if touch.pointer_id == pointer_id
                && (client_x - touch.x).hypot(client_y - touch.y) > TOUCH_MOVE_TOLERANCE_PX
            {
                self.touch = None;
            }
        }
    }

    pub fn pointer_up(&mut self, pointer_id: i64) -> Option<String> {
        if self
            .touch
            .as_ref()
            .is_some_and(|touch| touch.pointer_id == pointer_id)
        {
            self.press_touch()
        } else {
            None
        }
    }

    /// `pointercancel` and `scroll`.
    pub fn cancel_touch(&mut self) {
        self.touch = None;
    }

    /// The touch rested for [`TOUCH_PRESS_DELAY_MS`].
    pub fn touch_timer_fired(&mut self) -> Option<String> {
        self.press_touch()
    }

    pub fn key_down(&mut self, key: &str, repeat: bool, href: Option<&str>) -> Option<String> {
        if key != "Enter" || repeat {
            return None;
        }
        find_watch_link_video_id(href)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_HREF: &str = "#/watch/abcdefghijk?playlistId=PL1";
    const CHANNEL_HREF: &str = "#/channel/UC123";

    #[test]
    fn finds_the_video_of_watch_links_only() {
        // A thumbnail inside the link resolves to the link's href.
        assert_eq!(
            find_watch_link_video_id(Some(VIDEO_HREF)).as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(find_watch_link_video_id(Some(CHANNEL_HREF)), None);
        assert_eq!(find_watch_link_video_id(Some("#/watch/short")), None);
        assert_eq!(find_watch_link_video_id(None), None);
    }

    #[test]
    fn a_mouse_press_on_a_video_link_loads_its_streams_at_once() {
        let mut intent = VideoPrefetchIntent::new();
        let mut prefetched = Vec::new();
        for (button, href) in [(0, VIDEO_HREF), (0, CHANNEL_HREF), (2, VIDEO_HREF)] {
            if let Some(id) = intent.pointer_down("mouse", button, 1, 0.0, 0.0, Some(href)) {
                prefetched.push(id);
            }
        }
        assert_eq!(prefetched, ["abcdefghijk"]);
    }

    #[test]
    fn a_touch_loads_them_once_it_rests_or_taps_but_not_when_it_scrolls() {
        let mut intent = VideoPrefetchIntent::new();
        let mut prefetched: Vec<String> = Vec::new();
        let down = |intent: &mut VideoPrefetchIntent| {
            intent.pointer_down("touch", 0, 1, 0.0, 0.0, Some(VIDEO_HREF));
        };

        down(&mut intent);
        intent.pointer_move(1, 0.0, 30.0);
        prefetched.extend(intent.touch_timer_fired());
        prefetched.extend(intent.pointer_up(1));
        assert!(
            prefetched.is_empty(),
            "a scroll that starts on a video must not tell YouTube about it"
        );

        down(&mut intent);
        intent.cancel_touch(); // scroll
        prefetched.extend(intent.touch_timer_fired());
        assert!(prefetched.is_empty());

        down(&mut intent);
        intent.pointer_move(1, 3.0, 0.0);
        prefetched.extend(intent.touch_timer_fired());
        assert_eq!(prefetched, ["abcdefghijk"]);

        down(&mut intent);
        prefetched.extend(intent.pointer_up(1));
        prefetched.extend(intent.touch_timer_fired());
        assert_eq!(prefetched, ["abcdefghijk", "abcdefghijk"]);
    }

    #[test]
    fn enter_on_a_focused_video_link_loads_its_streams() {
        let mut intent = VideoPrefetchIntent::new();
        let mut prefetched = Vec::new();
        prefetched.extend(intent.key_down("Enter", false, Some(VIDEO_HREF)));
        prefetched.extend(intent.key_down("Enter", true, Some(VIDEO_HREF)));
        prefetched.extend(intent.key_down(" ", false, Some(VIDEO_HREF)));
        assert_eq!(prefetched, ["abcdefghijk"]);
    }
}
