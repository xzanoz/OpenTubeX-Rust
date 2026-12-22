//! Scheduled backup decisions, ported from
//! `src/main/scheduledBackups.js`.
//!
//! Caller boundary: the filesystem, archive creation, configuration
//! and status persistence, the clock, and random UUIDs stay with the
//! caller, as does the one-active-run scheduler shell. It passes the
//! configuration mapped by type (`enabled` is `true` only when it is
//! exactly `true`, the directory is `Some` only when it is a string,
//! with its absoluteness judged by the platform path rules) and
//! performs the returned decision. This module owns configuration
//! validity, when a backup is due or waiting, backup file naming and
//! recognition, stale temporary cleanup, and retention selection.

/// Milliseconds in a day.
pub const DAY_MS: i64 = 86_400_000;
/// How long a failed attempt waits before the next try.
pub const RETRY_INTERVAL_MS: i64 = 300_000;
/// Backup intervals the configuration accepts, in days.
pub const VALID_INTERVAL_DAYS: [i64; 3] = [1, 7, 30];
/// Smallest number of backups kept.
pub const MIN_KEEP_COUNT: i64 = 1;
/// Largest number of backups kept.
pub const MAX_KEEP_COUNT: i64 = 100;
/// Mode the temporary archive is written with, so only the owner can
/// read it.
pub const TEMPORARY_FILE_MODE: u32 = 0o600;
/// Error when the destination exists but is not a folder. A missing
/// folder is an error too, so an unmounted drive never redirects
/// backups locally.
pub const NOT_A_FOLDER_ERROR: &str = "Backup destination is not a folder";

/// The scheduler configuration, mapped by type by the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackupConfiguration<'a> {
    pub enabled: bool,
    pub directory: Option<&'a str>,
    pub directory_is_absolute: bool,
    pub interval_days: Option<f64>,
    pub keep_count: Option<f64>,
}

fn valid_keep_count(keep_count: Option<f64>) -> bool {
    match keep_count {
        Some(count) => {
            count.fract() == 0.0 && count >= MIN_KEEP_COUNT as f64 && count <= MAX_KEEP_COUNT as f64
        }
        None => false,
    }
}

/// Whether a run may proceed at all: enabled, an absolute directory,
/// a listed interval, and an integer keep count in range.
pub fn is_valid_configuration(configuration: &BackupConfiguration<'_>) -> bool {
    configuration.enabled
        && configuration.directory.is_some()
        && configuration.directory_is_absolute
        && match configuration.interval_days {
            Some(interval) => VALID_INTERVAL_DAYS
                .iter()
                .any(|valid| interval == *valid as f64),
            None => false,
        }
        && valid_keep_count(configuration.keep_count)
}

/// Whether the configuration still points at the folder a run started
/// with, checked after creating the archive and again after writing
/// it, so a folder switch cancels instead of committing.
pub fn configuration_is_current(enabled: bool, directory: Option<&str>, expected: &str) -> bool {
    enabled && directory == Some(expected)
}

/// Whether retention may delete: the configuration still points at
/// the same folder and its keep count is still valid. The interval
/// is not rechecked here, matching the source.
pub fn retention_is_current(
    enabled: bool,
    directory: Option<&str>,
    expected: &str,
    keep_count: Option<f64>,
) -> bool {
    configuration_is_current(enabled, directory, expected) && valid_keep_count(keep_count)
}

/// `isRecent`: a finite time at or before now, and strictly after
/// `duration` ago. A future time is never recent.
pub fn is_recent(at: Option<f64>, timestamp: i64, duration_ms: i64) -> bool {
    match at {
        Some(at) => {
            at.is_finite() && at <= timestamp as f64 && at > (timestamp - duration_ms) as f64
        }
        None => false,
    }
}

/// The stored status for the configured folder, mapped by type.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackupStatus {
    pub error: bool,
    pub last_backup_at: Option<f64>,
    pub last_attempt_at: Option<f64>,
}

/// The in-memory retry left by a status save that failed. Only one
/// folder's status is cached; a restart or folder switch during a
/// persistence failure can create an extra archive, and normal
/// retention still applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalRetry {
    /// Whether the retry belongs to the configured folder.
    pub same_directory: bool,
    pub at: f64,
    /// Whether it carries a committed status (the backup itself
    /// succeeded and only saving its status failed).
    pub has_committed_status: bool,
}

/// What one scheduler tick does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickDecision {
    /// Configuration invalid; do nothing.
    SkipInvalidConfiguration,
    /// A status save failed recently; wait out the retry interval.
    WaitForStatusRetry,
    /// The archive is already committed and recent; retry only
    /// saving its status until the next backup is due.
    RetryCommittedStatus,
    /// A recent backup exists and its status is saved; nothing to do.
    AlreadyBackedUp,
    /// The last attempt failed recently; wait out the retry interval.
    WaitForAttemptRetry,
    /// Create, write, commit, and retain a new backup.
    RunBackup,
}

/// The decision at the start of `run`. `status` is the retry's
/// committed status when there is one, otherwise the stored status
/// for this folder, otherwise empty; the caller picks it the same
/// way. `interval_days` is the validated interval.
pub fn tick_decision(
    configuration: &BackupConfiguration<'_>,
    status: &BackupStatus,
    retry: Option<&LocalRetry>,
    timestamp: i64,
) -> TickDecision {
    if !is_valid_configuration(configuration) {
        return TickDecision::SkipInvalidConfiguration;
    }
    let retry = retry.filter(|retry| retry.same_directory);
    if let Some(retry) = retry {
        if is_recent(Some(retry.at), timestamp, RETRY_INTERVAL_MS) {
            return TickDecision::WaitForStatusRetry;
        }
    }
    let interval_ms = configuration.interval_days.unwrap_or(1.0) as i64 * DAY_MS;
    if !status.error && is_recent(status.last_backup_at, timestamp, interval_ms) {
        return match retry {
            Some(retry) if retry.has_committed_status => TickDecision::RetryCommittedStatus,
            _ => TickDecision::AlreadyBackedUp,
        };
    }
    if is_recent(status.last_attempt_at, timestamp, RETRY_INTERVAL_MS) {
        return TickDecision::WaitForAttemptRetry;
    }
    TickDecision::RunBackup
}

/// `opentubex-scheduled-backup-<ISO time>-<uuid>.zip`, with the ISO
/// time's `:` and `.` replaced by `-`. The caller supplies
/// `new Date(timestamp).toISOString()` and a random UUID.
pub fn backup_filename(iso_timestamp: &str, uuid: &str) -> String {
    let stamp: String = iso_timestamp
        .chars()
        .map(|character| match character {
            ':' | '.' => '-',
            other => other,
        })
        .collect();
    format!("opentubex-scheduled-backup-{stamp}-{uuid}.zip")
}

/// The temporary name a backup is written under before the rename
/// that commits it.
pub fn temporary_filename(filename: &str) -> String {
    format!(".{filename}.tmp")
}

/// Whether a name matches the backup filename pattern: the prefix, a
/// `YYYY-MM-DDTHH-MM-SS-mmmZ` stamp, 36 lowercase hex or hyphen
/// characters, and `.zip`. Digit groups are not range-checked,
/// matching the regular expression.
pub fn is_backup_filename(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("opentubex-scheduled-backup-") else {
        return false;
    };
    let Some(rest) = rest.strip_suffix(".zip") else {
        return false;
    };
    let bytes = rest.as_bytes();
    // 24 stamp characters, a hyphen, then 36 UUID characters.
    if bytes.len() != 24 + 1 + 36 || bytes[24] != b'-' {
        return false;
    }
    let stamp = &bytes[..24];
    let digit = |index: usize| stamp[index].is_ascii_digit();
    let digits = |range: std::ops::Range<usize>| range.into_iter().all(digit);
    digits(0..4)
        && stamp[4] == b'-'
        && digits(5..7)
        && stamp[7] == b'-'
        && digits(8..10)
        && stamp[10] == b'T'
        && digits(11..13)
        && stamp[13] == b'-'
        && digits(14..16)
        && stamp[16] == b'-'
        && digits(17..19)
        && stamp[19] == b'-'
        && digits(20..23)
        && stamp[23] == b'Z'
        && bytes[25..]
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte) || *byte == b'-')
}

/// Whether a directory entry is a stale temporary archive to remove
/// before a run: a file named like a temporary backup whose
/// modification time is in the future or at least a day old.
pub fn is_stale_temporary(name: &str, is_file: bool, modified_at: f64, timestamp: i64) -> bool {
    if !is_file {
        return false;
    }
    let Some(inner) = name
        .strip_prefix('.')
        .and_then(|name| name.strip_suffix(".tmp"))
    else {
        return false;
    };
    if !is_backup_filename(inner) {
        return false;
    }
    modified_at > timestamp as f64 || timestamp as f64 - modified_at >= DAY_MS as f64
}

/// Which older backups retention deletes after a new one commits:
/// backup files other than the new one, newest name first, keeping
/// `keep_count - 1` of them beside the new archive. The new archive
/// is kept even if older backups were named with an incorrect future
/// clock. `keep_count` is the validated count.
pub fn retention_deletions(
    entries: &[(&str, bool)],
    new_filename: &str,
    keep_count: i64,
) -> Vec<String> {
    let mut files: Vec<&str> = entries
        .iter()
        .filter(|(name, is_file)| *name != new_filename && *is_file && is_backup_filename(name))
        .map(|(name, _)| *name)
        .collect();
    files.sort_unstable();
    files.reverse();
    let keep = (keep_count - 1).max(0) as usize;
    files.into_iter().skip(keep).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configuration() -> BackupConfiguration<'static> {
        BackupConfiguration {
            enabled: true,
            directory: Some("/backups"),
            directory_is_absolute: true,
            interval_days: Some(7.0),
            keep_count: Some(3.0),
        }
    }

    const NAME: &str =
        "opentubex-scheduled-backup-2026-12-22T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip";

    #[test]
    fn configuration_needs_every_field_valid() {
        assert!(is_valid_configuration(&configuration()));
        let mut invalid = configuration();
        invalid.enabled = false;
        assert!(!is_valid_configuration(&invalid));
        invalid = configuration();
        invalid.directory = None;
        assert!(!is_valid_configuration(&invalid));
        invalid = configuration();
        invalid.directory_is_absolute = false;
        assert!(!is_valid_configuration(&invalid));
        for interval in [None, Some(0.0), Some(2.0), Some(7.5)] {
            invalid = configuration();
            invalid.interval_days = interval;
            assert!(!is_valid_configuration(&invalid), "{interval:?}");
        }
        for keep in [None, Some(0.0), Some(101.0), Some(2.5)] {
            invalid = configuration();
            invalid.keep_count = keep;
            assert!(!is_valid_configuration(&invalid), "{keep:?}");
        }
        invalid = configuration();
        invalid.keep_count = Some(100.0);
        assert!(is_valid_configuration(&invalid));
    }

    #[test]
    fn recent_is_finite_not_future_and_strictly_inside() {
        assert!(is_recent(Some(1_000.0), 1_000, 100));
        assert!(is_recent(Some(901.0), 1_000, 100));
        assert!(!is_recent(Some(900.0), 1_000, 100));
        assert!(!is_recent(Some(1_001.0), 1_000, 100));
        assert!(!is_recent(Some(f64::INFINITY), 1_000, 100));
        assert!(!is_recent(None, 1_000, 100));
    }

    #[test]
    fn tick_waits_retries_and_runs_in_source_order() {
        let now = 100 * DAY_MS;
        let fresh = BackupStatus::default();
        assert_eq!(
            tick_decision(&configuration(), &fresh, None, now),
            TickDecision::RunBackup
        );
        let recent_backup = BackupStatus {
            last_backup_at: Some((now - DAY_MS) as f64),
            ..BackupStatus::default()
        };
        assert_eq!(
            tick_decision(&configuration(), &recent_backup, None, now),
            TickDecision::AlreadyBackedUp
        );
        // An errored status does not count as backed up, but its
        // recent attempt still waits.
        let errored = BackupStatus {
            error: true,
            last_attempt_at: Some((now - 1_000) as f64),
            ..recent_backup
        };
        assert_eq!(
            tick_decision(&configuration(), &errored, None, now),
            TickDecision::WaitForAttemptRetry
        );
        let retry = LocalRetry {
            same_directory: true,
            at: (now - 1_000) as f64,
            has_committed_status: true,
        };
        assert_eq!(
            tick_decision(&configuration(), &recent_backup, Some(&retry), now),
            TickDecision::WaitForStatusRetry
        );
        let old_retry = LocalRetry {
            at: (now - RETRY_INTERVAL_MS) as f64,
            ..retry
        };
        assert_eq!(
            tick_decision(&configuration(), &recent_backup, Some(&old_retry), now),
            TickDecision::RetryCommittedStatus
        );
        // Another folder's retry is ignored.
        let other = LocalRetry {
            same_directory: false,
            ..retry
        };
        assert_eq!(
            tick_decision(&configuration(), &recent_backup, Some(&other), now),
            TickDecision::AlreadyBackedUp
        );
        let mut disabled = configuration();
        disabled.enabled = false;
        assert_eq!(
            tick_decision(&disabled, &fresh, None, now),
            TickDecision::SkipInvalidConfiguration
        );
    }

    #[test]
    fn filenames_round_trip_and_reject_near_misses() {
        assert_eq!(
            backup_filename(
                "2026-12-22T01:02:03.004Z",
                "123e4567-e89b-12d3-a456-426614174000"
            ),
            NAME
        );
        assert!(is_backup_filename(NAME));
        assert_eq!(temporary_filename(NAME), format!(".{NAME}.tmp"));
        for invalid in [
            "opentubex-scheduled-backup-2026-12-22T01-02-03-004Z.zip",
            "opentubex-scheduled-backup-2026/12/22T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip",
            "opentubex-scheduled-backup-2026-12-22T01-02-03-004Z-123E4567-E89B-12D3-A456-426614174000.zip",
            "other-2026-12-22T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip",
        ] {
            assert!(!is_backup_filename(invalid), "{invalid}");
        }
        // Digit groups are not range-checked.
        assert!(is_backup_filename(
            "opentubex-scheduled-backup-9999-99-99T99-99-99-999Z-------------------------------------.zip"
        ));
    }

    #[test]
    fn stale_temporaries_are_future_or_a_day_old() {
        let temporary = temporary_filename(NAME);
        let now = 10 * DAY_MS;
        assert!(is_stale_temporary(&temporary, true, (now + 1) as f64, now));
        assert!(is_stale_temporary(
            &temporary,
            true,
            (now - DAY_MS) as f64,
            now
        ));
        assert!(!is_stale_temporary(
            &temporary,
            true,
            (now - DAY_MS + 1) as f64,
            now
        ));
        assert!(!is_stale_temporary(&temporary, false, 0.0, now));
        assert!(!is_stale_temporary(NAME, true, 0.0, now));
        assert!(!is_stale_temporary(".notes.tmp", true, 0.0, now));
    }

    #[test]
    fn retention_keeps_the_new_archive_and_newest_others() {
        let older = "opentubex-scheduled-backup-2026-12-20T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip";
        let oldest = "opentubex-scheduled-backup-2026-12-19T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip";
        let future = "opentubex-scheduled-backup-2027-01-01T01-02-03-004Z-123e4567-e89b-12d3-a456-426614174000.zip";
        let entries = [
            (oldest, true),
            (NAME, true),
            ("notes.txt", true),
            (older, true),
            (future, false),
        ];
        assert_eq!(retention_deletions(&entries, NAME, 2), [oldest]);
        assert_eq!(retention_deletions(&entries, NAME, 1), [older, oldest]);
        assert!(retention_deletions(&entries, NAME, 100).is_empty());
        assert!(configuration_is_current(true, Some("/backups"), "/backups"));
        assert!(!configuration_is_current(true, Some("/else"), "/backups"));
        assert!(!retention_is_current(
            true,
            Some("/backups"),
            "/backups",
            Some(0.0)
        ));
        assert!(retention_is_current(
            true,
            Some("/backups"),
            "/backups",
            Some(3.0)
        ));
    }
}
