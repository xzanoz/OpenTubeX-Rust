//! Port of `src/renderer/helpers/androidSubscriptionRefreshStart.js`.
//!
//! Caller boundary: the caller supplies the refresh id and the start
//! value (the original's native-work handle); this owns only the one
//! slot that may be waiting for or using native work. A start factory is
//! only called after the controller has reserved the slot.

/// Owns the one renderer refresh start that may be active at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubscriptionRefreshStartController<Id, Start> {
    active: Option<(Id, Option<Start>)>,
}

impl<Id: PartialEq, Start> SubscriptionRefreshStartController<Id, Start> {
    pub fn new() -> Self {
        SubscriptionRefreshStartController { active: None }
    }

    /// Reserves the slot for `refresh_id` and creates its start, unless a
    /// start is already active, in which case the factory is not called
    /// and `Ok(None)` mirrors the original's `null`. A factory error
    /// releases the slot again and propagates.
    pub fn begin<E>(
        &mut self,
        refresh_id: Id,
        create_start: impl FnOnce() -> Result<Start, E>,
    ) -> Result<Option<&Start>, E> {
        if self.active.is_some() {
            return Ok(None);
        }
        self.active = Some((refresh_id, None));
        match create_start() {
            Ok(start) => {
                let slot = self.active.as_mut().expect("slot reserved above");
                slot.1 = Some(start);
                Ok(slot.1.as_ref())
            }
            Err(error) => {
                self.active = None;
                Err(error)
            }
        }
    }

    /// The active start, but only for the refresh that owns it.
    pub fn current(&self, refresh_id: &Id) -> Option<&Start> {
        match &self.active {
            Some((id, start)) if id == refresh_id => start.as_ref(),
            _ => None,
        }
    }

    /// Whether `start` is still the active start of `refresh_id`.
    pub fn is_current(&self, refresh_id: &Id, start: &Start) -> bool
    where
        Start: PartialEq,
    {
        self.current(refresh_id) == Some(start)
    }

    /// Releases the slot when `refresh_id` owns it, returning its start;
    /// a foreign or absent refresh leaves the slot untouched.
    pub fn finish(&mut self, refresh_id: &Id) -> Option<Start> {
        match &self.active {
            Some((id, _)) if id == refresh_id => self.active.take().and_then(|(_, start)| start),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_start_is_active_and_the_factory_runs_once() {
        let mut controller = SubscriptionRefreshStartController::new();
        let mut calls = 0;
        let start = controller
            .begin(1, || {
                calls += 1;
                Ok::<_, ()>("start")
            })
            .unwrap();
        assert_eq!(start, Some(&"start"));

        let refused = controller
            .begin(2, || {
                calls += 1;
                Ok::<_, ()>("other")
            })
            .unwrap();
        assert_eq!(refused, None);
        assert_eq!(calls, 1);
    }

    #[test]
    fn current_and_is_current_only_match_the_owning_refresh() {
        let mut controller = SubscriptionRefreshStartController::new();
        controller.begin(1, || Ok::<_, ()>(10)).unwrap();
        assert_eq!(controller.current(&1), Some(&10));
        assert_eq!(controller.current(&2), None);
        assert!(controller.is_current(&1, &10));
        assert!(!controller.is_current(&1, &11));
        assert!(!controller.is_current(&2, &10));
    }

    #[test]
    fn a_failing_factory_releases_the_slot() {
        let mut controller = SubscriptionRefreshStartController::new();
        let failed = controller.begin(1, || Err::<i32, _>("boom"));
        assert_eq!(failed, Err("boom"));
        assert_eq!(controller.current(&1), None);
        // The next refresh can reserve the slot again.
        assert_eq!(controller.begin(2, || Ok::<_, ()>(20)).unwrap(), Some(&20));
    }

    #[test]
    fn finish_only_releases_the_owning_refresh() {
        let mut controller = SubscriptionRefreshStartController::new();
        assert_eq!(controller.finish(&1), None);
        controller.begin(1, || Ok::<_, ()>(10)).unwrap();
        assert_eq!(controller.finish(&2), None);
        assert_eq!(controller.current(&1), Some(&10));
        assert_eq!(controller.finish(&1), Some(10));
        assert_eq!(controller.finish(&1), None);
        // After finishing, a new start may begin.
        assert_eq!(controller.begin(3, || Ok::<_, ()>(30)).unwrap(), Some(&30));
    }
}
