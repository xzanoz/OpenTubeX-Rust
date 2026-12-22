//! Port of `src/main/tabs/TabRendererBridge.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source class.
//!
//! The caller owns the window: it reports navigations, destruction,
//! and whether the renderer is destroyed, and sends the messages
//! [`TabRendererBridge::send`] and [`TabRendererBridge::mark_ready`]
//! hand back over IPC. The payload type is the message arguments.

/// The most messages held while the renderer bootstraps; older ones
/// drop off the front past this.
pub const MAX_QUEUED_MESSAGES: usize = 100;

/// The channel whose queued snapshots supersede older ones
/// (`IpcChannels.TABS_STATE_UPDATED` in `src/constants.js`). Commands
/// and deep-link messages keep their ordering instead.
pub const COALESCED_CHANNEL: &str = "tabs-state-updated";

/// One main-to-renderer tab message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedMessage<A> {
    pub channel: String,
    pub args: A,
}

/// Queues tab messages until the renderer's tab runtime is ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRendererBridge<A> {
    ready: bool,
    queue: Vec<QueuedMessage<A>>,
}

impl<A> Default for TabRendererBridge<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A> TabRendererBridge<A> {
    pub fn new() -> Self {
        TabRendererBridge {
            ready: false,
            queue: Vec::new(),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn queued_len(&self) -> usize {
        self.queue.len()
    }

    /// A navigation starting in the renderer. A main-frame navigation
    /// to another OpenTubeX document replaces the renderer, so it
    /// must bootstrap again; in-place and subframe navigations, and
    /// navigations elsewhere (blocked by the tab manager, keeping the
    /// current renderer), change nothing. Queued messages stay.
    pub fn on_navigation(
        &mut self,
        is_main_frame: bool,
        is_in_place: bool,
        is_opentubex_url: bool,
    ) {
        if is_main_frame && !is_in_place && is_opentubex_url {
            self.ready = false;
        }
    }

    /// The renderer was destroyed: nothing is ready and the queue is
    /// dropped.
    pub fn on_destroyed(&mut self) {
        self.ready = false;
        self.queue.clear();
    }

    /// The tab runtime finished bootstrapping: flush the queue in
    /// order. Already ready, or a destroyed renderer, flushes
    /// nothing and keeps the queue as it is.
    pub fn mark_ready(&mut self, renderer_destroyed: bool) -> Vec<QueuedMessage<A>> {
        if self.ready || renderer_destroyed {
            return Vec::new();
        }
        self.ready = true;
        std::mem::take(&mut self.queue)
    }

    /// Sends a message, returning it for the caller to deliver now,
    /// or queues it until the renderer is ready. A destroyed renderer
    /// drops it.
    pub fn send(
        &mut self,
        channel: impl Into<String>,
        args: A,
        renderer_destroyed: bool,
    ) -> Option<QueuedMessage<A>> {
        if renderer_destroyed {
            return None;
        }
        let message = QueuedMessage {
            channel: channel.into(),
            args,
        };
        if self.ready {
            return Some(message);
        }
        if message.channel == COALESCED_CHANNEL {
            if let Some(index) = self
                .queue
                .iter()
                .position(|queued| queued.channel == message.channel)
            {
                self.queue.remove(index);
            }
        }
        self.queue.push(message);
        if self.queue.len() > MAX_QUEUED_MESSAGES {
            self.queue.remove(0);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(messages: &[QueuedMessage<i32>]) -> Vec<(&str, i32)> {
        messages
            .iter()
            .map(|message| (message.channel.as_str(), message.args))
            .collect()
    }

    #[test]
    fn messages_queue_until_ready_then_flush_in_order() {
        let mut bridge = TabRendererBridge::new();
        assert_eq!(bridge.send("open-tab", 1, false), None);
        assert_eq!(bridge.send("close-tab", 2, false), None);
        assert_eq!(bridge.queued_len(), 2);
        assert_eq!(
            channels(&bridge.mark_ready(false)),
            [("open-tab", 1), ("close-tab", 2)]
        );
        assert!(bridge.is_ready());
        assert_eq!(bridge.queued_len(), 0);
        // Once ready, messages go straight through and a second
        // mark-ready flushes nothing.
        assert_eq!(bridge.send("open-tab", 3, false).map(|m| m.args), Some(3));
        assert!(bridge.mark_ready(false).is_empty());
    }

    #[test]
    fn state_snapshots_coalesce_but_commands_do_not() {
        let mut bridge = TabRendererBridge::new();
        bridge.send(COALESCED_CHANNEL, 1, false);
        bridge.send("open-tab", 2, false);
        bridge.send("open-tab", 3, false);
        bridge.send(COALESCED_CHANNEL, 4, false);
        // The newer snapshot replaces the older and takes its place
        // at the end; both commands stay.
        assert_eq!(
            channels(&bridge.mark_ready(false)),
            [("open-tab", 2), ("open-tab", 3), (COALESCED_CHANNEL, 4)]
        );
    }

    #[test]
    fn the_queue_drops_the_oldest_past_the_cap() {
        let mut bridge = TabRendererBridge::new();
        for index in 0..MAX_QUEUED_MESSAGES + 5 {
            bridge.send("open-tab", index as i32, false);
        }
        assert_eq!(bridge.queued_len(), MAX_QUEUED_MESSAGES);
        let flushed = bridge.mark_ready(false);
        assert_eq!(flushed.first().map(|m| m.args), Some(5));
        assert_eq!(
            flushed.last().map(|m| m.args),
            Some(MAX_QUEUED_MESSAGES as i32 + 4)
        );
    }

    #[test]
    fn a_destroyed_renderer_drops_sends_and_blocks_ready() {
        let mut bridge = TabRendererBridge::new();
        bridge.send("open-tab", 1, false);
        assert_eq!(bridge.send("open-tab", 2, true), None);
        assert!(bridge.mark_ready(true).is_empty());
        assert!(!bridge.is_ready());
        // The queued message survives until the renderer is usable.
        assert_eq!(channels(&bridge.mark_ready(false)), [("open-tab", 1)]);
    }

    #[test]
    fn destruction_clears_the_queue() {
        let mut bridge = TabRendererBridge::new();
        bridge.send("open-tab", 1, false);
        bridge.mark_ready(false);
        bridge.on_destroyed();
        assert!(!bridge.is_ready());
        assert_eq!(bridge.send("open-tab", 2, false), None);
        bridge.on_destroyed();
        assert_eq!(bridge.queued_len(), 0);
        assert!(bridge.mark_ready(false).is_empty());
    }

    #[test]
    fn only_a_main_frame_opentubex_navigation_unreadies() {
        let mut bridge = TabRendererBridge::new();
        bridge.mark_ready(false);
        for (main_frame, in_place, opentubex) in [
            (true, true, true),
            (false, false, true),
            (true, false, false),
        ] {
            bridge.on_navigation(main_frame, in_place, opentubex);
            assert!(bridge.is_ready());
        }
        bridge.on_navigation(true, false, true);
        assert!(!bridge.is_ready());
        // Messages queue again for the new renderer.
        assert_eq!(bridge.send("open-tab", 1, false), None);
        assert_eq!(channels(&bridge.mark_ready(false)), [("open-tab", 1)]);
    }
}
