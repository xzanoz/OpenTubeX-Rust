//! Port of `src/renderer/helpers/translation/modelStorage.js`.
//!
//! Caller boundary: the origin private file system directory handles
//! and `readInfo` from `modelFiles.js` stay with the caller, which
//! walks the directory requests below, reads each entry's info, and
//! removes entries. Downloaded models live in the origin private file
//! system, which the app, the mobile WebViews, and the web build all
//! have, and which the translation worker can write without going
//! through the main process. A size the caller could not read as a
//! number is `None`, mirroring `Number(file?.size) || 0`. There is no
//! direct JavaScript unit test for this module; the tests below follow
//! the branches of the source.

/// The root directory of everything translation downloads.
pub const ROOT_DIRECTORY: &str = "translation";
/// The directory holding one subdirectory per downloaded model.
pub const MODELS_DIRECTORY: &str = "models";
/// The directory holding the downloaded engine.
pub const ENGINE_DIRECTORY: &str = "engine";

/// A directory to open under the origin private file system root, as
/// path segments, with whether each level is created on the way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryRequest {
    pub path: Vec<String>,
    pub create: bool,
}

fn request(path: &[&str], create: bool) -> DirectoryRequest {
    DirectoryRequest {
        path: path.iter().map(|segment| segment.to_string()).collect(),
        create,
    }
}

/// The models directory; the root is opened with the same `create`.
pub fn get_models_directory(create: bool) -> DirectoryRequest {
    request(&[ROOT_DIRECTORY, MODELS_DIRECTORY], create)
}

/// One model's directory, by its direction key such as `de-en`.
pub fn get_model_directory(key: &str, create: bool) -> DirectoryRequest {
    request(&[ROOT_DIRECTORY, MODELS_DIRECTORY, key], create)
}

/// The engine directory, always created.
pub fn get_engine_directory() -> DirectoryRequest {
    request(&[ROOT_DIRECTORY, ENGINE_DIRECTORY], true)
}

/// The engine directory as read back, without creating it.
pub fn get_stored_engine_directory() -> DirectoryRequest {
    request(&[ROOT_DIRECTORY, ENGINE_DIRECTORY], false)
}

/// A stored description's `version` before JavaScript stringifies it.
#[derive(Clone, Debug, PartialEq)]
pub enum InfoVersion {
    Missing,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

impl InfoVersion {
    /// `String(info.version)`, as the model list reports it.
    pub fn to_js_string(&self) -> String {
        match self {
            InfoVersion::Missing => "undefined".to_string(),
            InfoVersion::Null => "null".to_string(),
            InfoVersion::Bool(value) => value.to_string(),
            InfoVersion::Number(value) => js_number_to_string(*value),
            InfoVersion::String(value) => value.clone(),
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            InfoVersion::String(value) => Some(value),
            _ => None,
        }
    }
}

/// JavaScript's number-to-string for the values a version can hold:
/// integers without a fraction, `NaN` and infinities by name.
fn js_number_to_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// The parts of a stored description this module reads. `file_sizes`
/// is `None` when `info.files` is missing or null, and holds one entry
/// per file; `engine_file_size` is `info.files.engine.size`.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelInfo {
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub version: InfoVersion,
    pub file_sizes: Option<Vec<Option<f64>>>,
    pub engine_file_size: Option<f64>,
}

/// One entry of the models directory, with the info the caller read
/// from it (`None` for an incomplete or missing download).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelDirectoryEntry {
    pub key: String,
    pub is_directory: bool,
    pub info: Option<ModelInfo>,
}

/// A completely downloaded model.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredModel {
    pub key: String,
    pub source_language: String,
    pub target_language: String,
    pub version: String,
    /// Bytes on disk.
    pub size: f64,
}

/// The downloaded engine.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredEngine {
    pub version: String,
    pub size: f64,
}

/// `Number(size) || 0`: a missing, non-numeric, or zero size adds
/// nothing; any other size counts as it stands.
fn counted_size(size: Option<f64>) -> f64 {
    match size {
        Some(size) if size != 0.0 && !size.is_nan() => size,
        _ => 0.0,
    }
}

/// The completely downloaded models. `entries` is `None` when the
/// models directory could not be opened, which lists nothing. Files
/// in the directory, incomplete downloads, and descriptions without
/// string languages are skipped.
pub fn list_stored_models(entries: Option<Vec<ModelDirectoryEntry>>) -> Vec<StoredModel> {
    let Some(entries) = entries else {
        return Vec::new();
    };
    let mut models = Vec::new();
    for entry in entries {
        if !entry.is_directory {
            continue;
        }
        let Some(info) = entry.info else {
            continue;
        };
        let (Some(source_language), Some(target_language)) =
            (info.source_language, info.target_language)
        else {
            continue;
        };
        let size = info
            .file_sizes
            .unwrap_or_default()
            .into_iter()
            .map(counted_size)
            .sum();
        models.push(StoredModel {
            key: entry.key,
            source_language,
            target_language,
            version: info.version.to_js_string(),
            size,
        });
    }
    models
}

/// The version of a completely downloaded model, or `None` when there
/// is none, its version is not a string, or reading it failed (the
/// caller passes `None` for all three, as the original catches).
pub fn get_stored_model_version(info: Option<&ModelInfo>) -> Option<String> {
    info?.version.as_str().map(str::to_string)
}

/// The downloaded engine, or `None` when there is none or its version
/// is not a string.
pub fn get_stored_engine(info: Option<&ModelInfo>) -> Option<StoredEngine> {
    let info = info?;
    Some(StoredEngine {
        version: info.version.as_str()?.to_string(),
        size: counted_size(info.engine_file_size),
    })
}

/// Whether deleting a stored model or the engine swallows the error:
/// only a `NotFoundError` DOM exception, since deleting what is
/// already gone is done. Anything else is rethrown by the caller.
pub fn delete_error_is_swallowed(is_dom_exception: bool, error_name: Option<&str>) -> bool {
    is_dom_exception && error_name == Some("NotFoundError")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(version: InfoVersion) -> ModelInfo {
        ModelInfo {
            source_language: Some("de".to_string()),
            target_language: Some("en".to_string()),
            version,
            file_sizes: Some(vec![Some(100.0), Some(23.0)]),
            engine_file_size: Some(456.0),
        }
    }

    fn entry(key: &str, is_directory: bool, info: Option<ModelInfo>) -> ModelDirectoryEntry {
        ModelDirectoryEntry {
            key: key.to_string(),
            is_directory,
            info,
        }
    }

    #[test]
    fn directory_requests_nest_under_the_root() {
        assert_eq!(
            get_models_directory(false),
            DirectoryRequest {
                path: vec!["translation".to_string(), "models".to_string()],
                create: false
            }
        );
        assert!(get_models_directory(true).create);
        assert_eq!(
            get_model_directory("de-en", true).path,
            vec![
                "translation".to_string(),
                "models".to_string(),
                "de-en".to_string()
            ]
        );
        assert!(!get_model_directory("de-en", false).create);
        assert_eq!(
            get_engine_directory().path,
            vec!["translation".to_string(), "engine".to_string()]
        );
        assert!(get_engine_directory().create);
        assert!(!get_stored_engine_directory().create);
    }

    #[test]
    fn only_complete_models_with_string_languages_list() {
        let mut no_source = info(InfoVersion::String("1".to_string()));
        no_source.source_language = None;
        let mut no_target = info(InfoVersion::String("1".to_string()));
        no_target.target_language = None;
        let models = list_stored_models(Some(vec![
            entry(
                "de-en",
                true,
                Some(info(InfoVersion::String("2".to_string()))),
            ),
            entry(
                "a-file",
                false,
                Some(info(InfoVersion::String("2".to_string()))),
            ),
            entry("incomplete", true, None),
            entry("no-source", true, Some(no_source)),
            entry("no-target", true, Some(no_target)),
        ]));
        assert_eq!(
            models,
            vec![StoredModel {
                key: "de-en".to_string(),
                source_language: "de".to_string(),
                target_language: "en".to_string(),
                version: "2".to_string(),
                size: 123.0
            }]
        );
        assert!(list_stored_models(None).is_empty());
        assert!(list_stored_models(Some(Vec::new())).is_empty());
    }

    #[test]
    fn sizes_count_only_readable_nonzero_numbers() {
        let mut sized = info(InfoVersion::String("1".to_string()));
        sized.file_sizes = Some(vec![
            Some(10.0),
            None,
            Some(0.0),
            Some(f64::NAN),
            Some(-4.0),
        ]);
        let models = list_stored_models(Some(vec![entry("de-en", true, Some(sized))]));
        assert_eq!(models[0].size, 6.0);

        let mut no_files = info(InfoVersion::String("1".to_string()));
        no_files.file_sizes = None;
        let models = list_stored_models(Some(vec![entry("de-en", true, Some(no_files))]));
        assert_eq!(models[0].size, 0.0);
    }

    #[test]
    fn listed_versions_stringify_like_javascript() {
        for (version, expected) in [
            (InfoVersion::Missing, "undefined"),
            (InfoVersion::Null, "null"),
            (InfoVersion::Bool(true), "true"),
            (InfoVersion::Bool(false), "false"),
            (InfoVersion::Number(2.0), "2"),
            (InfoVersion::Number(1.5), "1.5"),
            (InfoVersion::Number(f64::NAN), "NaN"),
            (InfoVersion::String("2026.1".to_string()), "2026.1"),
        ] {
            let models = list_stored_models(Some(vec![entry("de-en", true, Some(info(version)))]));
            assert_eq!(models[0].version, expected);
        }
    }

    #[test]
    fn stored_versions_need_a_string_version() {
        assert_eq!(
            get_stored_model_version(Some(&info(InfoVersion::String("2".to_string())))),
            Some("2".to_string())
        );
        assert_eq!(
            get_stored_model_version(Some(&info(InfoVersion::Number(2.0)))),
            None
        );
        assert_eq!(
            get_stored_model_version(Some(&info(InfoVersion::Missing))),
            None
        );
        assert_eq!(get_stored_model_version(None), None);
    }

    #[test]
    fn stored_engine_needs_a_string_version_and_counts_its_size() {
        assert_eq!(
            get_stored_engine(Some(&info(InfoVersion::String("3".to_string())))),
            Some(StoredEngine {
                version: "3".to_string(),
                size: 456.0
            })
        );
        let mut no_size = info(InfoVersion::String("3".to_string()));
        no_size.engine_file_size = None;
        assert_eq!(get_stored_engine(Some(&no_size)).unwrap().size, 0.0);
        assert_eq!(get_stored_engine(Some(&info(InfoVersion::Null))), None);
        assert_eq!(get_stored_engine(None), None);
    }

    #[test]
    fn only_a_not_found_dom_exception_is_swallowed_on_delete() {
        assert!(delete_error_is_swallowed(true, Some("NotFoundError")));
        assert!(!delete_error_is_swallowed(false, Some("NotFoundError")));
        assert!(!delete_error_is_swallowed(true, Some("QuotaExceededError")));
        assert!(!delete_error_is_swallowed(true, None));
    }
}
