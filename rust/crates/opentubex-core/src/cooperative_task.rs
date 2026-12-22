//! Cooperative CPU work, ported from
//! `src/renderer/helpers/cooperativeTask.js`.
//!
//! A generator's steps are a closure here: each call runs one step and
//! reports whether more remain or the work is done with its value. The
//! caller supplies the clock (`performance.now`) and the yield itself,
//! which in the browser posts a task behind work that is already
//! waiting, without the 4 ms clamp of nested timeouts;
//! `scheduler.yield()` would resume ahead of all other tasks, delaying
//! them until the whole run finishes. The unit tests mirror the
//! cancellation case in `tests/unit/recommendation-performance.test.mjs`
//! with a scripted clock; the batch timing branches have no JavaScript
//! test and are covered from the source.

/// How long a batch of steps may run before yielding, in milliseconds.
pub const BATCH_MS: f64 = 8.0;

/// One step of the work: more steps remain, or it finished with a value,
/// as a generator's `{ done, value }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<T> {
    Yield,
    Done(T),
}

/// Runs CPU work in small batches, allowing other tasks to run between
/// them. Cancellation is checked before each step and yields `None`,
/// JavaScript's `null`; a finished run yields its value.
pub fn run_cooperatively<T>(
    mut steps: impl FnMut() -> Step<T>,
    mut is_cancelled: impl FnMut() -> bool,
    mut now_ms: impl FnMut() -> f64,
    mut yield_to_browser: impl FnMut(),
) -> Option<T> {
    let mut batch_started = now_ms();
    while !is_cancelled() {
        if let Step::Done(value) = steps() {
            return Some(value);
        }
        if now_ms() - batch_started >= BATCH_MS {
            yield_to_browser();
            batch_started = now_ms();
        }
    }
    None
}

/// Use the same algorithm for synchronous callers and unit tests.
pub fn run_synchronously<T>(mut steps: impl FnMut() -> Step<T>) -> T {
    loop {
        if let Step::Done(value) = steps() {
            return value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn cooperative_work_stops_promptly_when_cancelled() {
        // Mirrors the recommendation-performance test, with the timer
        // that cancels replaced by a step count: the run returns null
        // long before the work is done.
        let processed = Cell::new(0);
        let result = run_cooperatively(
            || {
                processed.set(processed.get() + 1);
                if processed.get() < 1_000_000 {
                    Step::Yield
                } else {
                    Step::Done(processed.get())
                }
            },
            || processed.get() >= 10,
            || 0.0,
            || {},
        );
        assert_eq!(result, None);
        assert_eq!(processed.get(), 10);
    }

    #[test]
    fn a_batch_yields_once_it_reaches_the_budget() {
        // The clock reads 0 at the batch start, then 4 ms per step, so
        // the second step ends the batch and yields.
        let clock = Cell::new(-4.0);
        let yields = Cell::new(0);
        let mut remaining = 3;
        let result = run_cooperatively(
            || {
                remaining -= 1;
                if remaining == 0 {
                    Step::Done("done")
                } else {
                    Step::Yield
                }
            },
            || false,
            || {
                clock.set(clock.get() + 4.0);
                clock.get()
            },
            || yields.set(yields.get() + 1),
        );
        assert_eq!(result, Some("done"));
        assert_eq!(yields.get(), 1);
    }

    #[test]
    fn work_inside_the_budget_never_yields() {
        let result = run_cooperatively(
            {
                let mut remaining = 3;
                move || {
                    remaining -= 1;
                    if remaining == 0 {
                        Step::Done(remaining)
                    } else {
                        Step::Yield
                    }
                }
            },
            || false,
            || 0.0,
            || panic!("yielded inside the batch budget"),
        );
        assert_eq!(result, Some(0));
    }

    #[test]
    fn cancellation_before_the_first_step_runs_nothing() {
        let result = run_cooperatively(
            || -> Step<()> { panic!("step ran after cancellation") },
            || true,
            || 0.0,
            || {},
        );
        assert_eq!(result, None);
    }

    #[test]
    fn synchronous_work_runs_to_its_value() {
        let mut remaining = 3;
        let result = run_synchronously(|| {
            remaining -= 1;
            if remaining == 0 {
                Step::Done("done")
            } else {
                Step::Yield
            }
        });
        assert_eq!(result, "done");
        assert_eq!(remaining, 0);
    }
}
