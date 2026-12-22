//! Port of the pure decisions in `src/renderer/tabs/capacitorTabImageStorage.js`.
//!
//! Caller boundary: the Capacitor Filesystem plugin (directory, UTF-8
//! encoding, recursive writes), JSON parsing, the serializing promise
//! queue that keeps a removal from racing an earlier write, and warning
//! logs stay with the caller. This module decides names, paths, which
//! listed files count, and whether a stored entry is kept or deleted as
//! damaged.

/// Folder inside the caller's `Directory.LibraryNoCloud`, kept out of
/// the cache directory and out of iCloud backups.
pub const FOLDER: &str = "tab-previews";
/// The error code both native plugins use for a missing file or folder.
pub const MISSING_ERROR_CODE: &str = "OS-PLUG-FILE-0008";

/// `/^[\w-]+$/`: word characters (ASCII letters, digits, `_`) and `-`,
/// at least one.
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The stored file for a name, valid or not, as in the source.
pub fn file_path(name: &str) -> String {
    format!("{FOLDER}/{name}.json")
}

/// Writing an invalid name is a silent no-op: `None` means do nothing.
pub fn write_path(name: &str) -> Option<String> {
    is_valid_name(name).then(|| file_path(name))
}

/// Removing an invalid name is likewise a silent no-op.
pub fn remove_path(name: &str) -> Option<String> {
    is_valid_name(name).then(|| file_path(name))
}

/// Whether an error (by its `code`, `None` when it has none) means the
/// file or folder is missing, which callers treat as an empty cache
/// rather than a failure.
pub fn is_missing_error(code: Option<&str>) -> bool {
    code == Some(MISSING_ERROR_CODE)
}

/// One entry of a folder listing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListedFile<'a> {
    pub name: &'a str,
    /// The plugin's `type` was `'directory'`.
    pub is_directory: bool,
    /// `None` mirrors a missing or falsy `size`.
    pub size: Option<f64>,
}

/// The files that count as stored images: not directories, `.json`
/// names (case-sensitive, as `endsWith` is).
pub fn stored_files<'a>(files: &[ListedFile<'a>]) -> Vec<ListedFile<'a>> {
    files
        .iter()
        .copied()
        .filter(|file| !file.is_directory && file.name.ends_with(".json"))
        .collect()
}

/// Total size of the stored files. A missing, zero or `NaN` size adds
/// nothing (`file.size || 0`); a negative size is kept as is.
pub fn stored_files_size(files: &[ListedFile<'_>]) -> f64 {
    stored_files(files)
        .iter()
        .map(|file| match file.size {
            Some(size) if size != 0.0 && !size.is_nan() => size,
            _ => 0.0,
        })
        .sum()
}

/// The entry name of a stored file: its name without `.json`.
pub fn entry_name(file_name: &str) -> &str {
    file_name.strip_suffix(".json").unwrap_or(file_name)
}

/// What reading one stored file decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadDecision {
    /// The name does not start with the requested prefix; not even read.
    Skip,
    /// A usable entry: keep it under its name.
    Keep,
    /// No usable image (unparseable, missing, or not a `data:image/`
    /// URL). A damaged file never becomes valid, so it is deleted.
    DeleteDamaged,
}

/// The decision for one stored file. `image` is the entry's `image`
/// when it parsed as an object with a string image, else `None`.
pub fn read_decision(name: &str, prefix: &str, image: Option<&str>) -> ReadDecision {
    if !name.starts_with(prefix) {
        return ReadDecision::Skip;
    }
    match image {
        Some(image) if image.starts_with("data:image/") => ReadDecision::Keep,
        _ => ReadDecision::DeleteDamaged,
    }
}

/// The path to delete when removing every stored file with a prefix, or
/// `None` to leave this one. Unlike reading, the prefix is matched
/// against the full file name, extension included.
pub fn remove_by_prefix_path(file_name: &str, prefix: &str) -> Option<String> {
    file_name
        .starts_with(prefix)
        .then(|| format!("{FOLDER}/{file_name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_word_characters_and_dashes() {
        for name in ["preview-tab", "avatar_channel-UCabc123", "a", "9-_"] {
            assert!(is_valid_name(name), "{name}");
        }
        for name in ["", "a/b", "a.json", "a b", "café", "a+b", ".."] {
            assert!(!is_valid_name(name), "{name}");
        }
    }

    #[test]
    fn invalid_names_write_and_remove_nothing() {
        assert_eq!(file_path("preview-tab"), "tab-previews/preview-tab.json");
        assert_eq!(
            write_path("preview-tab").as_deref(),
            Some("tab-previews/preview-tab.json")
        );
        assert_eq!(write_path("../escape"), None);
        assert_eq!(remove_path(""), None);
        assert_eq!(
            remove_path("avatar-x").as_deref(),
            Some("tab-previews/avatar-x.json")
        );
    }

    #[test]
    fn only_the_plugin_code_means_missing() {
        assert!(is_missing_error(Some("OS-PLUG-FILE-0008")));
        assert!(!is_missing_error(Some("OS-PLUG-FILE-0009")));
        assert!(!is_missing_error(Some("")));
        assert!(!is_missing_error(None));
    }

    #[test]
    fn stored_files_skip_directories_and_other_extensions() {
        let files = [
            ListedFile {
                name: "a.json",
                is_directory: false,
                size: Some(10.0),
            },
            ListedFile {
                name: "b.json",
                is_directory: true,
                size: Some(99.0),
            },
            ListedFile {
                name: "c.JSON",
                is_directory: false,
                size: Some(99.0),
            },
            ListedFile {
                name: "d.txt",
                is_directory: false,
                size: Some(99.0),
            },
            ListedFile {
                name: ".json",
                is_directory: false,
                size: None,
            },
        ];
        let stored = stored_files(&files);
        let names: Vec<_> = stored.iter().map(|file| file.name).collect();
        assert_eq!(names, ["a.json", ".json"]);
        assert_eq!(entry_name("a.json"), "a");
        assert_eq!(entry_name(".json"), "");
    }

    #[test]
    fn size_treats_falsy_sizes_as_zero() {
        let files = [
            ListedFile {
                name: "a.json",
                is_directory: false,
                size: Some(10.5),
            },
            ListedFile {
                name: "b.json",
                is_directory: false,
                size: None,
            },
            ListedFile {
                name: "c.json",
                is_directory: false,
                size: Some(0.0),
            },
            ListedFile {
                name: "d.json",
                is_directory: false,
                size: Some(f64::NAN),
            },
            ListedFile {
                name: "e.json",
                is_directory: false,
                size: Some(-2.0),
            },
            ListedFile {
                name: "f.txt",
                is_directory: false,
                size: Some(100.0),
            },
        ];
        assert_eq!(stored_files_size(&files), 8.5);
        assert_eq!(stored_files_size(&[]), 0.0);
    }

    #[test]
    fn reading_keeps_only_data_image_entries_with_the_prefix() {
        assert_eq!(
            read_decision("preview-a", "preview-", Some("data:image/jpeg;base64,x")),
            ReadDecision::Keep
        );
        assert_eq!(
            read_decision("avatar-a", "preview-", Some("data:image/jpeg;base64,x")),
            ReadDecision::Skip
        );
        // An empty prefix matches everything.
        assert_eq!(
            read_decision("anything", "", Some("data:image/png;base64,x")),
            ReadDecision::Keep
        );
        for image in [
            None,
            Some(""),
            Some("data:image"),
            Some("https://x/y.png"),
            Some("data:text/plain,x"),
        ] {
            assert_eq!(
                read_decision("preview-a", "preview-", image),
                ReadDecision::DeleteDamaged,
                "{image:?}"
            );
        }
    }

    #[test]
    fn removing_by_prefix_matches_the_full_file_name() {
        assert_eq!(
            remove_by_prefix_path("preview-a.json", "preview-").as_deref(),
            Some("tab-previews/preview-a.json")
        );
        assert_eq!(remove_by_prefix_path("avatar-a.json", "preview-"), None);
        assert_eq!(
            remove_by_prefix_path("avatar-a.json", "").as_deref(),
            Some("tab-previews/avatar-a.json")
        );
    }
}
