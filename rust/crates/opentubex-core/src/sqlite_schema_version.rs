//! Library schema version, ported from
//! `src/datastores/sqliteSchemaVersion.js`.
//!
//! Caller boundary: opening the database, reading its `user_version`
//! pragma, and any migration stay with the caller; this module only
//! carries the version this build reads and writes and how a stored
//! version compares to it. There is no JavaScript unit test for this
//! module; the tests below follow the source comment.

/// The library schema this version reads and writes.
pub const SCHEMA_VERSION: i64 = 1;

/// How a database's stored `user_version` compares to
/// [`SCHEMA_VERSION`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaVersionRelation {
    /// Stored below [`SCHEMA_VERSION`] (including a fresh database
    /// at 0): this build may migrate it up.
    Older,
    /// Stored exactly at [`SCHEMA_VERSION`].
    Current,
    /// Stored above [`SCHEMA_VERSION`]: it comes from a newer
    /// version and is left untouched.
    Newer,
}

/// Classifies a stored `user_version` against [`SCHEMA_VERSION`].
pub fn classify_schema_version(user_version: i64) -> SchemaVersionRelation {
    match user_version.cmp(&SCHEMA_VERSION) {
        std::cmp::Ordering::Less => SchemaVersionRelation::Older,
        std::cmp::Ordering::Equal => SchemaVersionRelation::Current,
        std::cmp::Ordering::Greater => SchemaVersionRelation::Newer,
    }
}

/// Whether a database must be left untouched because a newer version
/// wrote it.
pub fn leaves_database_untouched(user_version: i64) -> bool {
    classify_schema_version(user_version) == SchemaVersionRelation::Newer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_version_is_one() {
        assert_eq!(SCHEMA_VERSION, 1);
    }

    #[test]
    fn fresh_and_older_databases_are_older() {
        assert_eq!(classify_schema_version(0), SchemaVersionRelation::Older);
        assert!(!leaves_database_untouched(0));
    }

    #[test]
    fn current_version_is_current() {
        assert_eq!(
            classify_schema_version(SCHEMA_VERSION),
            SchemaVersionRelation::Current
        );
        assert!(!leaves_database_untouched(SCHEMA_VERSION));
    }

    #[test]
    fn newer_databases_are_left_untouched() {
        assert_eq!(classify_schema_version(2), SchemaVersionRelation::Newer);
        assert!(leaves_database_untouched(2));
        assert!(leaves_database_untouched(i64::MAX));
    }

    #[test]
    fn negative_versions_count_as_older() {
        assert_eq!(classify_schema_version(-1), SchemaVersionRelation::Older);
        assert!(!leaves_database_untouched(i64::MIN));
    }
}
