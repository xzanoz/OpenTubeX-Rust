//! `contentTypeFromFileExtension` from `src/main/index.js`, used by the
//! `app://bundle` protocol handler. Tests mirror
//! `tests/unit/app-protocol-wasm.test.mjs`.

/// MIME type the app protocol serves for a file extension (the part after
/// the last `.` in the pathname). Unknown extensions are octet-stream.
pub fn content_type_from_file_extension(extension: &str) -> &'static str {
    match extension {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        // Streaming WebAssembly compilation requires exactly this type.
        "wasm" => "application/wasm",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_is_served_with_streaming_compilation_mime_type() {
        // The JS test compiles an empty module from a Response carrying
        // this header; the header value is the part ported here.
        assert_eq!(content_type_from_file_extension("wasm"), "application/wasm");
    }

    #[test]
    fn known_and_unknown_extensions() {
        assert_eq!(content_type_from_file_extension("html"), "text/html");
        assert_eq!(content_type_from_file_extension("js"), "text/javascript");
        assert_eq!(
            content_type_from_file_extension("bin"),
            "application/octet-stream"
        );
        assert_eq!(
            content_type_from_file_extension(""),
            "application/octet-stream"
        );
    }
}
