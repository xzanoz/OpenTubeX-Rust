//! Port of `src/main/backupArchive.js`.
//!
//! Caller boundary: awaiting the datastores, running the two migrations,
//! spawning the `worker_threads` Worker, and settling the promise stay
//! with the caller. This module only fixes the order of those steps, the
//! `workerData` payload, and how the worker's first event settles the
//! request. The settings value is opaque here, as it is in the original.
//! No JavaScript unit test covers this file directly (it is exercised
//! through the backup reader/scheduled-backup tests), so the tests below
//! follow the branches of the source.

/// One step the caller performs, in the original's order: the archive is
/// created only after datastore initialization and both migrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupArchiveStep {
    WaitForDatastores,
    MigrateSettings,
    MigrateWatchStats,
    SpawnWorker,
}

pub const BACKUP_ARCHIVE_STEPS: [BackupArchiveStep; 4] = [
    BackupArchiveStep::WaitForDatastores,
    BackupArchiveStep::MigrateSettings,
    BackupArchiveStep::MigrateWatchStats,
    BackupArchiveStep::SpawnWorker,
];

/// The `workerData` handed to the backup worker. `None` sections/settings
/// mirror the original's `undefined`, meaning every section and the saved
/// settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupWorkerData<S> {
    pub profile_directory: String,
    pub sections: Option<Vec<String>>,
    pub settings: Option<S>,
}

pub fn backup_worker_data<S>(
    profile_directory: impl Into<String>,
    sections: Option<Vec<String>>,
    settings: Option<S>,
) -> BackupWorkerData<S> {
    BackupWorkerData {
        profile_directory: profile_directory.into(),
        sections,
        settings,
    }
}

/// The first worker event wins, as with the original's promise: a
/// `message` resolves with the archive, an `error` rejects with that
/// error, and an `exit` before either rejects with
/// [`backup_worker_exit_error`]. Later events change nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupWorkerOutcome<A, E> {
    Archive(A),
    WorkerError(E),
    ExitedWithoutArchive(i32),
}

pub fn settle_backup_worker<A, E>(
    current: Option<BackupWorkerOutcome<A, E>>,
    event: BackupWorkerOutcome<A, E>,
) -> Option<BackupWorkerOutcome<A, E>> {
    current.or(Some(event))
}

/// The rejection message for a worker that exits without returning an
/// archive; `code` is the worker's exit code.
pub fn backup_worker_exit_error(code: i32) -> String {
    format!("Backup worker exited without returning an archive ({code})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_run_datastores_then_migrations_then_worker() {
        assert_eq!(
            BACKUP_ARCHIVE_STEPS,
            [
                BackupArchiveStep::WaitForDatastores,
                BackupArchiveStep::MigrateSettings,
                BackupArchiveStep::MigrateWatchStats,
                BackupArchiveStep::SpawnWorker,
            ]
        );
    }

    #[test]
    fn worker_data_defaults_to_every_section_and_saved_settings() {
        let data: BackupWorkerData<&str> = backup_worker_data("/profile", None, None);
        assert_eq!(data.profile_directory, "/profile");
        assert_eq!(data.sections, None);
        assert_eq!(data.settings, None);

        let data = backup_worker_data(
            "/profile",
            Some(vec!["history".to_owned()]),
            Some("current"),
        );
        assert_eq!(data.sections, Some(vec!["history".to_owned()]));
        assert_eq!(data.settings, Some("current"));
    }

    #[test]
    fn first_worker_event_settles_and_later_events_are_ignored() {
        let settled = settle_backup_worker::<&str, &str>(None, BackupWorkerOutcome::Archive("zip"));
        assert_eq!(settled, Some(BackupWorkerOutcome::Archive("zip")));
        let settled = settle_backup_worker(settled, BackupWorkerOutcome::ExitedWithoutArchive(0));
        assert_eq!(settled, Some(BackupWorkerOutcome::Archive("zip")));

        let settled =
            settle_backup_worker::<&str, &str>(None, BackupWorkerOutcome::WorkerError("boom"));
        assert_eq!(
            settle_backup_worker(settled, BackupWorkerOutcome::Archive("zip")),
            Some(BackupWorkerOutcome::WorkerError("boom"))
        );
    }

    #[test]
    fn exit_without_archive_names_the_exit_code() {
        assert_eq!(
            backup_worker_exit_error(1),
            "Backup worker exited without returning an archive (1)"
        );
        assert_eq!(
            backup_worker_exit_error(0),
            "Backup worker exited without returning an archive (0)"
        );
    }
}
