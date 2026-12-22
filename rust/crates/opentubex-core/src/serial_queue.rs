//! Serial queue, ported from `src/serialQueue.js`: operations run one at
//! a time, in the order they were added, and a failed operation rejects
//! only its own promise without stopping later ones. There is no
//! JavaScript unit test for this module (it is only used inside other
//! tests), so the tests below cover the source branches.
//!
//! The caller owns the operations and their promises. It enqueues each
//! operation here, starts the one this queue says may start, and reports
//! how it settled; a failure is handed back as `report_error`, standing
//! in for the `onError` callback, and the next operation may start
//! either way, as the JavaScript chains it onto the caught promise.

use std::collections::VecDeque;

/// What finishing an operation allows next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerialQueueAdvance {
    /// The waiting operation that may start now, if any.
    pub start_next: Option<u64>,
    /// The finished operation failed, so the caller reports it to its
    /// error handler. Later operations run regardless.
    pub report_error: bool,
}

/// Operations waiting their turn. Tickets are handed out in enqueue
/// order and identify an operation to [`SerialQueue::finish`].
#[derive(Debug, Clone, Default)]
pub struct SerialQueue {
    next_ticket: u64,
    running: Option<u64>,
    waiting: VecDeque<u64>,
}

impl SerialQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an operation. Returns its ticket and whether it may start at
    /// once (nothing is running); otherwise it waits behind the others.
    pub fn enqueue(&mut self) -> (u64, bool) {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        if self.running.is_none() {
            self.running = Some(ticket);
            (ticket, true)
        } else {
            self.waiting.push_back(ticket);
            (ticket, false)
        }
    }

    /// The running operation settled. `failed` is its rejection, which
    /// the caller reports without stopping the queue. Finishing a
    /// ticket that is not running (which the JavaScript cannot do, as
    /// each promise settles once) changes nothing and returns `None`.
    pub fn finish(&mut self, ticket: u64, failed: bool) -> Option<SerialQueueAdvance> {
        if self.running != Some(ticket) {
            return None;
        }
        self.running = self.waiting.pop_front();
        Some(SerialQueueAdvance {
            start_next: self.running,
            report_error: failed,
        })
    }

    /// Nothing is running or waiting.
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    /// How many operations are waiting behind the running one.
    pub fn waiting_len(&self) -> usize {
        self.waiting.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_operation_starts_at_once_the_rest_wait_in_order() {
        let mut queue = SerialQueue::new();
        assert!(queue.is_idle());
        assert_eq!(queue.enqueue(), (0, true));
        assert_eq!(queue.enqueue(), (1, false));
        assert_eq!(queue.enqueue(), (2, false));
        assert_eq!(queue.waiting_len(), 2);
        assert_eq!(
            queue.finish(0, false),
            Some(SerialQueueAdvance {
                start_next: Some(1),
                report_error: false
            })
        );
        assert_eq!(
            queue.finish(1, false),
            Some(SerialQueueAdvance {
                start_next: Some(2),
                report_error: false
            })
        );
        assert_eq!(
            queue.finish(2, false),
            Some(SerialQueueAdvance {
                start_next: None,
                report_error: false
            })
        );
        assert!(queue.is_idle());
    }

    #[test]
    fn a_failure_is_reported_and_does_not_stop_later_operations() {
        let mut queue = SerialQueue::new();
        let (first, _) = queue.enqueue();
        let (second, _) = queue.enqueue();
        assert_eq!(
            queue.finish(first, true),
            Some(SerialQueueAdvance {
                start_next: Some(second),
                report_error: true
            })
        );
        assert_eq!(
            queue.finish(second, true),
            Some(SerialQueueAdvance {
                start_next: None,
                report_error: true
            })
        );
    }

    #[test]
    fn an_idle_queue_starts_the_next_operation_at_once() {
        let mut queue = SerialQueue::new();
        let (first, _) = queue.enqueue();
        queue.finish(first, false);
        assert_eq!(queue.enqueue(), (1, true));
    }

    #[test]
    fn finishing_a_ticket_that_is_not_running_changes_nothing() {
        let mut queue = SerialQueue::new();
        let (first, _) = queue.enqueue();
        let (second, _) = queue.enqueue();
        assert_eq!(queue.finish(second, false), None);
        assert_eq!(queue.finish(99, true), None);
        assert_eq!(queue.waiting_len(), 1);
        assert_eq!(
            queue.finish(first, false),
            Some(SerialQueueAdvance {
                start_next: Some(second),
                report_error: false
            })
        );
    }
}
