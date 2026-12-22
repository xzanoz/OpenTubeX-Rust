//! Port of `src/renderer/helpers/api/player-script-evaluator.js`.
//! Tests mirror `tests/unit/player-script-evaluator.test.mjs`.
//!
//! Caller boundary: the worker itself, its message channel, timers,
//! and the promises stay with the caller. Workers are identified by a
//! generation number; the caller creates the worker when
//! `create_worker` is called (returning the startup error's message
//! when creation throws), executes the returned effects in order, and
//! reports back messages, worker errors, timeouts, and post failures.
//! A post failure stops the remaining posts, as in the source, and is
//! reported through [`PlayerScriptEvaluator::on_post_error`], which
//! rejects every pending request. `T` is the result value a worker
//! message carries; a message whose `error` is not a string resolves
//! with its result, so the caller passes that as `error: None`.

pub const MAX_CODE_LENGTH: usize = 4 * 1024 * 1024;
pub const TIMEOUT_MS: u64 = 30_000;
pub const PREWARM_CODE: &str = "return 0";

/// A side effect for the caller to perform, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect<T> {
    /// A worker of this generation was created and connected.
    StartWorker { generation: u64 },
    /// Terminate the worker of this generation.
    TerminateWorker { generation: u64 },
    /// Post `{ id, code }` to the worker of this generation.
    PostMessage {
        generation: u64,
        id: u64,
        code: String,
    },
    /// Start the request's timeout timer.
    ScheduleTimer { id: u64, timeout_ms: u64 },
    /// Clear the request's timeout timer.
    ClearTimer { id: u64 },
    /// Resolve the request's promise with the worker's result.
    Resolve { id: u64, result: T },
    /// Reject the request's promise with this error message.
    Reject { id: u64, error: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    id: u64,
    code: String,
    retried: bool,
}

/// The evaluator's state: the current worker generation, the next
/// request id, and the pending requests in insertion order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerScriptEvaluator {
    worker: Option<u64>,
    next_generation: u64,
    next_id: u64,
    requests: Vec<Request>,
}

impl Default for PlayerScriptEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerScriptEvaluator {
    pub fn new() -> Self {
        Self {
            worker: None,
            next_generation: 0,
            next_id: 0,
            requests: Vec::new(),
        }
    }

    pub fn worker_generation(&self) -> Option<u64> {
        self.worker
    }

    pub fn pending_count(&self) -> usize {
        self.requests.len()
    }

    /// `evaluate`: `None` is a non-string argument. The length bound
    /// is the JavaScript string length, in UTF-16 code units, checked
    /// before a worker starts or an id is spent. A worker-creation
    /// failure rejects with its message and spends no id either.
    pub fn evaluate<T>(
        &mut self,
        code: Option<&str>,
        create_worker: impl FnOnce() -> Result<(), String>,
    ) -> Result<Vec<Effect<T>>, String> {
        let code = code.ok_or_else(|| "Player code must be a string".to_string())?;
        if code.chars().map(char::len_utf16).sum::<usize>() > MAX_CODE_LENGTH {
            return Err("Player code is too large".to_string());
        }
        let mut effects = Vec::new();
        if self.worker.is_none() {
            create_worker()?;
            let generation = self.start_generation();
            effects.push(Effect::StartWorker { generation });
        }
        let generation = self.worker.unwrap_or_default();
        self.next_id += 1;
        let id = self.next_id;
        self.requests.push(Request {
            id,
            code: code.to_string(),
            retried: false,
        });
        effects.push(Effect::ScheduleTimer {
            id,
            timeout_ms: TIMEOUT_MS,
        });
        effects.push(Effect::PostMessage {
            generation,
            id,
            code: code.to_string(),
        });
        Ok(effects)
    }

    /// `prewarm`: start the worker and load its interpreter while the
    /// caller still waits for the network. A failure is swallowed, as
    /// the source catches the promise.
    pub fn prewarm<T>(
        &mut self,
        create_worker: impl FnOnce() -> Result<(), String>,
    ) -> Vec<Effect<T>> {
        if self.worker.is_some() {
            return Vec::new();
        }
        self.evaluate(Some(PREWARM_CODE), create_worker)
            .unwrap_or_default()
    }

    /// A worker `message` event. Messages from a replaced worker, and
    /// messages with no pending request (a `null` payload, an unknown
    /// id), are ignored. A QuickJS runtime abort retries the pending
    /// scripts once in a fresh worker.
    pub fn on_message<T>(
        &mut self,
        generation: u64,
        id: Option<u64>,
        error: Option<String>,
        result: T,
        create_worker: impl FnOnce() -> Result<(), String>,
    ) -> Vec<Effect<T>> {
        if self.worker != Some(generation) {
            return Vec::new();
        }
        let Some(id) = id else {
            return Vec::new();
        };
        let Some(index) = self.requests.iter().position(|request| request.id == id) else {
            return Vec::new();
        };
        if let Some(error) = error {
            if is_runtime_abort(&error) {
                return self.retry_after_runtime_abort(generation, error, create_worker);
            }
            self.requests.remove(index);
            return vec![Effect::ClearTimer { id }, Effect::Reject { id, error }];
        }
        self.requests.remove(index);
        vec![Effect::ClearTimer { id }, Effect::Resolve { id, result }]
    }

    /// The worker `error` event.
    pub fn on_worker_error<T>(&mut self, generation: u64) -> Vec<Effect<T>> {
        self.fail(generation, "The player-script worker failed")
    }

    /// The worker `messageerror` event.
    pub fn on_message_error<T>(&mut self, generation: u64) -> Vec<Effect<T>> {
        self.fail(generation, "Invalid player-script worker response")
    }

    /// A request timer firing; the whole worker is failed, as in the
    /// source, not just the timed-out request.
    pub fn on_timeout<T>(&mut self, generation: u64) -> Vec<Effect<T>> {
        self.fail(generation, "Player-script evaluation timed out")
    }

    /// Posting to the worker threw; `error` is the thrown error's
    /// message, or `String(error)` for a non-`Error` throw.
    pub fn on_post_error<T>(&mut self, generation: u64, error: &str) -> Vec<Effect<T>> {
        self.fail(generation, error)
    }

    fn start_generation(&mut self) -> u64 {
        self.next_generation += 1;
        self.worker = Some(self.next_generation);
        self.next_generation
    }

    /// `retryAfterRuntimeAbort`: requests already retried once reject
    /// with the abort error, the rest are reposted to a fresh worker
    /// with fresh timers, in their original order.
    fn retry_after_runtime_abort<T>(
        &mut self,
        generation: u64,
        error: String,
        create_worker: impl FnOnce() -> Result<(), String>,
    ) -> Vec<Effect<T>> {
        let mut effects = Vec::new();
        let mut remaining = Vec::new();
        for request in self.requests.drain(..) {
            if request.retried {
                effects.push(Effect::ClearTimer { id: request.id });
                effects.push(Effect::Reject {
                    id: request.id,
                    error: error.clone(),
                });
            } else {
                remaining.push(request);
            }
        }
        effects.push(Effect::TerminateWorker { generation });
        self.worker = None;
        if remaining.is_empty() {
            return effects;
        }
        if let Err(failure) = create_worker() {
            for request in remaining {
                effects.push(Effect::ClearTimer { id: request.id });
                effects.push(Effect::Reject {
                    id: request.id,
                    error: failure.clone(),
                });
            }
            return effects;
        }
        let generation = self.start_generation();
        effects.push(Effect::StartWorker { generation });
        for request in &mut remaining {
            request.retried = true;
            effects.push(Effect::ClearTimer { id: request.id });
            effects.push(Effect::ScheduleTimer {
                id: request.id,
                timeout_ms: TIMEOUT_MS,
            });
            effects.push(Effect::PostMessage {
                generation,
                id: request.id,
                code: request.code.clone(),
            });
        }
        self.requests = remaining;
        effects
    }

    /// `fail`: terminate the worker and reject every pending request.
    /// A replaced worker failing late does nothing.
    fn fail<T>(&mut self, generation: u64, error: &str) -> Vec<Effect<T>> {
        if self.worker != Some(generation) {
            return Vec::new();
        }
        self.worker = None;
        let mut effects = vec![Effect::TerminateWorker { generation }];
        for request in self.requests.drain(..) {
            effects.push(Effect::ClearTimer { id: request.id });
            effects.push(Effect::Reject {
                id: request.id,
                error: error.to_string(),
            });
        }
        effects
    }
}

/// The runtime-abort test of the message handler:
/// `/^RuntimeError: Aborted\(Assertion failed: list_empty\(&rt->gc_obj_list\), at: .*JS_FreeRuntime\)/`.
/// The `.*` crosses no line terminator, and nothing anchors the end.
pub fn is_runtime_abort(error: &str) -> bool {
    const PREFIX: &str =
        "RuntimeError: Aborted(Assertion failed: list_empty(&rt->gc_obj_list), at: ";
    let Some(rest) = error.strip_prefix(PREFIX) else {
        return false;
    };
    match rest.find("JS_FreeRuntime)") {
        Some(index) => !rest[..index]
            .chars()
            .any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABORT: &str = "RuntimeError: Aborted(Assertion failed: list_empty(&rt->gc_obj_list), at: ../../vendor/quickjs/quickjs.c,2036,JS_FreeRuntime)";

    fn ok() -> Result<(), String> {
        Ok(())
    }

    fn posts<T>(effects: &[Effect<T>]) -> Vec<(u64, u64, &str)> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::PostMessage {
                    generation,
                    id,
                    code,
                } => Some((*generation, *id, code.as_str())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn matches_concurrent_requests_and_ignores_strays() {
        let mut evaluator = PlayerScriptEvaluator::new();
        let first = evaluator.evaluate::<&str>(Some("return 1"), ok).unwrap();
        let second = evaluator
            .evaluate::<&str>(Some("throw Error()"), ok)
            .unwrap();
        assert_eq!(posts(&first), [(1, 1, "return 1")]);
        assert_eq!(posts(&second), [(1, 2, "throw Error()")]);
        assert_eq!(evaluator.pending_count(), 2);

        // A null payload and an unknown id change nothing.
        assert!(evaluator.on_message(1, None, None, "x", ok).is_empty());
        assert!(evaluator
            .on_message(1, Some(999), None, "unrelated", ok)
            .is_empty());
        assert_eq!(evaluator.pending_count(), 2);

        assert_eq!(
            evaluator.on_message(1, Some(2), Some("bad player".to_string()), "", ok),
            [
                Effect::ClearTimer { id: 2 },
                Effect::Reject {
                    id: 2,
                    error: "bad player".to_string()
                }
            ]
        );
        assert_eq!(
            evaluator.on_message(1, Some(1), None, "one", ok),
            [
                Effect::ClearTimer { id: 1 },
                Effect::Resolve {
                    id: 1,
                    result: "one"
                }
            ]
        );
        assert_eq!(evaluator.pending_count(), 0);
    }

    #[test]
    fn rejects_non_string_and_oversized_code_before_starting() {
        let mut evaluator = PlayerScriptEvaluator::new();
        assert_eq!(
            evaluator.evaluate::<()>(None, ok),
            Err("Player code must be a string".to_string())
        );
        let oversized = " ".repeat(MAX_CODE_LENGTH + 1);
        assert_eq!(
            evaluator.evaluate::<()>(Some(&oversized), || panic!("worker must not start")),
            Err("Player code is too large".to_string())
        );
        assert_eq!(evaluator.worker_generation(), None);
        assert_eq!(evaluator.pending_count(), 0);

        // Exactly at the bound passes, counted in UTF-16 code units.
        let exact = "\u{1f600}".repeat(MAX_CODE_LENGTH / 2);
        let effects = evaluator.evaluate::<()>(Some(&exact), ok).unwrap();
        assert_eq!(posts(&effects).len(), 1);
        let over = format!("{exact}a");
        assert_eq!(
            evaluator.evaluate::<()>(Some(&over), ok),
            Err("Player code is too large".to_string())
        );
    }

    #[test]
    fn worker_failure_rejects_all_and_recovers() {
        for (fail, message) in [
            (
                PlayerScriptEvaluator::on_worker_error::<&str>
                    as fn(&mut PlayerScriptEvaluator, u64) -> Vec<Effect<&str>>,
                "The player-script worker failed",
            ),
            (
                PlayerScriptEvaluator::on_message_error::<&str>
                    as fn(&mut PlayerScriptEvaluator, u64) -> Vec<Effect<&str>>,
                "Invalid player-script worker response",
            ),
            (
                PlayerScriptEvaluator::on_timeout::<&str>
                    as fn(&mut PlayerScriptEvaluator, u64) -> Vec<Effect<&str>>,
                "Player-script evaluation timed out",
            ),
        ] {
            let mut evaluator = PlayerScriptEvaluator::new();
            evaluator.evaluate::<&str>(Some("one"), ok).unwrap();
            evaluator.evaluate::<&str>(Some("two"), ok).unwrap();
            let effects = fail(&mut evaluator, 1);
            assert_eq!(effects[0], Effect::TerminateWorker { generation: 1 });
            assert_eq!(
                effects
                    .iter()
                    .filter(|e| matches!(e, Effect::Reject { error, .. } if error == message))
                    .count(),
                2
            );
            assert_eq!(evaluator.pending_count(), 0);
            assert_eq!(evaluator.worker_generation(), None);
            // Failing the dead worker again does nothing.
            assert!(fail(&mut evaluator, 1).is_empty());

            let next = evaluator.evaluate::<&str>(Some("next"), ok).unwrap();
            assert_eq!(posts(&next), [(2, 3, "next")]);
            // A stale reply from the old worker is ignored.
            assert!(evaluator
                .on_message(1, Some(3), None, "stale", ok)
                .is_empty());
            assert_eq!(
                evaluator.on_message(2, Some(3), None, "recovered", ok)[1],
                Effect::Resolve {
                    id: 3,
                    result: "recovered"
                }
            );
        }
    }

    #[test]
    fn runtime_abort_retries_all_pending_once() {
        let mut evaluator = PlayerScriptEvaluator::new();
        evaluator.evaluate::<&str>(Some("first"), ok).unwrap();
        evaluator.evaluate::<&str>(Some("second"), ok).unwrap();
        let effects = evaluator.on_message(1, Some(1), Some(ABORT.to_string()), "", ok);
        assert!(effects.contains(&Effect::TerminateWorker { generation: 1 }));
        assert!(effects.contains(&Effect::StartWorker { generation: 2 }));
        assert_eq!(posts(&effects), [(2, 1, "first"), (2, 2, "second")]);
        assert_eq!(evaluator.pending_count(), 2);

        evaluator.on_message(2, Some(1), None, "one", ok);
        evaluator.on_message(2, Some(2), None, "two", ok);
        assert_eq!(evaluator.pending_count(), 0);
    }

    #[test]
    fn second_runtime_abort_rejects_without_another_worker() {
        let mut evaluator = PlayerScriptEvaluator::new();
        evaluator.evaluate::<&str>(Some("return 42"), ok).unwrap();
        evaluator.on_message(1, Some(1), Some(ABORT.to_string()), "", ok);
        let effects = evaluator.on_message(2, Some(1), Some(ABORT.to_string()), "", ok);
        assert!(effects.contains(&Effect::Reject {
            id: 1,
            error: ABORT.to_string()
        }));
        assert!(effects.contains(&Effect::TerminateWorker { generation: 2 }));
        assert!(!effects
            .iter()
            .any(|e| matches!(e, Effect::StartWorker { .. })));
        assert_eq!(evaluator.pending_count(), 0);
        assert_eq!(evaluator.worker_generation(), None);
    }

    #[test]
    fn newer_request_retries_after_older_exhausts_its_retry() {
        let mut evaluator = PlayerScriptEvaluator::new();
        evaluator.evaluate::<&str>(Some("older"), ok).unwrap();
        evaluator.on_message(1, Some(1), Some(ABORT.to_string()), "", ok);
        let newer = evaluator.evaluate::<&str>(Some("newer"), ok).unwrap();
        assert_eq!(posts(&newer), [(2, 2, "newer")]);

        let effects = evaluator.on_message(2, Some(2), Some(ABORT.to_string()), "", ok);
        assert!(effects.contains(&Effect::Reject {
            id: 1,
            error: ABORT.to_string()
        }));
        assert_eq!(posts(&effects), [(3, 2, "newer")]);
        assert_eq!(
            evaluator.on_message(3, Some(2), None, "recovered", ok)[1],
            Effect::Resolve {
                id: 2,
                result: "recovered"
            }
        );
        assert_eq!(evaluator.pending_count(), 0);
    }

    #[test]
    fn startup_failure_on_retry_rejects_the_rest() {
        let mut evaluator = PlayerScriptEvaluator::new();
        evaluator.evaluate::<&str>(Some("return 42"), ok).unwrap();
        let effects = evaluator.on_message(1, Some(1), Some(ABORT.to_string()), "", || {
            Err("worker startup failed".to_string())
        });
        assert!(effects.contains(&Effect::Reject {
            id: 1,
            error: "worker startup failed".to_string()
        }));
        assert_eq!(evaluator.pending_count(), 0);
        assert_eq!(evaluator.worker_generation(), None);
    }

    #[test]
    fn startup_failure_on_evaluate_spends_no_id() {
        let mut evaluator = PlayerScriptEvaluator::new();
        assert_eq!(
            evaluator.evaluate::<&str>(Some("x"), || Err("no worker".to_string())),
            Err("no worker".to_string())
        );
        let effects = evaluator.evaluate::<&str>(Some("x"), ok).unwrap();
        assert_eq!(posts(&effects), [(1, 1, "x")]);
    }

    #[test]
    fn prewarm_starts_once_and_swallows_failure() {
        let mut evaluator = PlayerScriptEvaluator::new();
        let effects = evaluator.prewarm::<()>(ok);
        assert_eq!(posts(&effects), [(1, 1, PREWARM_CODE)]);
        assert!(evaluator.prewarm::<()>(ok).is_empty());

        let mut evaluator = PlayerScriptEvaluator::new();
        assert!(evaluator
            .prewarm::<()>(|| Err("no worker".to_string()))
            .is_empty());
        assert_eq!(evaluator.worker_generation(), None);
        assert_eq!(evaluator.pending_count(), 0);
    }

    #[test]
    fn post_error_fails_the_whole_worker() {
        let mut evaluator = PlayerScriptEvaluator::new();
        evaluator.evaluate::<&str>(Some("one"), ok).unwrap();
        evaluator.evaluate::<&str>(Some("two"), ok).unwrap();
        let effects = evaluator.on_post_error::<&str>(1, "clone failed");
        assert_eq!(effects[0], Effect::TerminateWorker { generation: 1 });
        assert_eq!(evaluator.pending_count(), 0);
        assert!(evaluator.on_post_error::<&str>(1, "again").is_empty());
    }

    #[test]
    fn runtime_abort_pattern_edges() {
        assert!(is_runtime_abort(ABORT));
        assert!(is_runtime_abort(&format!("{ABORT} trailing")));
        assert!(!is_runtime_abort("bad player"));
        assert!(!is_runtime_abort(
            "RuntimeError: Aborted(Assertion failed: list_empty(&rt->gc_obj_list), at: x,JS_FreeRuntime"
        ));
        assert!(!is_runtime_abort(
            "RuntimeError: Aborted(Assertion failed: list_empty(&rt->gc_obj_list), at: x\nJS_FreeRuntime)"
        ));
        assert!(!is_runtime_abort(&format!(" {ABORT}")));
        assert!(!is_runtime_abort(
            "RuntimeError: Aborted(Assertion failed: other, at: x,JS_FreeRuntime)"
        ));
    }
}
