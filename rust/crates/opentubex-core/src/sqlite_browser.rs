//! Browser SQLite driver selection and worker protocol rules,
//! ported from `src/datastores/sqliteBrowser.js`.
//!
//! Caller boundary: the Web Worker, Capacitor plugin, library
//! handover locks, fetch, JSON parsing, and the datastore itself
//! stay with the caller. This module owns which driver family a
//! build uses, request queueing decisions, and result-shape
//! handling. Preserved quirks: iOS gets no native read/inspect
//! fast paths, preinspection is skipped on iOS, and a failed
//! preinspect batch degrades to per-open schema reads.

/// How long releasing the worker waits for pending operations.
pub const RELEASE_TIMEOUT_MS: u64 = 3000;
/// Grace delay before release starts watching for idle, so writes
/// that saving starts can arrive.
pub const RELEASE_GRACE_MS: u64 = 100;
/// Native plugin name.
pub const PLUGIN_NAME: &str = "LibraryDatabase";

/// Driver family for a build: native SQLite in Capacitor apps,
/// the WASM worker elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverFamily {
    Native,
    Worker,
}

pub fn driver_family(is_capacitor: bool) -> DriverFamily {
    if is_capacitor {
        DriverFamily::Native
    } else {
        DriverFamily::Worker
    }
}

/// Whether native drivers expose `read`/`inspect` fast paths:
/// everywhere except iOS.
pub fn native_fast_paths(is_ios: bool) -> bool {
    !is_ios
}

/// Whether batch preinspection exists: not on iOS, and only when
/// the plugin implements `inspectAll`.
pub fn preinspect_available(is_ios: bool, has_inspect_all: bool) -> bool {
    !is_ios && has_inspect_all
}

/// Names still needing preinspection, in request order.
pub fn preinspect_missing<'a>(names: &[&'a str], already: &[&str]) -> Vec<&'a str> {
    names
        .iter()
        .copied()
        .filter(|name| !already.contains(name))
        .collect()
}

/// How one datastore is inspected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectRoute {
    /// A preinspection is already in flight; take its result.
    Preinspected,
    /// Batch-inspect just this name.
    InspectAll,
    /// Single-name inspect.
    Inspect,
    /// No inspect support; open reads the schema itself.
    None,
}

pub fn inspect_route(
    has_preinspected: bool,
    has_inspect_all: bool,
    has_inspect: bool,
) -> InspectRoute {
    if has_preinspected {
        InspectRoute::Preinspected
    } else if has_inspect_all {
        InspectRoute::InspectAll
    } else if has_inspect {
        InspectRoute::Inspect
    } else {
        InspectRoute::None
    }
}

/// Shape of a native query result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadResultShape {
    /// Rows inline as a JSON string (small reads).
    InlineRows,
    /// Rows in a file to fetch, then release (large reads).
    FilePath,
}

pub fn read_result_shape(rows_is_string: bool) -> ReadResultShape {
    if rows_is_string {
        ReadResultShape::InlineRows
    } else {
        ReadResultShape::FilePath
    }
}

/// Error message when fetching a file result fails.
pub fn read_fetch_error(status: u16) -> String {
    format!("Unable to read library results: {status}")
}

/// What posting a worker request does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostAction {
    /// Worker running: send now.
    Send,
    /// Another tab holds the library: queue behind earlier requests.
    Queue,
    /// First request while waiting: queue and start waiting for
    /// the library to become available.
    QueueAndWait,
}

pub fn post_action(worker_running: bool, already_queued: bool) -> PostAction {
    if worker_running {
        PostAction::Send
    } else if already_queued {
        PostAction::Queue
    } else {
        PostAction::QueueAndWait
    }
}

/// Whether settling a request wakes idle waiters: only when it was
/// the last pending one.
pub fn wakes_idle_waiters(pending_after_settle: usize) -> bool {
    pending_after_settle == 0
}

/// Worker failure error message; the event message wins over its
/// type.
pub fn worker_failure_message(message: Option<&str>, event_type: &str) -> String {
    format!("Library worker failed: {}", message.unwrap_or(event_type))
}

/// Legacy NeDB filename for a datastore name.
pub fn legacy_filename(name: &str) -> String {
    format!("{name}.db")
}

/// Whether a legacy source is attached: unless the datastore is
/// one no NeDB version ever stored.
pub fn legacy_attached(legacy_option: Option<bool>) -> bool {
    legacy_option.unwrap_or(true)
}

/// Whether the legacy source exposes per-record removal: only in
/// the Capacitor apps, which keep one record per document.
pub fn legacy_record_removal(is_capacitor: bool) -> bool {
    is_capacitor
}

/// Whether a retained line is a usable record: the caller parses
/// JSON and reports whether it was an object carrying `_id`.
pub fn retained_record_kept(parsed_object_with_id: bool) -> bool {
    parsed_object_with_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driver_selection() {
        assert_eq!(driver_family(true), DriverFamily::Native);
        assert_eq!(driver_family(false), DriverFamily::Worker);
        assert!(native_fast_paths(false));
        assert!(!native_fast_paths(true));
        assert_eq!(PLUGIN_NAME, "LibraryDatabase");
    }

    #[test]
    fn preinspect_rules() {
        assert!(preinspect_available(false, true));
        assert!(!preinspect_available(true, true));
        assert!(!preinspect_available(false, false));
        assert_eq!(preinspect_missing(&["a", "b", "c"], &["b"]), vec!["a", "c"]);
        assert!(preinspect_missing(&["a"], &["a"]).is_empty());
    }

    #[test]
    fn inspect_routes() {
        assert_eq!(inspect_route(true, true, true), InspectRoute::Preinspected);
        assert_eq!(inspect_route(false, true, true), InspectRoute::InspectAll);
        assert_eq!(inspect_route(false, false, true), InspectRoute::Inspect);
        assert_eq!(inspect_route(false, false, false), InspectRoute::None);
    }

    #[test]
    fn read_shapes_and_errors() {
        assert_eq!(read_result_shape(true), ReadResultShape::InlineRows);
        assert_eq!(read_result_shape(false), ReadResultShape::FilePath);
        assert_eq!(read_fetch_error(500), "Unable to read library results: 500");
        assert_eq!(
            worker_failure_message(Some("boom"), "error"),
            "Library worker failed: boom"
        );
        assert_eq!(
            worker_failure_message(None, "messageerror"),
            "Library worker failed: messageerror"
        );
    }

    #[test]
    fn worker_queueing() {
        assert_eq!(post_action(true, false), PostAction::Send);
        assert_eq!(post_action(false, true), PostAction::Queue);
        assert_eq!(post_action(false, false), PostAction::QueueAndWait);
        assert!(wakes_idle_waiters(0));
        assert!(!wakes_idle_waiters(2));
        assert_eq!(RELEASE_TIMEOUT_MS, 3000);
        assert_eq!(RELEASE_GRACE_MS, 100);
    }

    #[test]
    fn legacy_source_rules() {
        assert_eq!(legacy_filename("history"), "history.db");
        assert!(legacy_attached(None));
        assert!(legacy_attached(Some(true)));
        assert!(!legacy_attached(Some(false)));
        assert!(legacy_record_removal(true));
        assert!(!legacy_record_removal(false));
        assert!(retained_record_kept(true));
        assert!(!retained_record_kept(false));
    }
}
