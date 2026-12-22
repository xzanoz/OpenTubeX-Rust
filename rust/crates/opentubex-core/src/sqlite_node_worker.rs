//! The message dispatch of the desktop SQLite worker
//! (`src/datastores/sqliteNodeWorker.js`), which runs the library
//! databases off the main process.
//!
//! Caller boundary: `parentPort` messaging, creating drivers, and
//! running statements stay with the caller. There is no
//! JavaScript unit test for this worker, so the tests below
//! follow its rules. Preserved quirks: only `execute` receives
//! the transaction flag, every other method receives just the
//! statements, and a driver is forgotten only after a successful
//! `drop` or `close`, so a failed one stays cached for the retry.

/// How a worker message reaches its driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatch<'a> {
    /// `execute(statements, transaction)`.
    Execute,
    /// Any other method, called with the statements alone.
    Call(&'a str),
}

/// Classify a message method.
pub fn dispatch(method: &str) -> Dispatch<'_> {
    if method == "execute" {
        Dispatch::Execute
    } else {
        Dispatch::Call(method)
    }
}

/// Whether the cached driver for a file is forgotten once the
/// call succeeds: after `drop` and `close` only.
pub fn forget_driver_after(method: &str) -> bool {
    method == "drop" || method == "close"
}

/// Whether opening a file needs a new driver or reuses the
/// cached one: drivers are keyed by filename alone, so a second
/// backup directory for the same file is ignored.
pub fn create_driver(already_cached: bool) -> bool {
    !already_cached
}

/// The message posted back for a failure: the error's own
/// message when it has one, its string form otherwise.
pub fn error_message<'a>(message: Option<&'a str>, stringified: &'a str) -> &'a str {
    message.unwrap_or(stringified)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_execute_gets_the_transaction_flag() {
        assert_eq!(dispatch("execute"), Dispatch::Execute);
        assert_eq!(dispatch("inspect"), Dispatch::Call("inspect"));
        assert_eq!(dispatch("backup"), Dispatch::Call("backup"));
        assert_eq!(dispatch("drop"), Dispatch::Call("drop"));
    }

    #[test]
    fn drivers_are_forgotten_after_drop_and_close() {
        assert!(forget_driver_after("drop"));
        assert!(forget_driver_after("close"));
        assert!(!forget_driver_after("execute"));
        assert!(!forget_driver_after("inspect"));
    }

    #[test]
    fn a_cached_driver_is_reused() {
        assert!(create_driver(false));
        assert!(!create_driver(true));
    }

    #[test]
    fn failures_report_the_message_or_the_string_form() {
        assert_eq!(error_message(Some("disk full"), "Error"), "disk full");
        assert_eq!(error_message(None, "boom"), "boom");
    }
}
