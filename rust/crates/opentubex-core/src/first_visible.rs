//! First-visible lazy rows, ported from
//! `src/renderer/helpers/firstVisible.js`.
//!
//! Lazily mounted list rows share one observer. Chrome recomputes every
//! observer on each rendered frame, so per-row observers in long playlists,
//! hidden tabs and closed sheets made scrolling and animations expensive.
//!
//! There is no DOM or `IntersectionObserver` here: the caller owns the one
//! real observer, feeds its entries to [`FirstVisible::handle_entries`], and
//! reads [`FirstVisible::is_observing`] / [`FirstVisible::observed_count`]
//! to mirror `observe`/`unobserve`/`disconnect`. Elements are whatever
//! identity the caller uses for a row (the JavaScript `WeakMap` key), and a
//! callback fires at most once, after its row stops being observed.

/// The shared first-visible state for every lazily mounted row.
type CallbackEntry<E> = (E, u64, Box<dyn FnMut()>);

pub struct FirstVisible<E> {
    callbacks: Vec<CallbackEntry<E>>,
    next_callback_id: u64,
    observer_alive: bool,
    observers_created: usize,
}

impl<E: PartialEq> Default for FirstVisible<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: PartialEq> FirstVisible<E> {
    pub fn new() -> Self {
        Self {
            callbacks: Vec::new(),
            next_callback_id: 0,
            observer_alive: false,
            observers_created: 0,
        }
    }

    /// Whether the shared observer exists: it is created by the first row
    /// that waits and released while nothing waits to become visible.
    pub fn is_observing(&self) -> bool {
        self.observer_alive
    }

    /// How many shared observers have been created so far.
    pub fn observers_created(&self) -> usize {
        self.observers_created
    }

    /// How many rows are still waiting to become visible.
    pub fn observed_count(&self) -> usize {
        self.callbacks.len()
    }

    pub fn is_observed(&self, element: &E) -> bool {
        self.callbacks.iter().any(|(row, _, _)| row == element)
    }

    fn stop(&mut self, element: &E) {
        let Some(index) = self.callbacks.iter().position(|(row, _, _)| row == element) else {
            return;
        };
        drop(self.callbacks.remove(index));
        if self.callbacks.is_empty() {
            self.observer_alive = false;
        }
    }

    fn update(&mut self, element: E, callback: Option<Box<dyn FnMut()>>) -> Option<u64> {
        let Some(callback) = callback else {
            self.stop(&element);
            return None;
        };
        if !self.is_observed(&element) && !self.observer_alive {
            self.observer_alive = true;
            self.observers_created += 1;
        }
        self.next_callback_id += 1;
        let id = self.next_callback_id;
        match self
            .callbacks
            .iter_mut()
            .find(|(row, _, _)| *row == element)
        {
            Some((_, stored_id, stored)) => {
                *stored_id = id;
                *stored = callback;
            }
            None => self.callbacks.push((element, id, callback)),
        }
        Some(id)
    }

    /// Calls the function bound to the element now, as if it had become
    /// visible.
    pub fn reveal_first_visible(&mut self, element: &E) {
        let Some(index) = self.callbacks.iter().position(|(row, _, _)| row == element) else {
            return;
        };
        let (_, _, mut callback) = self.callbacks.remove(index);
        if self.callbacks.is_empty() {
            self.observer_alive = false;
        }
        callback();
    }

    /// Calls the function once the element first intersects the viewport.
    /// Returns the stop handle's identity: pass it to
    /// [`FirstVisible::stop_observing`] to stop observing, which only stops
    /// while this callback is still the bound one, as in JavaScript.
    pub fn observe_first_visible(&mut self, element: E, callback: impl FnMut() + 'static) -> u64 {
        self.update(element, Some(Box::new(callback)))
            .expect("a callback was given")
    }

    /// The stop function returned by `observeFirstVisible` in JavaScript.
    pub fn stop_observing(&mut self, element: &E, callback_id: u64) {
        if self
            .callbacks
            .iter()
            .any(|(row, id, _)| row == element && *id == callback_id)
        {
            self.stop(element);
        }
    }

    /// The `v-first-visible` directive's `mounted` hook. Bind `None` to stop
    /// observing.
    pub fn mounted(&mut self, element: E, value: Option<Box<dyn FnMut()>>) {
        self.update(element, value);
    }

    /// The `v-first-visible` directive's `updated` hook. Bind `None` to stop
    /// observing.
    pub fn updated(&mut self, element: E, value: Option<Box<dyn FnMut()>>) {
        self.update(element, value);
    }

    /// The `v-first-visible` directive's `unmounted` hook.
    pub fn unmounted(&mut self, element: &E) {
        self.stop(element);
    }

    /// The shared observer's callback: every intersecting row stops being
    /// observed and then has its function called, once.
    pub fn handle_entries(&mut self, entries: impl IntoIterator<Item = (E, bool)>) {
        for (target, is_intersecting) in entries {
            if is_intersecting {
                self.reveal_first_visible(&target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn lazy_rows_share_one_observer_and_stop_observing_after_their_first_intersection() {
        let shown = Rc::new(RefCell::new(Vec::new()));
        let mut first_visible = FirstVisible::new();
        for index in 0..500 {
            let shown = Rc::clone(&shown);
            first_visible.mounted(
                index,
                Some(Box::new(move || shown.borrow_mut().push(index))),
            );
        }

        assert_eq!(first_visible.observers_created(), 1);
        assert_eq!(first_visible.observed_count(), 500);

        first_visible.handle_entries([(0, true), (1, false)]);
        first_visible.handle_entries([(0, true)]);
        assert_eq!(*shown.borrow(), [0]);
        assert!(!first_visible.is_observed(&0));
        assert!(first_visible.is_observed(&1));

        first_visible.updated(1, None);
        first_visible.unmounted(&2);
        assert_eq!(first_visible.observed_count(), 497);
    }

    #[test]
    fn the_observer_is_released_while_nothing_waits_and_recreated_after() {
        let mut first_visible = FirstVisible::new();
        first_visible.mounted(1, Some(Box::new(|| {})));
        assert!(first_visible.is_observing());
        first_visible.unmounted(&1);
        assert!(!first_visible.is_observing());

        // Unmounting a row that never waited changes nothing.
        first_visible.unmounted(&1);
        assert_eq!(first_visible.observers_created(), 1);

        first_visible.mounted(2, Some(Box::new(|| {})));
        assert!(first_visible.is_observing());
        assert_eq!(first_visible.observers_created(), 2);
    }

    #[test]
    fn rebinding_replaces_the_callback_without_observing_twice() {
        let shown = Rc::new(RefCell::new(Vec::new()));
        let mut first_visible = FirstVisible::new();
        let first = Rc::clone(&shown);
        let stale = first_visible.observe_first_visible(1, move || first.borrow_mut().push("old"));
        let second = Rc::clone(&shown);
        first_visible.updated(1, Some(Box::new(move || second.borrow_mut().push("new"))));
        assert_eq!(first_visible.observed_count(), 1);

        // The first stop handle no longer owns the row.
        first_visible.stop_observing(&1, stale);
        assert!(first_visible.is_observed(&1));

        first_visible.reveal_first_visible(&1);
        assert_eq!(*shown.borrow(), ["new"]);
        assert!(!first_visible.is_observing());
    }
}
