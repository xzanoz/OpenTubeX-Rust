//! Reading a JSON state file the caller saves over later, ported
//! from `src/main/readJsonState.js` (`readJsonState`). The unit
//! tests below mirror `tests/unit/read-json-state.test.mjs`, plus
//! the remaining source branches.
//!
//! Caller boundary: the caller owns the filesystem, `JSON.parse`,
//! and the optional `isValid` check (which defaults to accepting
//! everything). It reads the file as UTF-8, parses it, validates
//! the value, and classifies the outcome as a [`StateReadAttempt`]:
//! a read error with code `ENOENT` is [`StateReadAttempt::Missing`],
//! a `SyntaxError` from parsing (or from `isValid`, which the
//! source calls inside the same `try`) is
//! [`StateReadAttempt::SyntaxError`], and every other error is
//! [`StateReadAttempt::OtherError`]. [`decide_state_read`] then
//! says what the source does next; for a corrupt file the caller
//! logs the message and copies the file aside with
//! `COPYFILE_EXCL` (a copy never replaces an earlier one) before
//! reading it as empty, and a failed copy propagates, so the caller
//! cannot save over a file it could not read.

/// How reading, parsing, and validating the state file went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateReadAttempt<T> {
    /// Parsed and accepted by `isValid`.
    Valid(T),
    /// Parsed, but `isValid` rejected the value.
    Invalid,
    /// The file does not exist (`ENOENT`).
    Missing,
    /// `JSON.parse` (or `isValid`) threw a `SyntaxError`.
    SyntaxError,
    /// Any other read or validation error.
    OtherError,
}

/// What `readJsonState` does with an attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateReadDecision<T> {
    /// Return the parsed value.
    ReturnValue(T),
    /// Return `undefined`: a missing file reads as empty.
    ReturnEmpty,
    /// A corrupt or invalid file: log `log_message`, copy the file
    /// to `backup_path` exclusively, then return `undefined`.
    BackupThenEmpty {
        log_message: String,
        backup_path: String,
    },
    /// Rethrow the error, so the caller cannot save over a file it
    /// could not read.
    PropagateError,
}

/// Decide an attempt's outcome. `now_ms` is the caller's
/// `Date.now()` for the backup name, taken only on the corrupt
/// path, as in the source.
pub fn decide_state_read<T>(
    attempt: StateReadAttempt<T>,
    file: &str,
    label: &str,
    now_ms: u64,
) -> StateReadDecision<T> {
    match attempt {
        StateReadAttempt::Valid(value) => StateReadDecision::ReturnValue(value),
        StateReadAttempt::Missing => StateReadDecision::ReturnEmpty,
        StateReadAttempt::Invalid | StateReadAttempt::SyntaxError => {
            StateReadDecision::BackupThenEmpty {
                log_message: format!("The saved {label} is corrupt, starting empty"),
                backup_path: format!("{file}.corrupt-{now_ms}"),
            }
        }
        StateReadAttempt::OtherError => StateReadDecision::PropagateError,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors "a missing state file reads as empty".
    #[test]
    fn a_missing_state_file_reads_as_empty() {
        assert_eq!(
            decide_state_read::<()>(StateReadAttempt::Missing, "state.json", "state", 123),
            StateReadDecision::ReturnEmpty
        );
    }

    // Mirrors "corrupt or invalid state is kept as a backup before
    // it reads as empty": truncated JSON is a SyntaxError, a parsed
    // value the validator rejects is Invalid, and both are copied
    // aside under a `.corrupt-` name before reading as empty.
    #[test]
    fn corrupt_or_invalid_state_is_backed_up_before_reading_as_empty() {
        for attempt in [StateReadAttempt::SyntaxError, StateReadAttempt::Invalid] {
            assert_eq!(
                decide_state_read::<()>(attempt, "truncated.json", "state", 123),
                StateReadDecision::BackupThenEmpty {
                    log_message: "The saved state is corrupt, starting empty".to_string(),
                    backup_path: "truncated.json.corrupt-123".to_string(),
                }
            );
        }
    }

    // Mirrors "a state file that cannot be read rejects, so callers
    // cannot save over it" (the EISDIR case).
    #[test]
    fn a_state_file_that_cannot_be_read_propagates() {
        assert_eq!(
            decide_state_read::<()>(StateReadAttempt::OtherError, "state.json", "state", 123),
            StateReadDecision::PropagateError
        );
    }

    #[test]
    fn a_valid_state_file_returns_its_value() {
        assert_eq!(
            decide_state_read(
                StateReadAttempt::Valid(vec![1, 2]),
                "state.json",
                "state",
                123
            ),
            StateReadDecision::ReturnValue(vec![1, 2])
        );
    }
}
