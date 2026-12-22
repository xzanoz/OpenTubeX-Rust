//! Port of `src/main/backupIpc.js`.
//!
//! Caller boundary: Electron IPC registration (`handleTrusted`), reading
//! the saved setting, showing the open-directory dialog, persisting the
//! chosen folder, and re-checking the scheduled backup stay with the
//! caller. This module only validates the archive request, builds the
//! dialog options, and decides what a dialog result means. Channel names
//! are inlined from `src/constants.js`. No JavaScript unit test covers
//! this file, so the tests below follow the branches of the source.

pub const CREATE_BACKUP_ARCHIVE_CHANNEL: &str = "create-backup-archive";
pub const CHOOSE_SCHEDULED_BACKUP_FOLDER_CHANNEL: &str = "choose-scheduled-backup-folder";

/// The setting the chosen folder is stored under.
pub const SCHEDULED_BACKUP_FOLDER_SETTING: &str = "scheduledBackupFolderPath";

/// The dialog properties, as in the original.
pub const DIALOG_PROPERTIES: [&str; 2] = ["openDirectory", "createDirectory"];

/// The `sections` argument as the caller received it: not an array at
/// all, or an array whose items may or may not be strings (`None` stands
/// for a non-string item).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionsArg {
    NotAnArray,
    Items(Vec<Option<String>>),
}

/// The `settings` argument as the caller received it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsArg {
    Undefined,
    Null,
    Array,
    Object,
    Other,
}

/// Validates a create-archive request exactly as the original: sections
/// must be an array of strings, and settings, when present, must be a
/// plain object (not `null`, not an array).
pub fn validate_backup_request(
    sections: &SectionsArg,
    settings: SettingsArg,
) -> Result<(), &'static str> {
    let sections_ok = match sections {
        SectionsArg::NotAnArray => false,
        SectionsArg::Items(items) => items.iter().all(Option::is_some),
    };
    let settings_ok = matches!(settings, SettingsArg::Undefined | SettingsArg::Object);
    if sections_ok && settings_ok {
        Ok(())
    } else {
        Err("Invalid backup sections or settings")
    }
}

/// The dialog's default path: the saved folder when there is one (an
/// empty string is falsy in the original), else the documents folder.
pub fn dialog_default_path<'a>(current_path: Option<&'a str>, documents_path: &'a str) -> &'a str {
    match current_path {
        Some(path) if !path.is_empty() => path,
        _ => documents_path,
    }
}

/// What a finished dialog means: nothing when it was canceled or picked
/// no folder, otherwise store the folder, re-check the scheduled backup,
/// and return the folder to the renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderChoice {
    Dismissed,
    Chosen(String),
}

pub fn folder_choice(canceled: bool, file_paths: &[String]) -> FolderChoice {
    match file_paths.first() {
        Some(path) if !canceled && !path.is_empty() => FolderChoice::Chosen(path.clone()),
        _ => FolderChoice::Dismissed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(items: &[Option<&str>]) -> SectionsArg {
        SectionsArg::Items(items.iter().map(|item| item.map(str::to_owned)).collect())
    }

    #[test]
    fn accepts_string_sections_with_absent_or_object_settings() {
        assert_eq!(
            validate_backup_request(&sections(&[Some("history")]), SettingsArg::Undefined),
            Ok(())
        );
        assert_eq!(
            validate_backup_request(&sections(&[]), SettingsArg::Object),
            Ok(())
        );
    }

    #[test]
    fn rejects_non_array_or_non_string_sections() {
        for bad in [SectionsArg::NotAnArray, sections(&[Some("a"), None])] {
            assert_eq!(
                validate_backup_request(&bad, SettingsArg::Undefined),
                Err("Invalid backup sections or settings")
            );
        }
    }

    #[test]
    fn rejects_null_array_and_primitive_settings() {
        for bad in [SettingsArg::Null, SettingsArg::Array, SettingsArg::Other] {
            assert_eq!(
                validate_backup_request(&sections(&[]), bad),
                Err("Invalid backup sections or settings")
            );
        }
    }

    #[test]
    fn dialog_defaults_to_saved_folder_else_documents() {
        assert_eq!(dialog_default_path(Some("/backups"), "/docs"), "/backups");
        assert_eq!(dialog_default_path(Some(""), "/docs"), "/docs");
        assert_eq!(dialog_default_path(None, "/docs"), "/docs");
    }

    #[test]
    fn canceled_or_empty_dialog_chooses_nothing() {
        assert_eq!(
            folder_choice(true, &["/backups".to_owned()]),
            FolderChoice::Dismissed
        );
        assert_eq!(folder_choice(false, &[]), FolderChoice::Dismissed);
        assert_eq!(
            folder_choice(false, &[String::new()]),
            FolderChoice::Dismissed
        );
        assert_eq!(
            folder_choice(false, &["/backups".to_owned(), "/other".to_owned()]),
            FolderChoice::Chosen("/backups".to_owned())
        );
    }
}
