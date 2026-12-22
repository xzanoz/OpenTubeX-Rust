//! Port of `src/renderer/platform/files.js`.
//!
//! The caller owns the pickers themselves: the File System Access
//! dialogs, the `<input type=file>` element and its focus timeout, the
//! download link and its object URL, and the Android save bridge. This
//! module keeps the decisions around them: which route a platform
//! takes, how the accepted types are shaped for each picker, when a
//! cancel is not an error, and the download filename encoding. The
//! picker cases in `tests/unit/capacitor-file-save.test.mjs` (untyped
//! extensions on Capacitor, other imports keep filtering, a canceled
//! native save is not a save) are mirrored below, plus the source's
//! other branches.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesPlatform {
    Electron,
    Capacitor,
    Browser,
}

/// `process.env.IS_ELECTRON ? electron : IS_CAPACITOR ? capacitor : browser`.
pub fn files_platform(is_electron: bool, is_capacitor: bool) -> FilesPlatform {
    if is_electron {
        FilesPlatform::Electron
    } else if is_capacitor {
        FilesPlatform::Capacitor
    } else {
        FilesPlatform::Browser
    }
}

/// A well-known directory a picker can start in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartInDirectory {
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
}

impl StartInDirectory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Documents => "documents",
            Self::Downloads => "downloads",
            Self::Music => "music",
            Self::Pictures => "pictures",
            Self::Videos => "videos",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickRoute {
    FileSystemAccess,
    FileInput,
}

/// Electron always uses the File System Access API, Capacitor the file
/// input, and a browser whichever it supports.
pub fn pick_route(platform: FilesPlatform, has_show_open_file_picker: bool) -> PickRoute {
    match platform {
        FilesPlatform::Electron => PickRoute::FileSystemAccess,
        FilesPlatform::Capacitor => PickRoute::FileInput,
        FilesPlatform::Browser => {
            if has_show_open_file_picker {
                PickRoute::FileSystemAccess
            } else {
                PickRoute::FileInput
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveRoute {
    FileSystemAccess,
    DownloadLink,
    Android,
}

/// Electron saves through the save picker, Capacitor through the
/// Android bridge, and a browser without a save picker downloads.
pub fn save_route(platform: FilesPlatform, has_show_save_file_picker: bool) -> SaveRoute {
    match platform {
        FilesPlatform::Electron => SaveRoute::FileSystemAccess,
        FilesPlatform::Capacitor => SaveRoute::Android,
        FilesPlatform::Browser => {
            if has_show_save_file_picker {
                SaveRoute::FileSystemAccess
            } else {
                SaveRoute::DownloadLink
            }
        }
    }
}

/// Extensions by MIME type, as callers pass them: one extension or a
/// list of them per type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptedExtensions<'a> {
    One(&'a str),
    Many(&'a [&'a str]),
}

impl<'a> AcceptedExtensions<'a> {
    fn extensions(self) -> Vec<&'a str> {
        match self {
            Self::One(extension) => vec![extension],
            Self::Many(extensions) => extensions.to_vec(),
        }
    }
}

/// The `accept` map of a File System Access picker type: every MIME
/// type maps to a list of extensions, in the caller's order.
pub fn picker_accept(accepted_types: &[(&str, AcceptedExtensions)]) -> Vec<(String, Vec<String>)> {
    accepted_types
        .iter()
        .map(|(mime_type, extensions)| {
            (
                mime_type.to_string(),
                extensions
                    .extensions()
                    .iter()
                    .map(|extension| extension.to_string())
                    .collect(),
            )
        })
        .collect()
}

/// The `accept` map of the save picker: one MIME type, one extension.
pub fn save_picker_accept(mime_type: &str, extension: &str) -> Vec<(String, Vec<String>)> {
    vec![(mime_type.to_string(), vec![extension.to_string()])]
}

/// Extensions that mobile pickers cannot match, so they let the user
/// select any file.
pub const UNTYPED_PICKER_EXTENSIONS: [&str; 4] = [".db", ".opml", ".srt", ".vtt"];

/// The file input's `accept` attribute. On Capacitor, a type the
/// picker cannot match (`.db`, `.opml`, and on Android 8 subtitle
/// files) clears the filter entirely; importers still validate the
/// filename and contents. Otherwise the extensions join with commas.
pub fn file_input_accept(
    is_capacitor: bool,
    accepted_types: &[(&str, AcceptedExtensions)],
) -> String {
    let extensions: Vec<&str> = accepted_types
        .iter()
        .flat_map(|(_, extensions)| extensions.extensions())
        .collect();
    if is_capacitor
        && extensions
            .iter()
            .any(|extension| UNTYPED_PICKER_EXTENSIONS.contains(extension))
    {
        String::new()
    } else {
        extensions.join(",")
    }
}

/// `pickFile` over `pickFiles`: the first file, or `None` when the
/// picker was canceled. The caller passes `multiple: false`.
pub fn pick_one<T>(files: Vec<T>) -> Option<T> {
    files.into_iter().next()
}

/// A picker the user canceled (`AbortError`) is an empty result, not
/// an error; every other failure reaches the caller.
pub fn is_picker_cancel(error_name: &str) -> bool {
    error_name == "AbortError"
}

/// Expensive content is prepared only when it is needed: after the
/// save picker consumed the click, before the Android bridge or the
/// download. Ready content passes through untouched.
pub fn resolve_content<T>(content: Option<T>, prepare: impl FnOnce() -> T) -> T {
    content.unwrap_or_else(prepare)
}

/// The download link's filename: `encodeURIComponent`, which leaves
/// `A-Za-z0-9` and `-_.!~*'()` alone and percent-encodes the UTF-8
/// bytes of everything else.
pub fn download_file_name(file_name: &str) -> String {
    let mut encoded = String::with_capacity(file_name.len());
    for byte in file_name.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::AcceptedExtensions::{Many, One};
    use super::*;

    #[test]
    fn platform_prefers_electron_then_capacitor() {
        assert_eq!(files_platform(true, true), FilesPlatform::Electron);
        assert_eq!(files_platform(false, true), FilesPlatform::Capacitor);
        assert_eq!(files_platform(false, false), FilesPlatform::Browser);
    }

    #[test]
    fn start_in_directories_keep_their_names() {
        let names: Vec<&str> = [
            StartInDirectory::Desktop,
            StartInDirectory::Documents,
            StartInDirectory::Downloads,
            StartInDirectory::Music,
            StartInDirectory::Pictures,
            StartInDirectory::Videos,
        ]
        .iter()
        .map(|directory| directory.as_str())
        .collect();
        assert_eq!(
            names,
            [
                "desktop",
                "documents",
                "downloads",
                "music",
                "pictures",
                "videos"
            ]
        );
    }

    #[test]
    fn pick_and_save_routes_follow_the_platform() {
        assert_eq!(
            pick_route(FilesPlatform::Electron, false),
            PickRoute::FileSystemAccess
        );
        assert_eq!(
            pick_route(FilesPlatform::Capacitor, true),
            PickRoute::FileInput
        );
        assert_eq!(
            pick_route(FilesPlatform::Browser, true),
            PickRoute::FileSystemAccess
        );
        assert_eq!(
            pick_route(FilesPlatform::Browser, false),
            PickRoute::FileInput
        );
        assert_eq!(
            save_route(FilesPlatform::Electron, false),
            SaveRoute::FileSystemAccess
        );
        assert_eq!(
            save_route(FilesPlatform::Capacitor, true),
            SaveRoute::Android
        );
        assert_eq!(
            save_route(FilesPlatform::Browser, true),
            SaveRoute::FileSystemAccess
        );
        assert_eq!(
            save_route(FilesPlatform::Browser, false),
            SaveRoute::DownloadLink
        );
    }

    #[test]
    fn picker_accept_lists_every_extension() {
        let accepted = [
            ("application/x-freetube-db", One(".db")),
            ("application/xml", Many(&[".xml", ".opml"])),
        ];
        assert_eq!(
            picker_accept(&accepted),
            [
                (
                    "application/x-freetube-db".to_string(),
                    vec![".db".to_string()]
                ),
                (
                    "application/xml".to_string(),
                    vec![".xml".to_string(), ".opml".to_string()]
                ),
            ]
        );
        assert_eq!(
            save_picker_accept("image/png", ".png"),
            [("image/png".to_string(), vec![".png".to_string()])]
        );
    }

    #[test]
    fn capacitor_lets_untyped_extensions_select_any_file() {
        // Mirrors the capacitor-file-save picker cases.
        assert_eq!(
            file_input_accept(
                true,
                &[
                    ("application/x-freetube-db", One(".db")),
                    ("application/json", One(".json")),
                ]
            ),
            ""
        );
        assert_eq!(
            file_input_accept(
                true,
                &[
                    ("text/vtt", One(".vtt")),
                    ("application/x-subrip", One(".srt"))
                ]
            ),
            ""
        );
        assert_eq!(
            file_input_accept(true, &[("application/xml", Many(&[".xml", ".opml"]))]),
            ""
        );
        // Other imports keep filtering by their file types.
        assert_eq!(
            file_input_accept(
                true,
                &[
                    ("application/json", One(".json")),
                    ("application/zip", One(".zip")),
                ]
            ),
            ".json,.zip"
        );
        // Outside Capacitor the filter always stays.
        assert_eq!(
            file_input_accept(false, &[("application/x-freetube-db", One(".db"))]),
            ".db"
        );
        assert_eq!(file_input_accept(true, &[]), "");
    }

    #[test]
    fn pick_one_takes_the_first_or_none() {
        assert_eq!(pick_one(vec!["a", "b"]), Some("a"));
        assert_eq!(pick_one(Vec::<&str>::new()), None);
    }

    #[test]
    fn only_abort_is_a_cancel() {
        assert!(is_picker_cancel("AbortError"));
        assert!(!is_picker_cancel("NotAllowedError"));
        assert!(!is_picker_cancel(""));
    }

    #[test]
    fn deferred_content_is_prepared_once() {
        assert_eq!(
            resolve_content(Some("ready"), || panic!("not deferred")),
            "ready"
        );
        assert_eq!(resolve_content(None, || "prepared"), "prepared");
    }

    #[test]
    fn download_names_are_uri_encoded() {
        assert_eq!(download_file_name("backup.zip"), "backup.zip");
        assert_eq!(
            download_file_name("Screenshot ä.png"),
            "Screenshot%20%C3%A4.png"
        );
        assert_eq!(download_file_name("a/b?c#d"), "a%2Fb%3Fc%23d");
        assert_eq!(download_file_name("-_.!~*'()"), "-_.!~*'()");
    }
}
