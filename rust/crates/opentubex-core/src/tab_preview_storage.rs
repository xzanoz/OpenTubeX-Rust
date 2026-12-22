//! Port of the pure decisions in `src/main/tabs/TabPreviewStorage.js`.
//!
//! Caller boundary: Electron paths, directory reads, file reads,
//! writes and unlinks, the atomic-write helper, file-name creation
//! and normalization (see `tab_preview_cache`), and logging stay
//! with the caller. This module owns what each storage operation
//! decides: which errors are silent, what a read yields, and which
//! file a preview or avatar write lands in. Normalized names and
//! reusability reach it already computed.

/// Directory under `userData` holding the preview files.
pub const TAB_PREVIEWS_DIRECTORY: &str = "tab-previews";

/// How a failed filesystem call is treated: a missing file or
/// directory (`ENOENT`) is expected and silent; anything else is
/// logged by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorTreatment {
    Silent,
    Log,
}

/// Classify an error by its `code`, as `error?.code !== 'ENOENT'`
/// does. A missing code logs, exactly as in the source.
pub fn error_treatment(code: Option<&str>) -> ErrorTreatment {
    if code == Some("ENOENT") {
        ErrorTreatment::Silent
    } else {
        ErrorTreatment::Log
    }
}

/// Outcome of reading the preview directory for the orphan prune:
/// on failure the prune deletes nothing and reports zero, logging
/// unless the directory simply does not exist yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PruneRead {
    Proceed,
    ReportZero(ErrorTreatment),
}

/// Decide the prune from the directory read's error code, if any.
pub fn prune_read(error_code: Option<Option<&str>>) -> PruneRead {
    match error_code {
        None => PruneRead::Proceed,
        Some(code) => PruneRead::ReportZero(error_treatment(code)),
    }
}

/// Whether one orphan unlink counts as deleted, and whether its
/// failure is logged. Success counts; any failure does not.
pub fn orphan_unlink(error_code: Option<Option<&str>>) -> (bool, Option<ErrorTreatment>) {
    match error_code {
        None => (true, None),
        Some(code) => (false, Some(error_treatment(code))),
    }
}

/// The prune's return value: how many orphans were deleted.
pub fn prune_count(deleted: &[bool]) -> usize {
    deleted.iter().filter(|done| **done).count()
}

/// A failed startup prune is logged and reports zero deleted; the
/// maintenance wait still ends so held writes proceed.
pub fn start_prune_failure() -> (usize, ErrorTreatment) {
    (0, ErrorTreatment::Log)
}

/// What `read` yields for a file that was read: its data URL, or
/// `None` for an empty file. An invalid name or a read error also
/// yields `None`, decided by the caller through `error_treatment`.
pub fn read_result(buffer_len: usize) -> Option<ReadOutcome> {
    if buffer_len > 0 {
        Some(ReadOutcome::DataUrl)
    } else {
        None
    }
}

/// The caller turns the buffer into this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOutcome {
    DataUrl,
}

/// Plan for `writePreview`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritePreviewPlan {
    /// The file name the call returns.
    pub file_name: Option<String>,
    /// Whether the buffer is written at all.
    pub write: bool,
    /// The previous file to remove after writing, when it differs.
    pub remove_previous: Option<String>,
}

/// Decide `writePreview` from the normalized previous name, whether
/// that name is reusable for the new bytes, the fresh name the
/// caller would create, and the buffer length (`None` for a null
/// buffer). An empty or missing buffer keeps the previous name and
/// writes nothing; old PNG entries get a new name when their bytes
/// become JPEG, which is what `previous_reusable` reports.
pub fn write_preview_plan(
    previous: Option<&str>,
    previous_reusable: bool,
    fresh_name: &str,
    buffer_len: Option<usize>,
) -> WritePreviewPlan {
    if buffer_len.is_none() || buffer_len == Some(0) {
        return WritePreviewPlan {
            file_name: previous.map(str::to_string),
            write: false,
            remove_previous: None,
        };
    }
    let file_name = if previous_reusable {
        previous.map(str::to_string)
    } else {
        Some(fresh_name.to_string())
    };
    let remove_previous = match (previous, file_name.as_deref()) {
        (Some(old), Some(new)) if old != new => Some(old.to_string()),
        _ => None,
    };
    WritePreviewPlan {
        file_name,
        write: true,
        remove_previous,
    }
}

/// Steps of the shared `write`, in order: wait for the startup
/// prune, create the directory recursively, then write atomically
/// through a temporary file so a failure cannot truncate a cached
/// image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteStep {
    AwaitMaintenance,
    CreateDirectoryRecursive,
    WriteAtomicallyViaTempFile,
}

/// The write steps every preview and avatar write follows.
pub const WRITE_STEPS: [WriteStep; 3] = [
    WriteStep::AwaitMaintenance,
    WriteStep::CreateDirectoryRecursive,
    WriteStep::WriteAtomicallyViaTempFile,
];

/// `writeAvatar` always writes, under the content-addressed name
/// the caller derives from the buffer, so tabs of the same channel
/// share one file. This returns that name unchanged.
pub fn write_avatar_file_name(content_addressed_name: &str) -> &str {
    content_addressed_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enoent_is_silent() {
        assert_eq!(error_treatment(Some("ENOENT")), ErrorTreatment::Silent);
        assert_eq!(error_treatment(Some("EACCES")), ErrorTreatment::Log);
        assert_eq!(error_treatment(Some("enoent")), ErrorTreatment::Log);
        assert_eq!(error_treatment(None), ErrorTreatment::Log);
    }

    #[test]
    fn prune_read_failure_reports_zero() {
        assert_eq!(prune_read(None), PruneRead::Proceed);
        assert_eq!(
            prune_read(Some(Some("ENOENT"))),
            PruneRead::ReportZero(ErrorTreatment::Silent)
        );
        assert_eq!(
            prune_read(Some(Some("EACCES"))),
            PruneRead::ReportZero(ErrorTreatment::Log)
        );
        assert_eq!(
            prune_read(Some(None)),
            PruneRead::ReportZero(ErrorTreatment::Log)
        );
    }

    #[test]
    fn prune_counts_only_deleted_orphans() {
        assert_eq!(prune_count(&[true, false, true]), 2);
        assert_eq!(prune_count(&[]), 0);
        assert_eq!(orphan_unlink(None), (true, None));
        assert_eq!(
            orphan_unlink(Some(Some("ENOENT"))),
            (false, Some(ErrorTreatment::Silent))
        );
        assert_eq!(start_prune_failure(), (0, ErrorTreatment::Log));
    }

    #[test]
    fn read_of_empty_file_is_none() {
        assert_eq!(read_result(0), None);
        assert_eq!(read_result(1), Some(ReadOutcome::DataUrl));
    }

    #[test]
    fn empty_or_missing_buffer_keeps_previous_name() {
        for buffer_len in [None, Some(0)] {
            let plan = write_preview_plan(Some("old.jpg"), true, "new.jpg", buffer_len);
            assert_eq!(plan.file_name.as_deref(), Some("old.jpg"));
            assert!(!plan.write);
            assert_eq!(plan.remove_previous, None);
        }
        let plan = write_preview_plan(None, false, "new.jpg", None);
        assert_eq!(plan.file_name, None);
        assert!(!plan.write);
    }

    #[test]
    fn reusable_name_is_kept_and_not_removed() {
        let plan = write_preview_plan(Some("keep.jpg"), true, "new.jpg", Some(10));
        assert_eq!(plan.file_name.as_deref(), Some("keep.jpg"));
        assert!(plan.write);
        assert_eq!(plan.remove_previous, None);
    }

    #[test]
    fn unreusable_name_is_replaced_and_old_removed() {
        let plan = write_preview_plan(Some("old.png"), false, "new.jpg", Some(10));
        assert_eq!(plan.file_name.as_deref(), Some("new.jpg"));
        assert!(plan.write);
        assert_eq!(plan.remove_previous.as_deref(), Some("old.png"));
    }

    #[test]
    fn no_previous_writes_fresh_without_removal() {
        let plan = write_preview_plan(None, false, "new.jpg", Some(1));
        assert_eq!(plan.file_name.as_deref(), Some("new.jpg"));
        assert!(plan.write);
        assert_eq!(plan.remove_previous, None);
    }

    #[test]
    fn avatar_name_and_write_steps() {
        assert_eq!(write_avatar_file_name("avatar-abc.jpg"), "avatar-abc.jpg");
        assert_eq!(WRITE_STEPS[0], WriteStep::AwaitMaintenance);
        assert_eq!(TAB_PREVIEWS_DIRECTORY, "tab-previews");
    }
}
