//! Pure decision parts of `src/datastores/androidRecordStorage.js`.
//!
//! Caller boundary: IndexedDB, the native record plugin, and JSON parsing
//! stay with the caller. It reports the parsed fields of each NeDB line;
//! `None` mirrors a missing or falsy JS field.

pub const LEGACY_DATABASE_NAME: &str = "NeDB";
pub const LEGACY_STORE_NAME: &str = "nedbdata";
pub const RECORDS_STORE_NAME: &str = "records";
pub const METADATA_STORE_NAME: &str = "metadata";
pub const IMPORTED_KEY: &str = "imported";
pub const IMPORTED_MARKER: &str = "imported";
pub const IMPORT_COMPLETE_MARKER: &str = "complete";

pub fn records_database_name(filename: &str) -> String {
    format!("opentubex-records-{filename}")
}

pub fn document_key(id: &str) -> String {
    format!("document:{id}")
}

pub fn index_key(field_name: &str) -> String {
    format!("index:{field_name}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyAction {
    PutDocument(String),
    DeleteDocument(String),
    PutIndex(String),
    DeleteIndex(String),
    Ignore,
}

/// How one parsed NeDB line applies to the record store. A document id
/// wins over index markers; `$$deleted` removes instead of storing.
pub fn apply_action(
    id: Option<&str>,
    deleted: bool,
    index_created_field: Option<&str>,
    index_removed_field: Option<&str>,
) -> ApplyAction {
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        return if deleted {
            ApplyAction::DeleteDocument(document_key(id))
        } else {
            ApplyAction::PutDocument(document_key(id))
        };
    }
    if let Some(field) = index_created_field.filter(|field| !field.is_empty()) {
        return ApplyAction::PutIndex(index_key(field));
    }
    if let Some(field) = index_removed_field.filter(|field| !field.is_empty()) {
        return ApplyAction::DeleteIndex(index_key(field));
    }
    ApplyAction::Ignore
}

/// Lines an append applies: non-empty lines only, each parsed by the
/// caller before any of them is written.
pub fn append_lines(contents: &str) -> Vec<&str> {
    contents
        .split('\n')
        .filter(|line| !line.is_empty())
        .collect()
}

/// Legacy import keeps lines that parse to a non-null value, recovering
/// valid records even when another line is corrupt.
pub fn importable_legacy_line(line: &str, parse_ok: bool, parsed_is_null: bool) -> bool {
    !line.is_empty() && parse_ok && !parsed_is_null
}

/// Shipped-record reads keep only lines that parse to a plain object.
pub fn shipped_record_line(parse_ok: bool, parsed_is_plain_object: bool) -> bool {
    parse_ok && parsed_is_plain_object
}

/// Stored records read back joined by newlines.
pub fn join_records(records: &[String]) -> String {
    records.join("\n")
}

/// Every line of the shipped copies: record database, then legacy file.
pub fn shipped_lines(records: Option<&str>, legacy_raw: Option<&str>) -> String {
    format!("{}\n{}", records.unwrap_or(""), legacy_raw.unwrap_or(""))
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                escaped.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => escaped.push(ch),
        }
    }
    escaped
}

/// NeDB lines that delete the documents, which record storage applies by
/// removing their records. Ends with a newline, even for no ids.
pub fn deletions(ids: &[&str]) -> String {
    let lines: Vec<String> = ids
        .iter()
        .map(|id| format!("{{\"$$deleted\":true,\"_id\":\"{}\"}}", json_escape(id)))
        .collect();
    format!("{}\n", lines.join("\n"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportPlan {
    /// Already imported and the legacy copy deleted.
    Done,
    /// Copy legacy lines in, mark imported, delete the legacy copy,
    /// then mark complete.
    ImportThenCleanLegacy,
    /// Import already marked; only the legacy cleanup remains.
    CleanLegacyOnly,
}

pub fn import_plan(imported_marker: Option<&str>) -> ImportPlan {
    match imported_marker {
        Some(IMPORT_COMPLETE_MARKER) => ImportPlan::Done,
        Some(_) => ImportPlan::CleanLegacyOnly,
        None => ImportPlan::ImportThenCleanLegacy,
    }
}

/// Whether opening a migration source would create it. With database
/// enumeration, an unlisted name is missing; without it, an upgrade
/// event means the probe created an empty database to roll back.
pub fn migration_source_missing(
    enumeration_available: bool,
    listed: bool,
    upgrade_triggered: bool,
) -> bool {
    if enumeration_available {
        !listed
    } else {
        upgrade_triggered
    }
}

/// The legacy database itself is deleted once its last file is gone.
pub fn delete_legacy_database(legacy_store_present: bool, remaining_files: usize) -> bool {
    !legacy_store_present || remaining_files == 0
}

/// Native storage imports the shipped contents only when uninitialized.
pub fn native_needs_import(initialized: bool) -> bool {
    !initialized
}

/// Unlink order for native storage: initialize first so the import
/// marker keeps shipped copies from being imported again, then delete
/// the shipped copies, then clear the native records.
pub const NATIVE_UNLINK_STEPS: [&str; 3] = ["initialize", "removeShippedCopies", "clearRecords"];

/// Removing documents clears the shipped copies first, so a failure
/// leaves the native records to select them again.
pub const NATIVE_REMOVE_STEPS: [&str; 2] = ["removeShippedRecords", "appendDeletions"];

/// Records are already compacted on every update, so crash-safe rewrite,
/// integrity, and parent-directory steps are no-ops and the file always
/// exists.
pub const EXISTS_ASYNC: bool = true;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_keys() {
        assert_eq!(
            records_database_name("history.db"),
            "opentubex-records-history.db"
        );
        assert_eq!(document_key("abc"), "document:abc");
        assert_eq!(index_key("videoId"), "index:videoId");
    }

    #[test]
    fn apply_actions() {
        assert_eq!(
            apply_action(Some("a"), false, None, None),
            ApplyAction::PutDocument("document:a".to_string())
        );
        assert_eq!(
            apply_action(Some("a"), true, Some("f"), None),
            ApplyAction::DeleteDocument("document:a".to_string())
        );
        assert_eq!(
            apply_action(None, false, Some("videoId"), None),
            ApplyAction::PutIndex("index:videoId".to_string())
        );
        assert_eq!(
            apply_action(Some(""), false, None, Some("videoId")),
            ApplyAction::DeleteIndex("index:videoId".to_string())
        );
        assert_eq!(apply_action(None, false, None, None), ApplyAction::Ignore);
    }

    #[test]
    fn line_filtering_and_joining() {
        assert_eq!(append_lines("a\n\nb\n"), ["a", "b"]);
        assert!(append_lines("").is_empty());
        assert!(importable_legacy_line("{}", true, false));
        assert!(!importable_legacy_line("", true, false));
        assert!(!importable_legacy_line("null", true, true));
        assert!(!importable_legacy_line("junk", false, false));
        assert!(shipped_record_line(true, true));
        assert!(!shipped_record_line(true, false));
        assert_eq!(join_records(&["a".to_string(), "b".to_string()]), "a\nb");
        assert_eq!(shipped_lines(Some("a"), Some("b")), "a\nb");
        assert_eq!(shipped_lines(None, None), "\n");
    }

    #[test]
    fn deletion_lines() {
        assert_eq!(
            deletions(&["a", "b"]),
            "{\"$$deleted\":true,\"_id\":\"a\"}\n{\"$$deleted\":true,\"_id\":\"b\"}\n"
        );
        assert_eq!(deletions(&[]), "\n");
        assert_eq!(
            deletions(&["a\"b\\c"]),
            "{\"$$deleted\":true,\"_id\":\"a\\\"b\\\\c\"}\n"
        );
    }

    #[test]
    fn import_and_migration_decisions() {
        assert_eq!(import_plan(None), ImportPlan::ImportThenCleanLegacy);
        assert_eq!(import_plan(Some("imported")), ImportPlan::CleanLegacyOnly);
        assert_eq!(import_plan(Some("complete")), ImportPlan::Done);
        assert!(migration_source_missing(true, false, false));
        assert!(!migration_source_missing(true, true, true));
        assert!(migration_source_missing(false, false, true));
        assert!(!migration_source_missing(false, false, false));
        assert!(delete_legacy_database(false, 5));
        assert!(delete_legacy_database(true, 0));
        assert!(!delete_legacy_database(true, 2));
        assert!(native_needs_import(false));
        assert!(!native_needs_import(true));
    }
}
