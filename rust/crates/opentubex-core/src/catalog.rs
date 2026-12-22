//! Port of `src/renderer/helpers/translation/catalog.js`.
//!
//! Caller boundary: fetching Mozilla's Remote Settings collections
//! stays with the caller, which passes the records and the environment
//! (`Android` on Capacitor, `Desktop` otherwise); [`catalog_urls`] and
//! [`catalog_error`] carry the request shape and its failure messages.
//! Records arrive already decoded, with non-string fields as `None`.
//! Parity tests mirror `tests/unit/device-translation-catalog.test.mjs`.

/// The host the settings name as the source of the downloads, from
/// `TRANSLATION_ATTACHMENTS_HOST` in `src/translationDownloads.js`.
pub const DOWNLOAD_HOST: &str = "firefox-settings-attachments.cdn.mozilla.net";
pub const ATTACHMENTS_URL: &str = "https://firefox-settings-attachments.cdn.mozilla.net/";
const COLLECTIONS_URL: &str =
    "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/";
const ENGINE_COLLECTION: &str = "translations-wasm-v2";
const MODELS_COLLECTION: &str = "translations-models-v2";
pub const ENGINE_MAJOR_VERSION: u64 = 4;
// The models the engine's major version reads.
pub const MODEL_MAJOR_VERSION: u64 = 3;
// A stalled request fails, rather than leaving the translation loading
// forever.
pub const REQUEST_TIMEOUT_MS: u64 = 30_000;

pub fn get_direction_key(source_language: &str, target_language: &str) -> String {
    format!("{source_language}-{target_language}")
}

/// Evaluates the few filter expressions that Remote Settings uses to
/// give Android, nightly and beta builds of Firefox their own records.
/// This app counts as a release build, and phones as Android, which the
/// smaller models there are meant for. Unknown expressions don't match.
pub fn matches_filter_expression(expression: Option<&str>, os: &str) -> bool {
    let Some(expression) = expression.filter(|value| !value.is_empty()) else {
        return true;
    };
    expression.split("||").any(|alternative| {
        alternative.split("&&").all(|condition| {
            let condition = condition.trim();
            let Some((variable, rest)) = ["env.channel", "env.appinfo.OS"]
                .iter()
                .find_map(|name| condition.strip_prefix(name).map(|rest| (*name, rest)))
            else {
                return false;
            };
            let rest = rest.trim_start();
            let Some((operator, rest)) = ["==", "!="]
                .iter()
                .find_map(|op| rest.strip_prefix(op).map(|rest| (*op, rest)))
            else {
                return false;
            };
            let rest = rest.trim_start();
            let Some(value) = rest
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .filter(|value| !value.contains('\''))
            else {
                return false;
            };
            let actual = if variable == "env.channel" {
                "release"
            } else {
                os
            };
            (actual == value) == (operator == "==")
        })
    })
}

/// `None` for prereleases such as `3.0a1`.
fn parse_version(version: Option<&str>) -> Option<Vec<u64>> {
    let version = version?;
    if version.is_empty()
        || !version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    version.split('.').map(|part| part.parse().ok()).collect()
}

fn compare_versions(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    for index in 0..a.len().max(b.len()) {
        let difference = a
            .get(index)
            .copied()
            .unwrap_or(0)
            .cmp(&b.get(index).copied().unwrap_or(0));
        if difference != std::cmp::Ordering::Equal {
            return difference;
        }
    }
    std::cmp::Ordering::Equal
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteAttachment {
    pub location: Option<String>,
    pub hash: Option<String>,
    pub size: Option<f64>,
    pub filename: Option<String>,
}

/// One Remote Settings record, with only the fields the catalog reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogRecord {
    pub name: Option<String>,
    pub version: Option<String>,
    pub source_language: Option<String>,
    pub target_language: Option<String>,
    pub file_type: Option<String>,
    pub filter_expression: Option<String>,
    pub attachment: Option<RemoteAttachment>,
    pub decompressed_hash: Option<String>,
    pub decompressed_size: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemoteFile {
    pub name: String,
    pub url: String,
    /// SHA-256 of the zstd-compressed download.
    pub hash: String,
    pub size: f64,
    pub decompressed_hash: String,
    pub decompressed_size: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemoteModel {
    pub source_language: String,
    pub target_language: String,
    pub version: String,
    /// By file type: model, lex, and vocab or srcvocab and trgvocab.
    pub files: Vec<(String, RemoteFile)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Catalog {
    pub engine_version: String,
    pub engine_file: RemoteFile,
    /// By direction, such as `de-en`, in first-seen order.
    pub models: Vec<(String, RemoteModel)>,
}

fn to_remote_file(record: &CatalogRecord) -> Option<RemoteFile> {
    let attachment = record.attachment.as_ref()?;
    let location = attachment.location.as_deref()?;
    let hash = attachment.hash.as_deref()?;
    let size = attachment.size.filter(|value| value.is_finite())?;
    let decompressed_hash = record.decompressed_hash.as_deref()?;
    let decompressed_size = record.decompressed_size.filter(|value| value.is_finite())?;

    // Downloads only come from Mozilla's server, even if a record names
    // another.
    let url = resolve_attachment_url(location)?;
    // The name tells the engine how the model is quantized.
    let name = match record.name.as_deref().filter(|name| !name.is_empty()) {
        Some(name) => name,
        None => attachment
            .filename
            .as_deref()
            .filter(|name| !name.is_empty())?,
    };
    Some(RemoteFile {
        name: name.to_string(),
        url,
        hash: hash.to_string(),
        size,
        decompressed_hash: decompressed_hash.to_string(),
        decompressed_size,
    })
}

fn resolve_attachment_url(location: &str) -> Option<String> {
    if location
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
        || location.contains(['[', ']', '\\'])
    {
        return None;
    }
    if let Some(rest) = location
        .strip_prefix("https://")
        .or_else(|| location.strip_prefix("http://"))
    {
        let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        if location.starts_with("http://") || host != DOWNLOAD_HOST {
            return None;
        }
        return Some(location.to_string());
    }
    if location.contains("://") || location.starts_with("//") {
        return None;
    }
    // Relative to the attachments root, as `new URL(location, base)`.
    let path = location.strip_prefix('/').unwrap_or(location);
    Some(format!("{ATTACHMENTS_URL}{path}"))
}

/// Picks the newest engine that the bundled bergamot-translator.js runs.
pub fn select_engine(records: &[CatalogRecord], os: &str) -> Option<(String, RemoteFile)> {
    let mut best: Option<(String, RemoteFile)> = None;
    let mut best_version: Option<Vec<u64>> = None;
    for record in records {
        let Some(version) = parse_version(record.version.as_deref()) else {
            continue;
        };
        if record.name.as_deref() != Some("bergamot-translator")
            || version.first() != Some(&ENGINE_MAJOR_VERSION)
            || !matches_filter_expression(record.filter_expression.as_deref(), os)
        {
            continue;
        }
        if let Some(file) = to_remote_file(record) {
            if best_version
                .as_ref()
                .is_none_or(|best| compare_versions(&version, best) == std::cmp::Ordering::Greater)
            {
                best = Some((record.version.clone().expect("version parsed"), file));
                best_version = Some(version);
            }
        }
    }
    best
}

const MODEL_FILE_TYPES: [&str; 5] = ["model", "lex", "vocab", "srcvocab", "trgvocab"];

/// Picks the newest complete set of model files for each direction.
pub fn select_models(records: &[CatalogRecord], os: &str) -> Vec<(String, RemoteModel)> {
    // Direction, then version string, then the candidate being built.
    type Candidate = (String, Vec<(String, Vec<u64>, RemoteModel)>);
    let mut candidates: Vec<Candidate> = Vec::new();
    for record in records {
        let Some(version) = parse_version(record.version.as_deref()) else {
            continue;
        };
        let (Some(source), Some(target), Some(file_type)) = (
            record.source_language.as_deref(),
            record.target_language.as_deref(),
            record.file_type.as_deref(),
        ) else {
            continue;
        };
        if version.first() != Some(&MODEL_MAJOR_VERSION)
            || !MODEL_FILE_TYPES.contains(&file_type)
            || !matches_filter_expression(record.filter_expression.as_deref(), os)
        {
            continue;
        }
        let Some(file) = to_remote_file(record) else {
            continue;
        };
        let key = get_direction_key(source, target);
        let versions = match candidates.iter_mut().find(|(name, _)| *name == key) {
            Some((_, versions)) => versions,
            None => {
                candidates.push((key, Vec::new()));
                &mut candidates.last_mut().expect("just pushed").1
            }
        };
        let version_name = record.version.clone().expect("version parsed");
        let candidate = match versions
            .iter_mut()
            .find(|(name, _, _)| *name == version_name)
        {
            Some((_, _, model)) => model,
            None => {
                versions.push((
                    version_name.clone(),
                    version,
                    RemoteModel {
                        source_language: source.to_string(),
                        target_language: target.to_string(),
                        version: version_name,
                        files: Vec::new(),
                    },
                ));
                &mut versions.last_mut().expect("just pushed").2
            }
        };
        match candidate
            .files
            .iter_mut()
            .find(|(name, _)| name == file_type)
        {
            Some((_, existing)) => *existing = file,
            None => candidate.files.push((file_type.to_string(), file)),
        }
    }

    let mut models = Vec::new();
    for (key, versions) in candidates {
        let complete = versions
            .into_iter()
            .filter(|(_, _, model)| {
                let has = |name: &str| model.files.iter().any(|(file_type, _)| file_type == name);
                has("model") && has("lex") && (has("vocab") || (has("srcvocab") && has("trgvocab")))
            })
            .max_by(|a, b| compare_versions(&a.1, &b.1));
        if let Some((_, _, model)) = complete {
            models.push((key, model));
        }
    }
    models
}

/// The two collection URLs `getCatalog` fetches, engine first.
pub fn catalog_urls() -> (String, String) {
    (
        format!("{COLLECTIONS_URL}{ENGINE_COLLECTION}/records"),
        format!("{COLLECTIONS_URL}{MODELS_COLLECTION}/records"),
    )
}

/// The environment name for a build, as `getCatalog` derives it.
pub fn catalog_os(is_capacitor: bool) -> &'static str {
    if is_capacitor {
        "Android"
    } else {
        "Desktop"
    }
}

/// Builds the catalog from fetched records, or the original's error
/// when no compatible engine is listed.
pub fn build_catalog(
    engine_records: &[CatalogRecord],
    model_records: &[CatalogRecord],
    os: &str,
) -> Result<Catalog, String> {
    let (engine_version, engine_file) = select_engine(engine_records, os)
        .ok_or_else(|| "Mozilla's model list has no compatible translation engine".to_string())?;
    Ok(Catalog {
        engine_version,
        engine_file,
        models: select_models(model_records, os),
    })
}

/// The original's fetch failure messages.
pub fn catalog_error(status: Option<u16>) -> String {
    match status {
        Some(status) => format!("Mozilla's model list returned HTTP {status}"),
        None => "Mozilla's model list has an unknown format".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(file_type: &str, version: &str) -> CatalogRecord {
        record_for(file_type, "de", "en", version, "")
    }

    fn record_for(
        file_type: &str,
        source: &str,
        target: &str,
        version: &str,
        filter: &str,
    ) -> CatalogRecord {
        CatalogRecord {
            name: Some(format!("{file_type}.bin")),
            version: Some(version.to_string()),
            source_language: Some(source.to_string()),
            target_language: Some(target.to_string()),
            file_type: Some(file_type.to_string()),
            filter_expression: Some(filter.to_string()),
            attachment: Some(RemoteAttachment {
                location: Some(format!(
                    "main-workspace/translations-models-v2/{file_type}-{version}.zst"
                )),
                hash: Some(format!("hash-{file_type}")),
                size: Some(10.0),
                filename: None,
            }),
            decompressed_hash: Some(format!("decompressed-{file_type}")),
            decompressed_size: Some(20.0),
        }
    }

    fn files(version: &str) -> Vec<CatalogRecord> {
        ["model", "lex", "vocab"]
            .iter()
            .map(|file_type| record(file_type, version))
            .collect()
    }

    #[test]
    fn picks_newest_complete_release_per_direction() {
        let mut records = Vec::new();
        records.extend(files("3.0"));
        records.extend(files("3.1"));
        records.extend(files("3.2a1"));
        records.extend(files("4.0"));
        records.extend(["model", "lex"].iter().map(|t| record(t, "3.5")));
        records.extend(
            ["model", "lex", "srcvocab", "trgvocab"]
                .iter()
                .map(|t| record_for(t, "en", "ja", "3.0", "")),
        );
        records.push(record("qualityModel", "3.1"));
        records.extend(["model", "lex", "vocab"].iter().map(|t| {
            let mut bad = record_for(t, "en", "pl", "3.0", "");
            bad.attachment.as_mut().expect("attachment").location = Some("https://[".to_string());
            bad
        }));
        records.extend(["model", "lex", "vocab"].iter().map(|t| {
            let mut bad = record_for(t, "en", "ko", "3.0", "");
            bad.attachment.as_mut().expect("attachment").location =
                Some("https://downloads.example/model.zst".to_string());
            bad
        }));

        let models = select_models(&records, "Desktop");
        let mut keys: Vec<&str> = models.iter().map(|(key, _)| key.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["de-en", "en-ja"]);
        let model = &models
            .iter()
            .find(|(key, _)| key == "de-en")
            .expect("de-en")
            .1;
        assert_eq!(model.version, "3.1");
        let mut types: Vec<&str> = model.files.iter().map(|(name, _)| name.as_str()).collect();
        types.sort_unstable();
        assert_eq!(types, vec!["lex", "model", "vocab"]);
        let model_file = &model
            .files
            .iter()
            .find(|(name, _)| name == "model")
            .expect("model file")
            .1;
        assert_eq!(
            model_file.url,
            format!("{ATTACHMENTS_URL}main-workspace/translations-models-v2/model-3.1.zst")
        );
        let ja = &models
            .iter()
            .find(|(key, _)| key == "en-ja")
            .expect("en-ja")
            .1;
        assert_eq!(ja.files.len(), 4);
    }

    #[test]
    fn phones_get_android_records_and_nightly_is_skipped() {
        let mut records = Vec::new();
        for (version, filter) in [
            ("3.0", "env.appinfo.OS != 'Android'"),
            ("3.1", "env.appinfo.OS == 'Android'"),
            (
                "3.2",
                "env.channel == 'default' || env.channel == 'nightly'",
            ),
        ] {
            records.extend(
                ["model", "lex", "vocab"]
                    .iter()
                    .map(|t| record_for(t, "de", "en", version, filter)),
            );
        }
        assert_eq!(select_models(&records, "Desktop")[0].1.version, "3.0");
        assert_eq!(select_models(&records, "Android")[0].1.version, "3.1");
        assert!(!matches_filter_expression(
            Some("env.version >= 140"),
            "Desktop"
        ));
        assert!(matches_filter_expression(None, "Desktop"));
        assert!(matches_filter_expression(Some(""), "Desktop"));
    }

    #[test]
    fn picks_newest_engine_the_loader_runs() {
        let engine = |version: &str, hash: &str| CatalogRecord {
            name: Some("bergamot-translator".to_string()),
            version: Some(version.to_string()),
            attachment: Some(RemoteAttachment {
                location: Some(format!("main-workspace/translations-wasm-v2/{hash}.zst")),
                hash: Some(hash.to_string()),
                size: Some(1.0),
                filename: None,
            }),
            decompressed_hash: Some(format!("decompressed-{hash}")),
            decompressed_size: Some(2.0),
            ..CatalogRecord::default()
        };
        let records = vec![
            engine("3.0", "old"),
            engine("4.0", "current"),
            engine("4.1a1", "prerelease"),
            engine("5.0", "next"),
        ];
        let (version, file) = select_engine(&records, "Desktop").expect("engine");
        assert_eq!(version, "4.0");
        assert_eq!(file.hash, "current");
        assert_eq!(select_engine(&records[..1], "Desktop"), None);
    }
}
