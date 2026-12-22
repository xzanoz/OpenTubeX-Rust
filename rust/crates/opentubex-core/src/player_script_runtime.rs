//! Pure rules of `src/renderer/helpers/api/player-script-runtime.js`:
//! evaluating player code in a fresh QuickJS WASM realm with no host
//! objects exposed.
//!
//! Caller boundary: the QuickJS WASM module, runtime/context objects,
//! timers, and disposal stay with the caller. This module decides
//! limits, deadline checks, trap recovery, and cleanup policy.

pub const DEFAULT_TIMEOUT_MS: u64 = 5000;
pub const DEFAULT_MEMORY_LIMIT_BYTES: i64 = 64 * 1024 * 1024;
pub const INITIAL_STACK_SIZE_BYTES: u64 = 128 * 1024;
pub const MINIMUM_STACK_SIZE_BYTES: u64 = 16 * 1024;
/// Memory limit used during cleanup: unlimited, so QuickJS can
/// allocate while releasing objects after an OOM.
pub const CLEANUP_MEMORY_LIMIT_BYTES: i64 = -1;
pub const TIMEOUT_ERROR: &str = "Player-script evaluation timed out";

/// Wrap a function body (youtubei.js supplies one, including its
/// final return) in an immediately-invoked function.
pub fn wrap_code(code: &str) -> String {
    format!("(function () {{\n{code}\n}})()")
}

/// Deadline is set once, on the first attempt that gets a module;
/// retries after a trap keep the original deadline.
pub fn deadline_ms(existing: Option<u64>, now_ms: u64, timeout_ms: u64) -> u64 {
    existing.unwrap_or(now_ms + timeout_ms)
}

/// Evaluation must stop once the current time reaches the deadline.
pub fn deadline_reached(now_ms: u64, deadline_ms: u64) -> bool {
    now_ms >= deadline_ms
}

/// What kind of failure an evaluation hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// Host `RangeError`: maximum call stack size exceeded.
    HostStackOverflow,
    /// `WebAssembly.RuntimeError` trap.
    WasmTrap,
    /// Any other guest or host error.
    Other,
}

/// Classify a failure from its error name and message. The stack
/// check is case-insensitive, matching the source regex.
pub fn classify_failure(error_name: &str, message: &str) -> FailureKind {
    if error_name == "RangeError"
        && message
            .to_ascii_lowercase()
            .contains("maximum call stack size exceeded")
    {
        FailureKind::HostStackOverflow
    } else if error_name == "RuntimeError" {
        FailureKind::WasmTrap
    } else {
        FailureKind::Other
    }
}

/// A host trap bypasses QuickJS unwinding: the WASM instance is
/// abandoned (no cleanup calls) and the cached module is dropped.
pub fn is_trap(kind: FailureKind) -> bool {
    matches!(kind, FailureKind::HostStackOverflow | FailureKind::WasmTrap)
}

/// After a host stack overflow, halve the guest stack and retry while
/// it stays above the minimum. Replaying is safe because the guest
/// cannot perform external side effects. Returns the next stack size
/// when a retry should happen.
pub fn retry_stack_size(kind: FailureKind, current_stack_bytes: u64) -> Option<u64> {
    if kind == FailureKind::HostStackOverflow && current_stack_bytes > MINIMUM_STACK_SIZE_BYTES {
        Some(current_stack_bytes / 2)
    } else {
        None
    }
}

/// Cleanup policy after an attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupPlan {
    /// Run result/context/runtime disposal (skipped when trapped).
    pub dispose: bool,
    /// Drop the cached WASM module so the next call re-initializes.
    pub drop_module: bool,
}

/// Plan cleanup: trapped instances are abandoned and the module is
/// dropped; a cleanup failure also drops the module, and its error
/// replaces the result only when evaluation itself succeeded.
pub fn cleanup_plan(trapped: bool, cleanup_failed: bool) -> CleanupPlan {
    CleanupPlan {
        dispose: !trapped,
        drop_module: trapped || cleanup_failed,
    }
}

/// Whether a cleanup error should be thrown to the caller: only when
/// evaluation did not already fail.
pub fn cleanup_error_thrown(evaluation_failed: bool) -> bool {
    !evaluation_failed
}

/// Another caller awaiting the same initialization may have trapped
/// first; if the cached module changed while awaiting, retry instead
/// of using the stale module.
pub fn module_changed(awaited_id: u64, current_id: Option<u64>) -> bool {
    current_id != Some(awaited_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_source() {
        assert_eq!(DEFAULT_TIMEOUT_MS, 5000);
        assert_eq!(DEFAULT_MEMORY_LIMIT_BYTES, 67_108_864);
        assert_eq!(INITIAL_STACK_SIZE_BYTES, 131_072);
        assert_eq!(MINIMUM_STACK_SIZE_BYTES, 16_384);
        assert_eq!(CLEANUP_MEMORY_LIMIT_BYTES, -1);
    }

    #[test]
    fn wraps_function_body() {
        assert_eq!(wrap_code("return 1"), "(function () {\nreturn 1\n})()");
    }

    #[test]
    fn deadline_set_once_and_reached_at_boundary() {
        assert_eq!(deadline_ms(None, 1000, 5000), 6000);
        assert_eq!(deadline_ms(Some(6000), 3000, 5000), 6000);
        assert!(!deadline_reached(5999, 6000));
        assert!(deadline_reached(6000, 6000));
    }

    #[test]
    fn failure_classification() {
        assert_eq!(
            classify_failure("RangeError", "Maximum call stack size exceeded"),
            FailureKind::HostStackOverflow
        );
        assert_eq!(
            classify_failure("RangeError", "maximum CALL stack size exceeded"),
            FailureKind::HostStackOverflow
        );
        assert_eq!(
            classify_failure("RangeError", "Invalid array length"),
            FailureKind::Other
        );
        assert_eq!(
            classify_failure("RuntimeError", "unreachable"),
            FailureKind::WasmTrap
        );
        assert_eq!(classify_failure("Error", "boom"), FailureKind::Other);
    }

    #[test]
    fn stack_halves_until_minimum() {
        let mut size = INITIAL_STACK_SIZE_BYTES;
        let mut retries = 0;
        while let Some(next) = retry_stack_size(FailureKind::HostStackOverflow, size) {
            size = next;
            retries += 1;
        }
        assert_eq!(size, MINIMUM_STACK_SIZE_BYTES);
        assert_eq!(retries, 3);
        assert_eq!(retry_stack_size(FailureKind::WasmTrap, size), None);
        assert_eq!(retry_stack_size(FailureKind::Other, 131_072), None);
    }

    #[test]
    fn cleanup_policy() {
        assert_eq!(
            cleanup_plan(true, false),
            CleanupPlan {
                dispose: false,
                drop_module: true
            }
        );
        assert_eq!(
            cleanup_plan(false, false),
            CleanupPlan {
                dispose: true,
                drop_module: false
            }
        );
        assert_eq!(
            cleanup_plan(false, true),
            CleanupPlan {
                dispose: true,
                drop_module: true
            }
        );
        assert!(cleanup_error_thrown(false));
        assert!(!cleanup_error_thrown(true));
    }

    #[test]
    fn stale_module_detected() {
        assert!(!module_changed(7, Some(7)));
        assert!(module_changed(7, Some(8)));
        assert!(module_changed(7, None));
    }
}
