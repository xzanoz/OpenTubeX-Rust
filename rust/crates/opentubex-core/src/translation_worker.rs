//! Pure rules of `src/renderer/workers/translation.worker.js`: model
//! file alignments, download verification, the Bergamot config
//! text, loaded-model eviction, which texts are sent to translate,
//! and the worker message protocol.
//!
//! Caller boundary: fetching, SHA-256, zstd decompression, OPFS
//! file storage, the Bergamot WASM engine and its models, timers,
//! navigator locks, and `postMessage` stay with the caller; this
//! module decides what the JavaScript would accept, evict, send,
//! or answer. Preserved quirks: kept models do not count toward
//! the loaded limit, empty and whitespace-only texts pass through
//! untranslated in place, and a stored version equal to the loaded
//! one (or unreadable) keeps the loaded model or engine.

/// Memory alignment the engine needs per model file type, as
/// Firefox uses them.
pub fn file_alignment(file_type: &str) -> Option<usize> {
    match file_type {
        "model" => Some(256),
        "lex" | "vocab" | "srcvocab" | "trgvocab" => Some(64),
        _ => None,
    }
}

pub fn unknown_model_file_error(file_type: &str) -> String {
    format!("Unknown model file: {file_type}")
}

/// A pivot translation needs two models, plus one for a direction
/// being switched to. Kept models come on top.
pub const MAX_LOADED_MODELS: usize = 3;
/// A download that stops receiving data this long fails.
pub const STALL_TIMEOUT_MS: u64 = 30_000;
/// Firefox's starting WASM memory size, in bytes.
pub const ENGINE_INITIAL_MEMORY: u64 = 41_943_040;
/// Cross-window lock serializing translations and file writes.
pub const FILES_LOCK: &str = "opentubex-translation-files";
pub const DAMAGED_DOWNLOAD_ERROR: &str = "The download is damaged";
pub const STALLED_DOWNLOAD_ERROR: &str = "The download stalled";
pub const OVERSIZED_DOWNLOAD_ERROR: &str = "The download is larger than expected";
pub const INCOMPLETE_WRITE_ERROR: &str = "The file could not be written completely";
pub const ENGINE_START_ERROR: &str = "The translation engine could not start";

/// Lowercase hex of a digest, as the worker compares hashes.
pub fn hex_digest(digest: &[u8]) -> String {
    digest.iter().fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Whether a downloaded file, compressed or decompressed, matches
/// its expected size and hash.
pub fn download_matches(byte_length: usize, size: usize, hash: &str, expected: &str) -> bool {
    byte_length == size && hash == expected
}

/// What a streamed chunk does to the download buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkOutcome {
    /// Accept the chunk; the new loaded byte count.
    Accept(usize),
    /// The chunk would overflow the expected size.
    TooLarge,
}

pub fn accept_chunk(loaded: usize, chunk_length: usize, total: usize) -> ChunkOutcome {
    if loaded + chunk_length > total {
        ChunkOutcome::TooLarge
    } else {
        ChunkOutcome::Accept(loaded + chunk_length)
    }
}

/// The fetch options every model download uses.
pub const FETCH_CREDENTIALS: &str = "omit";
pub const FETCH_REFERRER_POLICY: &str = "no-referrer";
pub fn http_error(status: u16) -> String {
    format!("HTTP {status}")
}

/// A stored version counts only when it is a string.
pub fn stored_version(is_string: bool, version: Option<&str>) -> Option<&str> {
    if is_string {
        version
    } else {
        None
    }
}

/// Whether a loaded model or engine is replaced by the stored one:
/// only a readable, different stored version replaces it.
pub fn stored_replaces_loaded(stored: Option<&str>, loaded: Option<&str>) -> bool {
    match stored {
        None => false,
        Some(stored) => Some(stored) != loaded,
    }
}

/// The Bergamot config block: options indented by twelve spaces,
/// wrapped in newlines so the closing indent stands alone.
pub fn to_config(options: &[(&str, &str)]) -> String {
    let indent = "            ";
    let mut out = String::from("\n");
    for (key, value) in options {
        out.push_str(&format!("{indent}{key}: {value}\n"));
    }
    out.push_str(indent);
    out
}

/// GEMM precision for a model file name.
pub fn gemm_precision(model_file_name: &str) -> &'static str {
    if model_file_name.ends_with("intgemm8.bin") {
        "int8shiftAll"
    } else {
        "int8shiftAlphaAll"
    }
}

/// Firefox's settings: greedy decoding, without the quality model.
pub fn model_config(model_file_name: &str) -> String {
    to_config(&[
        ("beam-size", "1"),
        ("normalize", "1.0"),
        ("word-penalty", "0"),
        ("max-length-break", "128"),
        ("mini-batch-words", "1024"),
        ("workspace", "128"),
        ("max-length-factor", "2.0"),
        ("skip-cost", "true"),
        ("cpu-threads", "0"),
        ("quiet", "true"),
        ("quiet-translation", "true"),
        ("gemm-precision", gemm_precision(model_file_name)),
        ("alignment", "soft"),
    ])
}

/// Which vocabularies a model loads, in order.
pub fn vocabulary_files(has_vocab: bool) -> &'static [&'static str] {
    if has_vocab {
        &["vocab"]
    } else {
        &["srcvocab", "trgvocab"]
    }
}

/// Least recently used unkept models beyond the limit, in load
/// order (`loaded` is oldest first, kept models exempt and not
/// counted).
pub fn models_to_unload<'a>(loaded: &[&'a str], kept: &[&str]) -> Vec<&'a str> {
    let unkept: Vec<&str> = loaded
        .iter()
        .copied()
        .filter(|key| !kept.contains(key))
        .collect();
    let excess = unkept.len().saturating_sub(MAX_LOADED_MODELS);
    unkept.into_iter().take(excess).collect()
}

/// Kept models still needing a load, in kept order.
pub fn kept_models_to_load<'a>(kept: &[&'a str], loaded: &[&str]) -> Vec<&'a str> {
    kept.iter()
        .copied()
        .filter(|key| !loaded.contains(key))
        .collect()
}

/// How a translation runs: one model directly, two pivoting
/// through English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslateRoute {
    Direct,
    Pivot,
}

pub fn translate_route(model_count: usize) -> TranslateRoute {
    if model_count == 1 {
        TranslateRoute::Direct
    } else {
        TranslateRoute::Pivot
    }
}

/// Indexes of texts sent to the engine; empty messages break the
/// translation, so blank texts stay as they are in the results.
pub fn translatable_indexes(texts: &[&str]) -> Vec<usize> {
    texts
        .iter()
        .enumerate()
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(index, _)| index)
        .collect()
}

/// Response options every message uses: no quality scores, no
/// alignment, no HTML.
pub const RESPONSE_QUALITY_SCORES: bool = false;
pub const RESPONSE_ALIGNMENT: bool = false;
pub const RESPONSE_HTML: bool = false;
/// The blocking service keeps no cache.
pub const SERVICE_CACHE_SIZE: u32 = 0;

/// Whether a model download writes files: a stored copy of the
/// same version is kept as it is.
pub fn model_download_writes(stored: Option<&str>, version: &str) -> bool {
    stored != Some(version)
}

/// Whether a failed first model download removes its directory:
/// only when nothing was stored before.
pub fn failed_download_removes_directory(stored: Option<&str>) -> bool {
    stored.is_none()
}

/// Worker request types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerRequest {
    Translate,
    DownloadEngine,
    DownloadModel,
    KeepLoaded,
    Unload,
}

pub fn parse_request(request_type: &str) -> Result<WorkerRequest, String> {
    match request_type {
        "translate" => Ok(WorkerRequest::Translate),
        "download-engine" => Ok(WorkerRequest::DownloadEngine),
        "download-model" => Ok(WorkerRequest::DownloadModel),
        "keep-loaded" => Ok(WorkerRequest::KeepLoaded),
        "unload" => Ok(WorkerRequest::Unload),
        other => Err(format!("Unknown request: {other}")),
    }
}

/// Requests that run inside the exclusive queue; downloads fetch
/// first and only their file writes take turns.
pub fn request_downloads_first(request: WorkerRequest) -> bool {
    matches!(
        request,
        WorkerRequest::DownloadEngine | WorkerRequest::DownloadModel
    )
}

/// The error text posted back: an `Error`'s message, anything
/// else stringified by the caller.
pub fn posted_error<'a>(error_message: Option<&'a str>, stringified: &'a str) -> &'a str {
    error_message.unwrap_or(stringified)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignments_and_unknown_files() {
        assert_eq!(file_alignment("model"), Some(256));
        assert_eq!(file_alignment("lex"), Some(64));
        assert_eq!(file_alignment("srcvocab"), Some(64));
        assert_eq!(file_alignment("other"), None);
        assert_eq!(
            unknown_model_file_error("other"),
            "Unknown model file: other"
        );
    }

    #[test]
    fn download_verification() {
        assert!(download_matches(10, 10, "ab", "ab"));
        assert!(!download_matches(9, 10, "ab", "ab"));
        assert!(!download_matches(10, 10, "ab", "cd"));
        assert_eq!(accept_chunk(8, 2, 10), ChunkOutcome::Accept(10));
        assert_eq!(accept_chunk(8, 3, 10), ChunkOutcome::TooLarge);
        assert_eq!(hex_digest(&[0x00, 0xff, 0x1a]), "00ff1a");
    }

    #[test]
    fn config_text_matches_bergamot_format() {
        let config = model_config("model.intgemm8.bin");
        assert!(config.starts_with("\n            beam-size: 1\n"));
        assert!(config.contains("            gemm-precision: int8shiftAll\n"));
        assert!(config.ends_with("\n            "));
        assert!(model_config("model.bin").contains("int8shiftAlphaAll"));
        assert_eq!(vocabulary_files(true), ["vocab"]);
        assert_eq!(vocabulary_files(false), ["srcvocab", "trgvocab"]);
    }

    #[test]
    fn eviction_spares_kept_models() {
        let loaded = ["a", "b", "c", "d", "e"];
        assert_eq!(models_to_unload(&loaded, &[]), ["a", "b"]);
        assert_eq!(models_to_unload(&loaded, &["a", "b"]), Vec::<&str>::new());
        assert_eq!(models_to_unload(&loaded[..3], &[]), Vec::<&str>::new());
        assert_eq!(kept_models_to_load(&["a", "x"], &loaded), ["x"]);
    }

    #[test]
    fn translate_planning() {
        assert_eq!(translatable_indexes(&["hi", "", "  ", "yo"]), [0, 3]);
        assert_eq!(translate_route(1), TranslateRoute::Direct);
        assert_eq!(translate_route(2), TranslateRoute::Pivot);
        assert!(stored_replaces_loaded(Some("2"), Some("1")));
        assert!(!stored_replaces_loaded(None, Some("1")));
        assert!(!stored_replaces_loaded(Some("1"), Some("1")));
        assert_eq!(stored_version(false, Some("1")), None);
    }

    #[test]
    fn request_protocol() {
        assert_eq!(parse_request("translate"), Ok(WorkerRequest::Translate));
        assert_eq!(parse_request("keep-loaded"), Ok(WorkerRequest::KeepLoaded));
        assert_eq!(
            parse_request("bogus"),
            Err("Unknown request: bogus".to_owned())
        );
        assert!(request_downloads_first(WorkerRequest::DownloadModel));
        assert!(!request_downloads_first(WorkerRequest::Unload));
        assert!(!model_download_writes(Some("1"), "1"));
        assert!(failed_download_removes_directory(None));
        assert_eq!(posted_error(None, "boom"), "boom");
    }
}
