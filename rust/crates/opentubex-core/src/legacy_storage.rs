//! The Apple TV legacy datastore stub, ported from
//! `src/tvos/stubs/legacyStorage.js`. The Apple TV app never stored NeDB
//! files, so its library has no legacy datastores to import. This stands
//! in for `src/datastores/androidStorage.js`.
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each export of the source instead.
//!
//! Caller boundary: the originals are asynchronous and resolve
//! immediately; these return the same values directly and the caller
//! wraps them in whatever future its datastore layer needs. Arguments
//! are accepted and ignored, exactly as in JavaScript.

/// Reads a legacy datafile: there is none, so it reads as empty.
pub fn read_file_async(_filename: &str) -> &'static str {
    ""
}

/// Reads the retained lines of a legacy datafile: there are none.
pub fn read_retained_async(_filename: &str) -> &'static str {
    ""
}

pub fn append_file_async(_filename: &str, _contents: &str) {}

pub fn unlink_async(_filename: &str) {}

pub fn remove_documents_async(_filename: &str, _ids: &[String]) {}

pub fn crash_safe_write_file_lines_async(_filename: &str, _lines: &[String]) {}

/// No legacy datafile exists on Apple TV.
pub fn exists_async(_filename: &str) -> bool {
    false
}

pub fn ensure_datafile_integrity_async(_filename: &str) {}

pub fn ensure_parent_directory_exists_async(_filename: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_empty_and_nothing_exists() {
        assert_eq!(read_file_async("subscriptions.db"), "");
        assert_eq!(read_retained_async("subscriptions.db"), "");
        assert!(!exists_async("subscriptions.db"));
        assert_eq!(read_file_async(""), "");
        assert!(!exists_async(""));
    }

    #[test]
    fn writes_and_removals_do_nothing() {
        // Each of these resolves without touching anything, whatever it
        // is given; a write does not make the file exist afterwards.
        append_file_async("subscriptions.db", "{\"_id\":\"one\"}\n");
        crash_safe_write_file_lines_async("subscriptions.db", &["{\"_id\":\"one\"}".to_string()]);
        remove_documents_async("subscriptions.db", &["one".to_string()]);
        unlink_async("subscriptions.db");
        ensure_datafile_integrity_async("subscriptions.db");
        ensure_parent_directory_exists_async("subscriptions.db");
        assert!(!exists_async("subscriptions.db"));
        assert_eq!(read_file_async("subscriptions.db"), "");
    }
}
