//! Port of `src/renderer/helpers/queuedPlayback.js`.
//! The JavaScript keeps its request set in module state; here the caller
//! owns one `QueuedPlaybackRequests` for the app and passes the tab ID
//! (`None` where the JavaScript has `null` / `undefined`) and the full
//! route path of the queued item.
//! `tests/unit/watch-queue.test.mjs` exercises this only through the watch
//! queue (a queued route is taken once); the tests below follow the source
//! branches directly.

use std::collections::HashSet;

/// Pending requests for a queued item to start playing when its page loads.
/// The queue starts its next item even where media doesn't start
/// automatically; YouTube videos and other media play on different pages,
/// so the page that opens the item takes the request when it loads.
#[derive(Debug, Default)]
pub struct QueuedPlaybackRequests {
    requests: HashSet<String>,
}

impl QueuedPlaybackRequests {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that the queue opened `full_path`, the route that plays the
    /// queued item, in the given tab.
    pub fn request_queued_playback(&mut self, tab_id: Option<&str>, full_path: &str) {
        self.requests.insert(request_key(tab_id, full_path));
    }

    /// Whether the queue opened this route, once per request.
    pub fn take_queued_playback(&mut self, tab_id: Option<&str>, full_path: &str) -> bool {
        self.requests.remove(&request_key(tab_id, full_path))
    }
}

fn request_key(tab_id: Option<&str>, full_path: &str) -> String {
    format!("{}\n{full_path}", tab_id.unwrap_or("web"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_taken_once() {
        let mut requests = QueuedPlaybackRequests::new();
        assert!(!requests.take_queued_playback(Some("tab"), "/watch/abc"));
        requests.request_queued_playback(Some("tab"), "/watch/abc");
        assert!(requests.take_queued_playback(Some("tab"), "/watch/abc"));
        assert!(!requests.take_queued_playback(Some("tab"), "/watch/abc"));
    }

    #[test]
    fn requests_are_scoped_to_the_tab_and_route() {
        let mut requests = QueuedPlaybackRequests::new();
        requests.request_queued_playback(Some("tab"), "/watch/abc");
        assert!(!requests.take_queued_playback(Some("other"), "/watch/abc"));
        assert!(!requests.take_queued_playback(Some("tab"), "/watch/def"));
        assert!(requests.take_queued_playback(Some("tab"), "/watch/abc"));
    }

    #[test]
    fn no_tab_id_uses_the_web_key_and_repeats_collapse() {
        let mut requests = QueuedPlaybackRequests::new();
        requests.request_queued_playback(None, "/watch/abc");
        requests.request_queued_playback(None, "/watch/abc");
        assert!(requests.take_queued_playback(None, "/watch/abc"));
        assert!(!requests.take_queued_playback(None, "/watch/abc"));
        // An empty tab ID is not nullish, so it keys separately from "web".
        requests.request_queued_playback(Some(""), "/watch/abc");
        assert!(!requests.take_queued_playback(None, "/watch/abc"));
        assert!(requests.take_queued_playback(Some(""), "/watch/abc"));
    }
}
