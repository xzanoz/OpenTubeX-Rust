//! Port of the burst handling in
//! `src/renderer/composables/useLiveChatList.js` plus `queueLiveComment`,
//! `deliverComments`, `pushComments`, `recordSuperChat` and
//! `releaseReplayComments` in
//! `src/renderer/components/WatchVideoLiveChat/WatchVideoLiveChat.vue`.
//! Tests mirror `tests/unit/live-chat-burst.test.mjs`.
//!
//! Caller boundary: Vue reactivity, the DOM scroller, `requestAnimationFrame`,
//! timers, `performance.now`, overlay scrollbars and the Super Chat expiry
//! timer stay with the caller. The caller passes the current time and whether
//! the chat is rendered/scrollable, runs one animation frame with
//! [`LiveChatBurst::run_frame`], fires the batch timer with
//! [`LiveChatBurst::run_timer`], and performs `scroll_corrections` scrolls to
//! the live edge. Message parsing and removals are the caller's; replay
//! entries arrive already reduced to an offset and a comment.

/// Rows kept at the live edge.
pub const MAX_LIVE_CHAT_ROWS: usize = 150;
/// Rows kept while reading back older messages.
pub const MAX_LIVE_CHAT_READBACK_ROWS: usize = 500;
/// Coalesce busy chat bursts into ~8 DOM updates/sec while keeping quiet
/// chats next-frame instant.
pub const LIVE_CHAT_BATCH_INTERVAL_MS: f64 = 120.0;
/// Pace offscreen read-back updates more gently.
pub const LIVE_CHAT_READBACK_BATCH_INTERVAL_MS: f64 = 500.0;

/// A chat comment, reduced to what burst handling reads. `super_chat_amount`
/// is `Some` for a Super Chat, like the original's `comment.superChat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BurstComment {
    pub id: String,
    pub super_chat_amount: Option<String>,
}

impl BurstComment {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            super_chat_amount: None,
        }
    }

    pub fn super_chat(id: impl Into<String>, amount: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            super_chat_amount: Some(amount.into()),
        }
    }
}

/// A buffered replay comment and the player position it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReplayComment {
    pub offset_ms: i64,
    pub comment: BurstComment,
}

/// The live-chat list machinery: queued messages delivered in paced batches,
/// following the live edge until the user scrolls toward older messages.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveChatBurst {
    /// Messages on screen, oldest first.
    pub comments: Vec<BurstComment>,
    /// Super Chats in the top ticker, newest first.
    pub super_chat_comments: Vec<BurstComment>,
    /// Whether new messages scroll into view.
    pub stay_at_end: bool,
    pub show_scroll_to_bottom: bool,
    /// Scroll-to-end corrections the caller has been asked to perform.
    pub scroll_corrections: usize,
    /// Delay of the armed batch timer, if any.
    pub batch_timer_delay_ms: Option<f64>,
    pending: Vec<BurstComment>,
    flush_frame_pending: bool,
    scroll_sync_pending: bool,
    last_flush_at_ms: f64,
    stopped: bool,
    /// Whether the chat is rendered and the app is visible.
    rendered: bool,
    /// Whether the viewport has anything to scroll.
    scrollable: bool,
    loading: bool,
}

impl Default for LiveChatBurst {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveChatBurst {
    pub fn new() -> Self {
        Self {
            comments: Vec::new(),
            super_chat_comments: Vec::new(),
            stay_at_end: true,
            show_scroll_to_bottom: false,
            scroll_corrections: 0,
            batch_timer_delay_ms: None,
            pending: Vec::new(),
            flush_frame_pending: false,
            scroll_sync_pending: false,
            last_flush_at_ms: 0.0,
            stopped: false,
            rendered: true,
            scrollable: true,
            loading: false,
        }
    }

    /// The caller reports whether the chat element is rendered (and the app
    /// visible) and whether its viewport can scroll at all.
    pub fn set_rendered(&mut self, rendered: bool) {
        self.rendered = rendered;
    }

    pub fn set_scrollable(&mut self, scrollable: bool) {
        self.scrollable = scrollable;
    }

    pub fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
    }

    /// How many rows the list keeps.
    pub fn limit(&self) -> usize {
        if self.stay_at_end {
            MAX_LIVE_CHAT_ROWS
        } else {
            MAX_LIVE_CHAT_READBACK_ROWS
        }
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    fn is_chat_hidden(&self) -> bool {
        !self.rendered
    }

    /// Queues a live comment. A Super Chat enters the ticker immediately so
    /// its presence tracks real time instead of ordinary message batching.
    pub fn queue_live_comment(&mut self, comment: BurstComment, now_ms: f64) {
        self.record_super_chat(&comment);
        self.pending.push(comment);
        // Frames stop while hidden, so drop what the list would drop.
        let cap = self.limit();
        if self.pending.len() > 2 * cap {
            self.pending = self.pending.split_off(self.pending.len() - cap);
        }
        self.schedule_flush(false, now_ms);
    }

    /// Shows every buffered replay message the player has reached by now, in
    /// one batch, so a burst performs one scroll correction after rendering.
    pub fn release_replay_comments(
        &mut self,
        pending: &mut Vec<PendingReplayComment>,
        current_seconds: f64,
    ) {
        let current_offset_ms = current_seconds * 1000.0;
        let mut due_count = 0;
        while due_count < pending.len() && pending[due_count].offset_ms as f64 <= current_offset_ms
        {
            due_count += 1;
        }
        let due: Vec<BurstComment> = pending
            .drain(..due_count)
            .map(|entry| entry.comment)
            .collect();
        self.deliver_comments(due);
    }

    /// Adds parsed messages in a single update, recording their Super Chats.
    pub fn deliver_comments(&mut self, batch: Vec<BurstComment>) {
        if batch.is_empty() {
            return;
        }
        for comment in &batch {
            self.record_super_chat(comment);
        }
        self.push_comments(batch);
    }

    fn record_super_chat(&mut self, comment: &BurstComment) {
        if comment.super_chat_amount.is_some() {
            self.super_chat_comments.insert(0, comment.clone());
        }
    }

    /// Adds messages and bounds chat memory even while reading older ones.
    pub fn push_comments(&mut self, batch: Vec<BurstComment>) {
        let stay_at_end = self.stay_at_end;
        self.comments.extend(batch);
        let limit = self.limit();
        if self.comments.len() > limit {
            let remove_count = self.comments.len() - limit;
            self.comments.drain(..remove_count);
        }
        // Replay batches and live flushes coalesce into one scroll
        // correction per frame, after the caller renders the batch.
        if !self.loading && stay_at_end {
            self.scroll_sync_pending = true;
        }
    }

    /// `immediate` skips the pacing, for returning to the live edge.
    pub fn schedule_flush(&mut self, immediate: bool, now_ms: f64) {
        if self.stopped || self.pending.is_empty() || self.is_chat_hidden() {
            return;
        }
        if immediate && self.batch_timer_delay_ms.is_some() {
            self.batch_timer_delay_ms = None;
        }
        if self.flush_frame_pending || self.batch_timer_delay_ms.is_some() {
            return;
        }
        let interval = if self.stay_at_end {
            LIVE_CHAT_BATCH_INTERVAL_MS
        } else {
            LIVE_CHAT_READBACK_BATCH_INTERVAL_MS
        };
        let remaining = if immediate {
            0.0
        } else {
            interval - (now_ms - self.last_flush_at_ms)
        };
        if remaining <= 0.0 {
            self.flush_frame_pending = true;
        } else {
            self.batch_timer_delay_ms = Some(remaining);
        }
    }

    fn flush(&mut self, now_ms: f64) {
        self.flush_frame_pending = false;
        if self.stopped || self.pending.is_empty() || self.is_chat_hidden() {
            return;
        }
        self.last_flush_at_ms = now_ms;
        let batch = std::mem::take(&mut self.pending);
        self.push_comments(batch);
    }

    /// Runs one animation frame: callbacks queued before the frame run in it,
    /// callbacks they queue wait for the next one, like the browser.
    pub fn run_frame(&mut self, now_ms: f64) {
        let scroll_sync_due = std::mem::take(&mut self.scroll_sync_pending);
        if self.flush_frame_pending {
            self.flush(now_ms);
        }
        if scroll_sync_due && self.stay_at_end && self.rendered {
            self.scroll_corrections += 1;
        }
    }

    /// Fires the batch timer, which queues the flush for the next frame.
    pub fn run_timer(&mut self) {
        if self.batch_timer_delay_ms.take().is_none() {
            return;
        }
        if !self.stopped
            && !self.flush_frame_pending
            && !self.pending.is_empty()
            && !self.is_chat_hidden()
        {
            self.flush_frame_pending = true;
        }
    }

    /// Follows new messages again, showing those that waited and trimming the
    /// read-back window to the live-edge limit when nothing is queued.
    pub fn return_to_live_edge(&mut self, now_ms: f64) {
        let returning = !self.stay_at_end;
        self.stay_at_end = true;
        self.show_scroll_to_bottom = false;
        if !returning {
            return;
        }
        if !self.pending.is_empty() {
            self.schedule_flush(true, now_ms);
        } else if self.comments.len() > MAX_LIVE_CHAT_ROWS {
            let remove_count = self.comments.len() - MAX_LIVE_CHAT_ROWS;
            self.comments.drain(..remove_count);
        }
    }

    fn leave_live_edge(&mut self) {
        if !self.stay_at_end {
            return;
        }
        // Without anything to scroll, the input can't move away from the
        // newest messages.
        if !self.scrollable {
            return;
        }
        self.stay_at_end = false;
        self.show_scroll_to_bottom = true;
    }

    /// Scrolling down can't leave the live edge, and at the edge it moves
    /// nothing, so no scroll event would show the Scroll to Bottom button.
    pub fn handle_wheel(&mut self, delta_y: f64) {
        if delta_y < 0.0 {
            self.leave_live_edge();
        }
    }

    /// Keyboard scrolling does not emit pointer or wheel events.
    pub fn handle_scroll_keydown(&mut self, key: &str, shift_key: bool) {
        if matches!(key, "ArrowUp" | "PageUp" | "Home") || (key == " " && shift_key) {
            self.leave_live_edge();
        }
    }

    /// Drops the queued messages, as when the list is cleared.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.flush_frame_pending = false;
        self.batch_timer_delay_ms = None;
    }

    /// The component unmounted; nothing flushes or scrolls after this.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.clear();
        self.scroll_sync_pending = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replay_pending(count: usize) -> Vec<PendingReplayComment> {
        (0..count)
            .map(|id| PendingReplayComment {
                offset_ms: 1000,
                comment: BurstComment::new(id.to_string()),
            })
            .collect()
    }

    fn ids(comments: &[BurstComment]) -> Vec<&str> {
        comments.iter().map(|comment| comment.id.as_str()).collect()
    }

    #[test]
    fn a_replay_burst_performs_one_scroll_correction_after_rendering() {
        let mut chat = LiveChatBurst::new();
        let mut pending = replay_pending(150);
        chat.release_replay_comments(&mut pending, 1.0);
        chat.run_frame(1000.0);
        assert_eq!(chat.comments.len(), 150);
        assert_eq!(chat.scroll_corrections, 1);
    }

    #[test]
    fn live_bursts_coalesce_on_the_batch_interval_while_quiet_messages_flush_on_the_next_frame() {
        let mut chat = LiveChatBurst::new();
        // First message after idle flushes on the next frame, no delay timer.
        chat.queue_live_comment(BurstComment::new("1"), 1000.0);
        assert_eq!(chat.batch_timer_delay_ms, None);
        chat.run_frame(1000.0);
        assert_eq!(ids(&chat.comments), ["1"]);

        // Messages arriving right after coalesce behind one batch timer.
        chat.queue_live_comment(BurstComment::new("2"), 1020.0);
        chat.queue_live_comment(BurstComment::new("3"), 1020.0);
        chat.queue_live_comment(BurstComment::new("4"), 1020.0);
        assert_eq!(chat.batch_timer_delay_ms, Some(100.0));
        chat.run_frame(1020.0);
        assert_eq!(ids(&chat.comments), ["1"]);

        chat.run_timer();
        chat.run_frame(1120.0);
        assert_eq!(ids(&chat.comments), ["1", "2", "3", "4"]);
    }

    #[test]
    fn queued_super_chats_enter_the_ticker_immediately_without_duplicating_on_flush() {
        let mut chat = LiveChatBurst::new();
        chat.set_rendered(false);
        chat.queue_live_comment(BurstComment::super_chat("sc-1", "$5"), 1000.0);
        chat.run_frame(1000.0);
        assert_eq!(chat.super_chat_comments.len(), 1);
        assert_eq!(chat.comments.len(), 0);

        chat.set_rendered(true);
        chat.schedule_flush(true, 1000.0);
        chat.run_frame(1000.0);
        assert_eq!(chat.super_chat_comments.len(), 1);
        assert_eq!(chat.comments.len(), 1);
    }

    #[test]
    fn queued_following_respects_leaving_the_live_edge() {
        let mut chat = LiveChatBurst::new();
        let mut pending = replay_pending(150);
        chat.release_replay_comments(&mut pending, 1.0);
        chat.stay_at_end = false;
        chat.run_frame(1000.0);
        assert_eq!(chat.scroll_corrections, 0);
    }

    #[test]
    fn later_batches_still_follow_and_retain_the_bounded_history() {
        let mut chat = LiveChatBurst::new();
        let mut pending = replay_pending(300);
        chat.release_replay_comments(&mut pending, 1.0);
        chat.run_frame(1000.0);
        chat.push_comments(vec![BurstComment::new("300")]);
        chat.run_frame(1000.0);
        assert_eq!(chat.comments.len(), 150);
        assert_eq!(chat.comments[0].id, "151");
        assert_eq!(chat.scroll_corrections, 2);
    }

    #[test]
    fn only_input_toward_older_messages_leaves_the_live_edge() {
        let mut chat = LiveChatBurst::new();
        // At the live edge these scroll nothing, so no scroll event would
        // offer Scroll to Bottom.
        chat.handle_wheel(100.0);
        chat.handle_wheel(0.0);
        for key in ["ArrowDown", "PageDown", "End", " "] {
            chat.handle_scroll_keydown(key, false);
        }
        assert!(chat.stay_at_end);
        assert!(!chat.show_scroll_to_bottom);

        chat.handle_scroll_keydown(" ", true);
        assert!(!chat.stay_at_end);
        // It offers the way back even if the input moves nothing.
        assert!(chat.show_scroll_to_bottom);
        chat.return_to_live_edge(1000.0);
        chat.handle_wheel(-100.0);
        assert!(!chat.stay_at_end);
    }
}
