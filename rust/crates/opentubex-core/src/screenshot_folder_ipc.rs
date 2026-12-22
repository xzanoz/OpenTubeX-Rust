//! Port of `src/main/screenshotFolderIpc.js`.
//!
//! Caller boundary: Electron dialogs, settings reads/writes, filesystem
//! access checks and the actual file write stay with the caller. This
//! module decides the dialog default, whether a stored folder can be used
//! or must be re-prompted for, and whether a filename stays directly
//! inside the chosen directory. Paths are `/`-separated; the caller hands
//! in the platform-normalized directory (an absolute path from the dialog
//! or the setting).

/// The image-folder setting a chosen folder is saved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFolderSetting {
    #[default]
    ScreenshotFolderPath,
    ThumbnailFolderPath,
}

impl ImageFolderSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScreenshotFolderPath => "screenshotFolderPath",
            Self::ThumbnailFolderPath => "thumbnailFolderPath",
        }
    }
}

/// The dialog's starting folder: the current setting when it is a
/// non-empty string, otherwise the pictures folder.
pub fn dialog_default_path<'a>(current_path: Option<&'a str>, pictures_path: &'a str) -> &'a str {
    match current_path {
        Some(path) if !path.is_empty() => path,
        _ => pictures_path,
    }
}

/// What a finished folder dialog means. A dialog that was not cancelled
/// but returned no path saves `None`, as `result.filePaths[0]` is
/// `undefined` in JS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChooseFolderOutcome<'a> {
    Cancelled,
    Save {
        setting: ImageFolderSetting,
        path: Option<&'a str>,
    },
}

pub fn choose_folder_outcome<'a>(
    cancelled: bool,
    file_paths: &[&'a str],
    setting: ImageFolderSetting,
) -> ChooseFolderOutcome<'a> {
    if cancelled {
        ChooseFolderOutcome::Cancelled
    } else {
        ChooseFolderOutcome::Save {
            setting,
            path: file_paths.first().copied(),
        }
    }
}

/// A write request is only served for a string filename and an
/// `ArrayBuffer` payload; anything else is silently dropped.
pub fn is_valid_write_request(filename: Option<&str>, payload_is_array_buffer: bool) -> bool {
    filename.is_some() && payload_is_array_buffer
}

/// Whether the stored screenshot folder can be written to directly, or
/// the user must pick one first (unset, empty, or no longer writable,
/// e.g. settings copied from another machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryPlan<'a> {
    Use(&'a str),
    Prompt,
}

pub fn directory_plan(folder_path: Option<&str>, writable: bool) -> DirectoryPlan<'_> {
    match folder_path {
        Some(path) if !path.is_empty() && writable => DirectoryPlan::Use(path),
        _ => DirectoryPlan::Prompt,
    }
}

/// The folder picked at the prompt, or `None` when the prompt was
/// cancelled or returned an empty path; the write then reports `false`.
pub fn prompted_directory(directory: Option<&str>) -> Option<&str> {
    directory.filter(|path| !path.is_empty())
}

/// A filename that resolves directly inside the directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveLocation {
    pub file_path: String,
    pub basename: String,
}

fn normalize_segments(path: &str, absolute: bool) -> Vec<String> {
    let mut segments: Vec<String> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if segments.last().is_some_and(|last| last != "..") {
                    segments.pop();
                } else if !absolute {
                    segments.push(segment.to_string());
                }
            }
            _ => segments.push(segment.to_string()),
        }
    }
    segments
}

fn join_segments(absolute: bool, segments: &[String]) -> String {
    if absolute {
        format!("/{}", segments.join("/"))
    } else if segments.is_empty() {
        ".".to_string()
    } else {
        segments.join("/")
    }
}

/// `path.resolve(directory, filename)` guarded by
/// `path.dirname(filePath) === path.resolve(directory)`: only a plain
/// filename directly in the directory passes, so `sub/name.png`,
/// `../name.png` and absolute paths elsewhere are rejected, while an
/// absolute path directly in the directory passes as in JS.
pub fn save_location(directory: &str, filename: &str) -> Option<SaveLocation> {
    let directory_absolute = directory.starts_with('/');
    let directory_segments = normalize_segments(directory, directory_absolute);
    let (file_absolute, file_segments) = if filename.starts_with('/') {
        (true, normalize_segments(filename, true))
    } else {
        let joined = format!("{directory}/{filename}");
        (
            directory_absolute,
            normalize_segments(&joined, directory_absolute),
        )
    };
    let (basename, parent) = file_segments.split_last()?;
    if file_absolute != directory_absolute || parent != directory_segments.as_slice() {
        return None;
    }
    Some(SaveLocation {
        file_path: join_segments(file_absolute, &file_segments),
        basename: basename.clone(),
    })
}

/// The write's result: `true` once saved, and a generic error that does
/// not expose the real failure to the renderer.
pub fn write_result(saved: bool) -> Result<bool, &'static str> {
    if saved {
        Ok(true)
    } else {
        Err("Failed to save")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_defaults_to_pictures_without_a_current_folder() {
        assert_eq!(dialog_default_path(None, "/pics"), "/pics");
        assert_eq!(dialog_default_path(Some(""), "/pics"), "/pics");
        assert_eq!(dialog_default_path(Some("/shots"), "/pics"), "/shots");
    }

    #[test]
    fn cancelled_dialog_saves_nothing() {
        assert_eq!(
            choose_folder_outcome(true, &["/shots"], ImageFolderSetting::default()),
            ChooseFolderOutcome::Cancelled
        );
        assert_eq!(
            choose_folder_outcome(false, &[], ImageFolderSetting::ThumbnailFolderPath),
            ChooseFolderOutcome::Save {
                setting: ImageFolderSetting::ThumbnailFolderPath,
                path: None,
            }
        );
        assert_eq!(
            ImageFolderSetting::default().as_str(),
            "screenshotFolderPath"
        );
    }

    #[test]
    fn write_request_needs_a_name_and_a_buffer() {
        assert!(is_valid_write_request(Some("a.png"), true));
        assert!(is_valid_write_request(Some(""), true));
        assert!(!is_valid_write_request(None, true));
        assert!(!is_valid_write_request(Some("a.png"), false));
    }

    #[test]
    fn unwritable_or_unset_folder_prompts() {
        assert_eq!(
            directory_plan(Some("/shots"), true),
            DirectoryPlan::Use("/shots")
        );
        assert_eq!(directory_plan(Some("/shots"), false), DirectoryPlan::Prompt);
        assert_eq!(directory_plan(Some(""), true), DirectoryPlan::Prompt);
        assert_eq!(directory_plan(None, true), DirectoryPlan::Prompt);
        assert_eq!(prompted_directory(Some("/shots")), Some("/shots"));
        assert_eq!(prompted_directory(Some("")), None);
        assert_eq!(prompted_directory(None), None);
    }

    #[test]
    fn only_plain_filenames_stay_inside() {
        let location = save_location("/shots/", "a.png").unwrap();
        assert_eq!(location.file_path, "/shots/a.png");
        assert_eq!(location.basename, "a.png");
        assert_eq!(
            save_location("/shots", "./a.png").unwrap().file_path,
            "/shots/a.png"
        );
        assert_eq!(
            save_location("/shots", "/shots/a.png").unwrap().basename,
            "a.png"
        );
        assert_eq!(save_location("/", "a.png").unwrap().file_path, "/a.png");
        assert!(save_location("/shots", "sub/a.png").is_none());
        assert!(save_location("/shots", "../a.png").is_none());
        assert!(save_location("/shots", "/elsewhere/a.png").is_none());
        assert!(save_location("/shots", "").is_none());
        assert!(save_location("/shots", "..").is_none());
    }

    #[test]
    fn write_failures_are_generic() {
        assert_eq!(write_result(true), Ok(true));
        assert_eq!(write_result(false), Err("Failed to save"));
    }
}
