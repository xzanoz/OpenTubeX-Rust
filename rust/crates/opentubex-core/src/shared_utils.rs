//! Port of `src/sharedUtils.js`: small helpers shared by the main
//! process, the preload scripts and the renderer. No dependencies, so
//! any of them can use it.
//!
//! Rust has no `unknown`, promises or `AbortSignal`, so the shapes
//! differ where the original leans on them: dynamic values arrive as
//! [`JsValue`], the timeout helpers run a closure on a thread and
//! block the caller instead of racing a promise, and aborting is the
//! small [`AbortController`]/[`AbortSignal`] pair below. Durations
//! are [`Duration`] where the original takes milliseconds.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A YouTube video ID, without anything around it: the original's
/// `VIDEO_ID_REGEX` (`/^[\w-]{11}$/`), as a check instead of a regex.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// A dynamically typed value, as far as [`is_record`] and
/// [`is_plain_object`] need to tell values apart. `Object` is an
/// object with a prototype that is neither `Object.prototype` nor
/// `null` (a date, a map, a class instance); `PlainObject` is an
/// object literal or an object without a prototype, such as parsed
/// JSON.
#[derive(Debug, Clone, PartialEq)]
pub enum JsValue {
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
    Array(Vec<JsValue>),
    PlainObject(Vec<(String, JsValue)>),
    Object(Vec<(String, JsValue)>),
}

/// An object that isn't an array, such as parsed JSON.
pub fn is_record(value: &JsValue) -> bool {
    matches!(value, JsValue::PlainObject(_) | JsValue::Object(_))
}

/// An object literal or an object without a prototype, unlike class
/// instances such as dates and maps.
pub fn is_plain_object(value: &JsValue) -> bool {
    matches!(value, JsValue::PlainObject(_))
}

/// Runs `task` on its own thread and waits up to `timeout` for it.
/// `None` means it took longer; the thread keeps running, as the
/// original's promise does. A panicking task counts as a rejection.
fn race<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
    timeout: Duration,
) -> Option<Result<T, String>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(task());
    });
    match receiver.recv_timeout(timeout) {
        Ok(result) => Some(result),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Some(Err("Task panicked".to_string()))
        }
    }
}

/// Settles like `task`, or fails with `message` when it takes longer
/// than `timeout`. The original's default message is `Timed out`.
pub fn with_timeout<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
    timeout: Duration,
    message: &str,
) -> Result<T, String> {
    race(task, timeout).unwrap_or_else(|| Err(message.to_string()))
}

/// Settles like `task`, or resolves with `fallback` when it takes
/// longer than `timeout`. A failing task still fails.
pub fn with_timeout_fallback<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
    timeout: Duration,
    fallback: T,
) -> Result<T, String> {
    race(task, timeout).unwrap_or(Ok(fallback))
}

#[derive(Default)]
struct AbortState {
    reason: Mutex<Option<String>>,
    changed: Condvar,
}

/// The receiving end of an [`AbortController`], like the web
/// `AbortSignal`: clone it to hand it to whoever may be aborted.
#[derive(Clone, Default)]
pub struct AbortSignal {
    state: Arc<AbortState>,
}

impl AbortSignal {
    pub fn aborted(&self) -> bool {
        self.reason().is_some()
    }

    /// Why it aborted, once it has.
    pub fn reason(&self) -> Option<String> {
        self.state.reason.lock().unwrap().clone()
    }

    fn abort(&self, reason: String) {
        let mut slot = self.state.reason.lock().unwrap();
        if slot.is_none() {
            *slot = Some(reason);
            self.state.changed.notify_all();
        }
    }

    /// Waits until aborted or `timeout` passes, whichever is first,
    /// and returns the abort reason if there is one by then.
    fn wait(&self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        let mut slot = self.state.reason.lock().unwrap();
        loop {
            if slot.is_some() {
                return slot.clone();
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            slot = self.state.changed.wait_timeout(slot, remaining).unwrap().0;
        }
    }
}

/// Aborts its [`AbortSignal`] with a reason, like the web
/// `AbortController`. The first abort wins.
#[derive(Default)]
pub struct AbortController {
    signal: AbortSignal,
}

impl AbortController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn signal(&self) -> AbortSignal {
        self.signal.clone()
    }

    pub fn abort(&self, reason: &str) {
        self.signal.abort(reason.to_string());
    }
}

/// Waits `duration`, or fails with the signal's reason when it aborts
/// first (including before the wait starts).
pub fn sleep(duration: Duration, signal: Option<&AbortSignal>) -> Result<(), String> {
    match signal {
        Some(signal) => match signal.wait(duration) {
            Some(reason) => Err(reason),
            None => Ok(()),
        },
        None => {
            std::thread::sleep(duration);
            Ok(())
        }
    }
}

/// A signal for a request that aborts with the caller's signal, or
/// when the request takes longer than `timeout` (reason
/// `TimeoutError`, after the web API's timeout reason). A watcher
/// thread holds the timer; it ends when either abort happens.
pub fn with_request_timeout(signal: Option<&AbortSignal>, timeout: Duration) -> AbortSignal {
    let controller = AbortController::new();
    let combined = controller.signal();
    match signal {
        Some(signal) if signal.aborted() => {
            combined.abort(signal.reason().unwrap());
        }
        Some(signal) => {
            let signal = signal.clone();
            std::thread::spawn(move || {
                let reason = signal
                    .wait(timeout)
                    .unwrap_or_else(|| "TimeoutError".to_string());
                controller.abort(&reason);
            });
        }
        None => {
            std::thread::spawn(move || {
                std::thread::sleep(timeout);
                controller.abort("TimeoutError");
            });
        }
    }
    combined
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/shared-utils.test.mjs. Cases that only test
    // JavaScript typing (a number, an array or null as a video ID)
    // have no Rust counterpart and are left out.
    #[test]
    fn recognizes_video_ids_and_objects() {
        assert!(is_video_id("abc_DEF-123"));
        for value in ["abc_DEF-12", "abc_DEF-1234", "abc DEF-123", ""] {
            assert!(!is_video_id(value), "{value}");
        }
        assert!(is_record(&JsValue::PlainObject(vec![])));
        // A date: a record, but not a plain object.
        assert!(is_record(&JsValue::Object(vec![])));
        assert!(!is_plain_object(&JsValue::Object(vec![])));
        // Object.create(null)
        assert!(is_plain_object(&JsValue::PlainObject(vec![])));
        for value in [
            JsValue::Null,
            JsValue::Array(vec![]),
            JsValue::String("text".to_string()),
        ] {
            assert!(!is_record(&value) && !is_plain_object(&value), "{value:?}");
        }
    }

    #[test]
    fn timeouts_settle_once() {
        // The original mocks timers; here the slow task simply
        // outlasts a short real timeout.
        let slow = || {
            std::thread::sleep(Duration::from_millis(200));
            Ok::<_, String>("slow")
        };
        assert_eq!(
            with_timeout(slow, Duration::from_millis(20), "Too slow"),
            Err("Too slow".to_string())
        );
        assert_eq!(
            with_timeout_fallback(slow, Duration::from_millis(20), "fallback"),
            Ok("fallback")
        );

        assert_eq!(
            with_timeout(
                || Ok::<_, String>("fast"),
                Duration::from_millis(100),
                "Timed out"
            ),
            Ok("fast")
        );
        assert_eq!(
            with_timeout_fallback(
                || Err::<&str, _>("Failed".to_string()),
                Duration::from_millis(100),
                "fallback"
            ),
            Err("Failed".to_string())
        );
    }

    #[test]
    fn sleeping_and_requests_stop_with_the_signal() {
        let controller = AbortController::new();
        let signal = controller.signal();
        let sleeping = {
            let signal = signal.clone();
            std::thread::spawn(move || sleep(Duration::from_secs(60), Some(&signal)))
        };
        let request = with_request_timeout(Some(&signal), Duration::from_secs(60));
        controller.abort("Gave up");
        assert_eq!(sleeping.join().unwrap(), Err("Gave up".to_string()));
        // The watcher thread forwards the reason; give it a moment.
        for _ in 0..100 {
            if request.aborted() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(request.reason().as_deref(), Some("Gave up"));
        assert_eq!(
            sleep(Duration::from_millis(10), Some(&signal)),
            Err("Gave up".to_string())
        );
        assert_eq!(sleep(Duration::from_millis(1), None), Ok(()));

        // Without a caller signal, the timeout itself aborts.
        let timed_out = with_request_timeout(None, Duration::from_millis(10));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(timed_out.reason().as_deref(), Some("TimeoutError"));
    }
}
