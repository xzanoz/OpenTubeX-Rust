//! Bounded concurrent mapping, ported from
//! `src/renderer/helpers/concurrent-map.js`.
//!
//! JavaScript runs the mappers as promises on one thread; here each
//! worker is a scoped thread. The first batch of items is reserved
//! before any mapper runs, as the original reserves each item before
//! its mapper awaits. After a mapper fails, no further items start,
//! and the first error is returned once the items in flight have
//! settled, so no mapper outlives the call.

use std::sync::{Barrier, Mutex};

/// Why mapping did not produce results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapConcurrentlyError<E> {
    /// JavaScript's `RangeError`: concurrency was not a positive integer.
    InvalidConcurrency,
    /// The first mapper failure.
    Mapper(E),
}

struct State<U, E> {
    next_index: usize,
    failure: Option<E>,
    results: Vec<Option<U>>,
}

/// Maps items with bounded concurrency, keeping result order.
/// `concurrency` is a float so a fractional or non-finite limit stays
/// rejectable like in JavaScript.
pub fn map_concurrently<T, U, E, F>(
    items: &[T],
    concurrency: f64,
    mapper: F,
) -> Result<Vec<U>, MapConcurrentlyError<E>>
where
    T: Sync,
    U: Send,
    E: Send,
    F: Fn(&T, usize) -> Result<U, E> + Sync,
{
    if !concurrency.is_finite() || concurrency.fract() != 0.0 || concurrency < 1.0 {
        return Err(MapConcurrentlyError::InvalidConcurrency);
    }
    let worker_count = (concurrency as usize).min(items.len());
    if worker_count == 0 {
        return Ok(Vec::new());
    }

    let state = Mutex::new(State {
        next_index: 0,
        failure: None,
        results: (0..items.len()).map(|_| None).collect(),
    });
    // Workers reserve their first item, then all start together, so a
    // fast failure cannot starve a sibling worker of its first item.
    let start = Barrier::new(worker_count);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                let mut index = {
                    let mut state = state.lock().unwrap();
                    let index = state.next_index;
                    state.next_index += 1;
                    index
                };
                start.wait();
                loop {
                    match mapper(&items[index], index) {
                        Ok(value) => {
                            let mut state = state.lock().unwrap();
                            state.results[index] = Some(value);
                            if state.failure.is_some() || state.next_index >= items.len() {
                                return;
                            }
                            index = state.next_index;
                            state.next_index += 1;
                        }
                        Err(error) => {
                            let mut state = state.lock().unwrap();
                            if state.failure.is_none() {
                                state.failure = Some(error);
                            }
                            return;
                        }
                    }
                }
            });
        }
    });

    let state = state.into_inner().unwrap();
    if let Some(error) = state.failure {
        return Err(MapConcurrentlyError::Mapper(error));
    }
    Ok(state
        .results
        .into_iter()
        .map(|result| result.expect("every item mapped"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn reserves_each_item_before_the_mapper_awaits() {
        let started = Mutex::new(Vec::new());
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let items = ["first", "second"];
        std::thread::scope(|scope| {
            let result = scope.spawn(|| {
                map_concurrently(&items, 8.0, |item, _| {
                    started.lock().unwrap().push(*item);
                    // Both mappers wait here; the gate opens once both
                    // items are reserved and started.
                    let _ = gate.lock().unwrap().recv();
                    Ok::<_, String>(item.to_uppercase())
                })
            });
            while started.lock().unwrap().len() < 2 {
                std::thread::yield_now();
            }
            let mut mapped = started.lock().unwrap().clone();
            mapped.sort();
            assert_eq!(mapped, ["first", "second"]);
            release.send(()).unwrap();
            release.send(()).unwrap();
            assert_eq!(result.join().unwrap().unwrap(), ["FIRST", "SECOND"]);
        });
    }

    #[test]
    fn stops_scheduling_after_a_failure_and_rejects_once_in_flight_settles() {
        let started = std::sync::Arc::new(Mutex::new(Vec::new()));
        let mapper_started = started.clone();
        let (finish_slow, slow) = mpsc::channel::<()>();
        let slow = Mutex::new(slow);
        let items = ["fails", "slow", "later"];
        std::thread::scope(|scope| {
            let (done, settled) = mpsc::channel::<()>();
            let result = scope.spawn(move || {
                let outcome = map_concurrently(&items, 2.0, |item, _| {
                    mapper_started.lock().unwrap().push(*item);
                    match *item {
                        "fails" => Err("failed".to_string()),
                        "slow" => {
                            let _ = slow.lock().unwrap().recv();
                            Ok(())
                        }
                        _ => Ok(()),
                    }
                });
                let _ = done.send(());
                outcome
            });
            // The failure must wait for the item in flight.
            assert!(settled
                .recv_timeout(std::time::Duration::from_millis(100))
                .is_err());
            finish_slow.send(()).unwrap();
            assert_eq!(
                result.join().unwrap(),
                Err(MapConcurrentlyError::Mapper("failed".to_string()))
            );
            let mut started = started.lock().unwrap().clone();
            started.sort();
            assert_eq!(started, ["fails", "slow"]);
        });
    }

    #[test]
    fn rejects_a_concurrency_that_is_not_a_positive_integer() {
        for concurrency in [0.0, -1.0, 1.5, f64::NAN, f64::INFINITY] {
            assert_eq!(
                map_concurrently(&[1], concurrency, |item, _| Ok::<_, String>(*item)),
                Err(MapConcurrentlyError::InvalidConcurrency)
            );
        }
        assert_eq!(
            map_concurrently::<i32, i32, String, _>(&[], 2.0, |item, _| Ok(*item)),
            Ok(Vec::new())
        );
    }
}
