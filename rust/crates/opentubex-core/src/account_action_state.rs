//! Account action state, ported from
//! `src/renderer/helpers/accountActionState.js`.
//!
//! Caller boundary: sending a change to YouTube, showing the failure toast,
//! and the `onSent`/`onFailed` callbacks stay with the caller. JavaScript
//! chains each key's changes on a promise; here the caller drains one change
//! at a time per key with `take_next`, sends it unless the confirmed value
//! already equals it, and reports the outcome with `complete`, which returns
//! whether the change was sent or failed (and whether it was the last one
//! waiting, for `onFailed`). Values are `Option<T>`, with `None` for the
//! JavaScript `null` of no value. No JavaScript unit test covers this file
//! directly, so the tests below follow the branches of the source.

use std::collections::VecDeque;

/// One queued change, as handed to the caller to send.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangeJob<T> {
    /// The value the change sets, `None` for none.
    pub value: Option<T>,
    /// The value YouTube last confirmed, which the send changes from. An
    /// earlier change in the queue can fail, so this is read when the job
    /// is taken, not when it was queued.
    pub confirmed: Option<T>,
}

/// How a taken change ended, for the caller's callbacks and toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeOutcome {
    /// The change went out (or needed no send); call `onSent`.
    Sent,
    /// The change failed; show the failure toast for `error` and call
    /// `onFailed(last)`.
    Failed { error: String, last: bool },
}

struct Queue<T> {
    /// Changes waiting behind the one being sent, in the order made.
    waiting: VecDeque<Option<T>>,
    /// The change being sent, if any.
    in_flight: Option<Option<T>>,
    /// The value YouTube last confirmed.
    confirmed: Option<T>,
    hide_confirmed: bool,
}

impl<T> Queue<T> {
    fn pending(&self) -> usize {
        self.waiting.len() + usize::from(self.in_flight.is_some())
    }
}

/// What the account did with something here, like rating a comment or voting
/// in a poll. Content loads without the account, so what it did elsewhere is
/// unknown and only what it does here shows.
type KnownValue<T> = Box<dyn Fn(&str) -> Option<T>>;

pub struct AccountActionState<T> {
    /// Shown values by key, in insertion order like a JavaScript `Map`.
    values: Vec<(String, Option<T>)>,
    queues: Vec<(String, Queue<T>)>,
    /// The value known from before, for keys not changed here.
    get_known: KnownValue<T>,
}

impl<T: Clone + PartialEq> AccountActionState<T> {
    pub fn new(get_known: impl Fn(&str) -> Option<T> + 'static) -> Self {
        AccountActionState {
            values: Vec::new(),
            queues: Vec::new(),
            get_known: Box::new(get_known),
        }
    }

    fn shown(&self, key: &str) -> Option<&Option<T>> {
        self.values
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    fn set_shown(&mut self, key: &str, value: Option<T>) {
        if let Some(entry) = self.values.iter_mut().find(|(name, _)| name == key) {
            entry.1 = value;
        } else {
            self.values.push((key.to_string(), value));
        }
    }

    fn queue(&self, key: &str) -> Option<&Queue<T>> {
        self.queues
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, queue)| queue)
    }

    fn queue_mut(&mut self, key: &str) -> Option<&mut Queue<T>> {
        self.queues
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, queue)| queue)
    }

    pub fn get(&self, key: &str) -> Option<T> {
        match self.shown(key) {
            Some(value) => value.clone(),
            None => (self.get_known)(key),
        }
    }

    /// The value YouTube last confirmed, which changes still going out lack.
    pub fn confirmed(&self, key: &str) -> Option<T> {
        match self.queue(key) {
            Some(queue) => queue.confirmed.clone(),
            None => self.get(key),
        }
    }

    /// Whether a change of the key is still going out.
    pub fn is_pending(&self, key: &str) -> bool {
        self.queue(key).is_some()
    }

    /// Shows the known value again after it changed elsewhere. Changes still
    /// going out continue from it, and a failed one returns to it.
    pub fn forget(&mut self, key: &str) {
        if self.queue(key).is_some() {
            let known = (self.get_known)(key);
            if let Some(queue) = self.queue_mut(key) {
                queue.confirmed = known;
            }
        } else {
            self.values.retain(|(name, _)| name != key);
        }
    }

    /// Shows the known value once the changes of a key went out, rather than
    /// the value YouTube confirmed, which later changes still go out from.
    pub fn hide_confirmed(&mut self, key: &str) {
        if let Some(queue) = self.queue_mut(key) {
            queue.hide_confirmed = true;
        } else {
            self.values.retain(|(name, _)| name != key);
        }
    }

    /// Like `forget`, for every key. Queued keys return to no value rather
    /// than their known value, as in the original.
    pub fn forget_all(&mut self) {
        for (_, queue) in &mut self.queues {
            queue.confirmed = None;
        }
        let queued: Vec<String> = self.queues.iter().map(|(name, _)| name.clone()).collect();
        self.values.retain(|(name, _)| queued.contains(name));
    }

    /// Queues a change of `key` to `value` (`None` for none) and shows it
    /// at once. Changes of a key go out one at a time, in the order they
    /// were made; the value YouTube has is what a failed change returns to.
    pub fn change(&mut self, key: &str, value: Option<T>) {
        if self.queue(key).is_none() {
            let confirmed = self.get(key);
            self.queues.push((
                key.to_string(),
                Queue {
                    waiting: VecDeque::new(),
                    in_flight: None,
                    confirmed,
                    hide_confirmed: false,
                },
            ));
        }
        self.set_shown(key, value.clone());
        if let Some(queue) = self.queue_mut(key) {
            queue.waiting.push_back(value);
        }
    }

    /// The next change of `key` to send, or `None` when none waits or one is
    /// already being sent. The caller sends it from `confirmed` to `value`,
    /// skipping the send when they are already equal, then calls `complete`.
    pub fn take_next(&mut self, key: &str) -> Option<ChangeJob<T>> {
        let queue = self.queue_mut(key)?;
        if queue.in_flight.is_some() {
            return None;
        }
        let value = queue.waiting.pop_front()?;
        queue.in_flight = Some(value.clone());
        Some(ChangeJob {
            value,
            confirmed: queue.confirmed.clone(),
        })
    }

    /// Reports how the taken change of `key` ended: `Ok(())` when it went
    /// out, `Err(error)` with the failure's message when it did not. Once
    /// every change went out, the shown value becomes the one YouTube has,
    /// unless it is known anyway or `hide_confirmed` asked for the known
    /// value, which need no entry so they don't pile up.
    pub fn complete(&mut self, key: &str, result: Result<(), String>) -> Option<ChangeOutcome> {
        let (outcome, finished, hide_confirmed, confirmed) = {
            let queue = self.queue_mut(key)?;
            let value = queue.in_flight.take()?;
            let outcome = match result {
                Ok(()) => {
                    queue.confirmed = value;
                    ChangeOutcome::Sent
                }
                Err(error) => ChangeOutcome::Failed {
                    error,
                    // No later change of the key waits to go out.
                    last: queue.pending() == 0,
                },
            };
            (
                outcome,
                queue.pending() == 0,
                queue.hide_confirmed,
                queue.confirmed.clone(),
            )
        };
        if finished {
            self.queues.retain(|(name, _)| name != key);
            if hide_confirmed || confirmed == (self.get_known)(key) {
                self.values.retain(|(name, _)| name != key);
            } else {
                self.set_shown(key, confirmed);
            }
        }
        Some(outcome)
    }
}

/// The public count shown when the account last changed its vote or like
/// here, and whether it includes the account's earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownCount {
    pub count: Option<i64>,
    pub includes_own: bool,
}

/// The count a change is made with. Counts load without the account, so one
/// loaded before any change here lacks it, and one loaded after an earlier
/// change includes that. `had_own` is whether YouTube had the account's
/// vote or like before the change, as last confirmed.
pub fn get_change_count(
    known: Option<ShownCount>,
    count: Option<i64>,
    had_own: bool,
) -> ShownCount {
    ShownCount {
        count,
        includes_own: match known {
            Some(known) if known.count == count => known.includes_own,
            Some(_) => had_own,
            None => false,
        },
    }
}

/// The count shown with the account's vote or like made here. A count loaded
/// since the last change includes it already. `has_own` is whether the
/// account has its vote or like.
pub fn count_with_own(known: Option<ShownCount>, count: Option<i64>, has_own: bool) -> Option<i64> {
    let (Some(count), Some(known)) = (count, known) else {
        return count;
    };
    if known.count != Some(count) {
        return Some(count);
    }
    Some((count + i64::from(has_own) - i64::from(known.includes_own)).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AccountActionState<&'static str> {
        AccountActionState::new(|key| match key {
            "known" => Some("before"),
            _ => None,
        })
    }

    #[test]
    fn changes_go_out_in_order_from_the_confirmed_value() {
        let mut state = state();
        assert_eq!(state.get("known"), Some("before"));
        state.change("known", Some("liked"));
        state.change("known", None);
        // The latest value shows at once, both changes are pending.
        assert_eq!(state.get("known"), None);
        assert!(state.is_pending("known"));
        assert_eq!(state.confirmed("known"), Some("before"));

        let job = state.take_next("known").unwrap();
        assert_eq!(
            job,
            ChangeJob {
                value: Some("liked"),
                confirmed: Some("before")
            }
        );
        // One at a time: the second waits for the first to complete.
        assert_eq!(state.take_next("known"), None);
        assert_eq!(state.complete("known", Ok(())), Some(ChangeOutcome::Sent));
        assert_eq!(state.confirmed("known"), Some("liked"));

        let job = state.take_next("known").unwrap();
        assert_eq!(job.confirmed, Some("liked"));
        assert_eq!(state.complete("known", Ok(())), Some(ChangeOutcome::Sent));
        assert!(!state.is_pending("known"));
        // Confirmed differs from the known value, so it stays shown.
        assert_eq!(state.get("known"), None);
    }

    #[test]
    fn a_failed_change_returns_to_the_confirmed_value() {
        let mut state = state();
        state.change("known", Some("liked"));
        state.change("known", Some("disliked"));
        let _ = state.take_next("known").unwrap();
        // Not the last change: a later one still waits.
        assert_eq!(
            state.complete("known", Err("boom".to_string())),
            Some(ChangeOutcome::Failed {
                error: "boom".to_string(),
                last: false
            })
        );
        // The next change goes out from what YouTube still has.
        let job = state.take_next("known").unwrap();
        assert_eq!(job.confirmed, Some("before"));
        assert_eq!(
            state.complete("known", Err("boom".to_string())),
            Some(ChangeOutcome::Failed {
                error: "boom".to_string(),
                last: true
            })
        );
        // Both failed: the confirmed value is the known one, so no entry.
        assert_eq!(state.get("known"), Some("before"));
        assert!(!state.is_pending("known"));
    }

    #[test]
    fn forget_and_hide_confirmed_show_the_known_value() {
        let mut state = state();
        state.change("known", Some("liked"));
        state.forget("known");
        // Still going out, now from the known value.
        assert_eq!(state.confirmed("known"), Some("before"));
        let _ = state.take_next("known").unwrap();
        assert_eq!(state.complete("known", Ok(())), Some(ChangeOutcome::Sent));
        assert_eq!(state.get("known"), Some("liked"));
        // Not pending: forgetting drops the shown value.
        state.forget("known");
        assert_eq!(state.get("known"), Some("before"));

        state.change("known", Some("liked"));
        state.hide_confirmed("known");
        let _ = state.take_next("known").unwrap();
        assert_eq!(state.complete("known", Ok(())), Some(ChangeOutcome::Sent));
        // Sent, but the known value shows instead of the confirmed one.
        assert_eq!(state.get("known"), Some("before"));

        state.change("other", Some("x"));
        state.hide_confirmed("other");
        let _ = state.take_next("other").unwrap();
        let _ = state.complete("other", Ok(()));
        assert_eq!(state.get("other"), None);
        // Not pending: hiding drops the shown value too.
        state.change("other", Some("y"));
        let _ = state.take_next("other").unwrap();
        let _ = state.complete("other", Ok(()));
        assert_eq!(state.get("other"), Some("y"));
        state.hide_confirmed("other");
        assert_eq!(state.get("other"), None);
    }

    #[test]
    fn forget_all_resets_queues_to_none_and_drops_unqueued_values() {
        let mut state = state();
        state.change("known", Some("liked"));
        state.change("other", Some("x"));
        let _ = state.take_next("other").unwrap();
        let _ = state.complete("other", Ok(()));
        state.forget_all();
        assert_eq!(state.confirmed("known"), None);
        assert_eq!(state.get("other"), None);
        let job = state.take_next("known").unwrap();
        assert_eq!(job.confirmed, None);
    }

    #[test]
    fn completing_without_a_taken_change_does_nothing() {
        let mut state = state();
        assert_eq!(state.complete("known", Ok(())), None);
        state.change("known", Some("liked"));
        assert_eq!(state.complete("known", Ok(())), None);
        assert!(state.is_pending("known"));
    }

    #[test]
    fn change_counts_track_whether_the_own_vote_is_included() {
        let known = ShownCount {
            count: Some(10),
            includes_own: true,
        };
        // Same count as known: its includes-own carries over.
        assert_eq!(
            get_change_count(Some(known), Some(10), false),
            ShownCount {
                count: Some(10),
                includes_own: true
            }
        );
        // A freshly loaded count: had-own decides.
        assert!(get_change_count(Some(known), Some(11), true).includes_own);
        assert!(!get_change_count(Some(known), Some(11), false).includes_own);
        // Nothing known: the count lacks the account's vote.
        assert!(!get_change_count(None, Some(10), true).includes_own);
        assert_eq!(get_change_count(None, None, true).count, None);
    }

    #[test]
    fn counts_shown_with_the_own_vote_adjust_once() {
        let known = ShownCount {
            count: Some(10),
            includes_own: false,
        };
        assert_eq!(count_with_own(Some(known), Some(10), true), Some(11));
        assert_eq!(count_with_own(Some(known), Some(10), false), Some(10));
        let included = ShownCount {
            includes_own: true,
            ..known
        };
        assert_eq!(count_with_own(Some(included), Some(10), true), Some(10));
        assert_eq!(count_with_own(Some(included), Some(10), false), Some(9));
        // A different or missing count, or nothing known, passes through.
        assert_eq!(count_with_own(Some(known), Some(12), true), Some(12));
        assert_eq!(count_with_own(Some(known), None, true), None);
        assert_eq!(count_with_own(None, Some(10), true), Some(10));
        // Never below zero.
        let zero = ShownCount {
            count: Some(0),
            includes_own: true,
        };
        assert_eq!(count_with_own(Some(zero), Some(0), false), Some(0));
    }
}
