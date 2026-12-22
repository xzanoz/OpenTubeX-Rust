//! Port of `src/renderer/helpers/translation/bergamot/bergamot-translator.js`.
//!
//! Caller boundary: this source is the generated Emscripten loader for
//! the Bergamot wasm module. Instantiating WebAssembly, fetching the
//! binary, the heap views, and the translation calls stay with the
//! caller. This module holds the loader's constants and its pure
//! text, memory-size, and gemm-selection rules.

pub const BERGAMOT_VERSION_FULL: &str = "v0.6.0+eea6e5a8";
pub const WASM_BINARY_FILE: &str = "bergamot-translator.wasm";
pub const DATA_URI_PREFIX: &str = "data:application/octet-stream;base64,";
pub const THIS_PROGRAM: &str = "./this.program";
/// Default heap size when the module does not override it.
pub const INITIAL_MEMORY: u64 = 16_777_216;
/// The heap maximum the loader asks WebAssembly for.
pub const MAXIMUM_MEMORY: u64 = 2_147_483_648;
pub const WASM_PAGE_SIZE: u64 = 65_536;
pub const EXIT_STATUS_ON_ABORT: i32 = 1;

pub fn is_data_uri(filename: &str) -> bool {
    filename.starts_with(DATA_URI_PREFIX)
}

/// A data URI is used as-is; any other name goes through the caller's
/// locate step, which prefixes the script directory by default.
pub fn locate_file(path: &str, script_directory: &str) -> String {
    format!("{script_directory}{path}")
}

pub fn wasm_binary_location(script_directory: &str) -> String {
    if is_data_uri(WASM_BINARY_FILE) {
        WASM_BINARY_FILE.to_string()
    } else {
        locate_file(WASM_BINARY_FILE, script_directory)
    }
}

/// The script directory is the part of the script URL up to its last
/// slash; a `blob:` URL keeps no directory.
pub fn script_directory(script_url: &str) -> &str {
    if script_url.starts_with("blob:") {
        return "";
    }
    let stripped = script_url.split(['?', '#']).next().unwrap_or(script_url);
    match stripped.rfind('/') {
        Some(index) => &script_url[..=index],
        None => "",
    }
}

/// Heap pages for a byte size, as `INITIAL_MEMORY / 65536`.
pub fn memory_pages(bytes: u64) -> u64 {
    bytes / WASM_PAGE_SIZE
}

pub fn initial_memory_pages(override_bytes: Option<u64>) -> u64 {
    memory_pages(
        override_bytes
            .filter(|bytes| *bytes != 0)
            .unwrap_or(INITIAL_MEMORY),
    )
}

pub fn maximum_memory_pages() -> u64 {
    memory_pages(MAXIMUM_MEMORY)
}

/// The abort message the loader throws as a runtime error.
pub fn abort_message(what: &str) -> String {
    format!("Aborted({what}). Build with -s ASSERTIONS=1 for more info.")
}

pub const WASM_FETCH_FAILED: &str = "both async and sync fetching of the wasm failed";

/// Bytes a string takes in UTF-8, the loader's `lengthBytesUTF8`.
pub fn length_bytes_utf8(text: &str) -> usize {
    text.len()
}

/// UTF-8 bytes written into a heap slot of `max_bytes`, which keeps
/// one byte for the terminator and never splits a character. Returns
/// the bytes written, not counting the terminator.
pub fn string_to_utf8_bytes(text: &str, max_bytes: usize) -> Vec<u8> {
    if max_bytes == 0 {
        return Vec::new();
    }
    let limit = max_bytes - 1;
    let mut written = Vec::new();
    for character in text.chars() {
        let mut buffer = [0u8; 4];
        let encoded = character.encode_utf8(&mut buffer);
        if written.len() + encoded.len() > limit {
            break;
        }
        written.extend_from_slice(encoded.as_bytes());
    }
    written
}

/// A null pointer reads as the empty string; otherwise the bytes up
/// to the terminator or the read limit.
pub fn utf8_from_heap(heap: &[u8], ptr: usize, max_bytes: usize) -> String {
    if ptr == 0 || ptr >= heap.len() {
        return String::new();
    }
    let end = (ptr + max_bytes).min(heap.len());
    let slice = &heap[ptr..end];
    let stop = slice
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..stop]).into_owned()
}

/// The optimized gemm module name, when the engine offers it.
pub const OPTIMIZED_GEMM: &str = "mozIntGemm";
pub const FALLBACK_GEMM: &str = "asm";

/// Each gemm function and the fallback that stands in for it.
pub const GEMM_TO_FALLBACK: &[(&str, &str)] = &[
    ("int8_prepare_a", "int8PrepareAFallback"),
    ("int8_prepare_b", "int8PrepareBFallback"),
    (
        "int8_prepare_b_from_transposed",
        "int8PrepareBFromTransposedFallback",
    ),
    (
        "int8_prepare_b_from_quantized_transposed",
        "int8PrepareBFromQuantizedTransposedFallback",
    ),
    ("int8_prepare_bias", "int8PrepareBiasFallback"),
    (
        "int8_multiply_and_add_bias",
        "int8MultiplyAndAddBiasFallback",
    ),
    ("int8_select_columns_of_b", "int8SelectColumnsOfBFallback"),
];

pub fn gemm_fallback(name: &str) -> Option<&'static str> {
    GEMM_TO_FALLBACK
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, fallback)| *fallback)
}

/// The optimized gemm runs only when the module exists and exports
/// every expected function; one missing export falls back whole.
pub fn use_optimized_gemm(module_present: bool, exported: &[&str]) -> bool {
    module_present
        && GEMM_TO_FALLBACK
            .iter()
            .all(|(name, _)| exported.contains(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_location_and_script_directory() {
        assert!(is_data_uri("data:application/octet-stream;base64,AAAA"));
        assert!(!is_data_uri(WASM_BINARY_FILE));
        assert_eq!(
            wasm_binary_location("https://example.test/worker/"),
            "https://example.test/worker/bergamot-translator.wasm"
        );
        assert_eq!(
            script_directory("https://example.test/worker/bergamot.js"),
            "https://example.test/worker/"
        );
        assert_eq!(script_directory("blob:https://example.test/id"), "");
        assert_eq!(script_directory("bergamot.js"), "");
    }

    #[test]
    fn memory_pages_and_abort() {
        assert_eq!(initial_memory_pages(None), 256);
        assert_eq!(initial_memory_pages(Some(0)), 256);
        assert_eq!(initial_memory_pages(Some(131_072)), 2);
        assert_eq!(maximum_memory_pages(), 32_768);
        assert_eq!(
            abort_message("oom"),
            "Aborted(oom). Build with -s ASSERTIONS=1 for more info."
        );
    }

    #[test]
    fn utf8_helpers() {
        assert_eq!(length_bytes_utf8("héllo"), 6);
        assert_eq!(string_to_utf8_bytes("hello", 4), b"hel");
        // A two-byte character that would cross the limit is dropped whole.
        assert_eq!(string_to_utf8_bytes("aé", 3), b"a");
        assert_eq!(string_to_utf8_bytes("hello", 0), Vec::<u8>::new());
        let heap = b"\0hi\0there";
        assert_eq!(utf8_from_heap(heap, 0, 8), "");
        assert_eq!(utf8_from_heap(heap, 1, 8), "hi");
        assert_eq!(utf8_from_heap(heap, 4, 3), "the");
    }

    #[test]
    fn gemm_selection() {
        assert_eq!(
            gemm_fallback("int8_prepare_a"),
            Some("int8PrepareAFallback")
        );
        assert_eq!(gemm_fallback("nope"), None);
        let all: Vec<&str> = GEMM_TO_FALLBACK.iter().map(|(name, _)| *name).collect();
        assert!(use_optimized_gemm(true, &all));
        assert!(!use_optimized_gemm(false, &all));
        assert!(!use_optimized_gemm(true, &all[..all.len() - 1]));
    }
}
