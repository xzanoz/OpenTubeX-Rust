//! The tvOS native host's shapes, ported from `src/tvos/runtime/native.js`.
//!
//! Caller boundary: the host itself (the tvOS app's `JSContext` bridge, or
//! the Node harness) stays with the caller, which provides the functions
//! the typedef names: `request`, `cancelRequest`, `setTimer`,
//! `clearTimer`, `randomBytes`, `log`, `digest`, `hmac`, `pbkdf2`,
//! `aesGcm`, `transformCompression`, `readFile`, `writeFile`,
//! `appendFile`, `removeFile`, `fileExists`, `readResource`,
//! `callPlugin`, `hasPlugin`, and `evaluateIsolated`. This module carries
//! the data those functions exchange and the one decision the file makes:
//! without a host, the core does not start. No JavaScript unit test covers
//! this file directly, so the tests below follow the source.

/// The error the original throws when the host is missing.
pub const NATIVE_HOST_MISSING_ERROR: &str = "The OpenTubeX core needs its native host";

/// How a native request follows redirects, as the typedef spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeRedirect {
    Follow,
    Manual,
    Error,
}

impl NativeRedirect {
    /// The string the host receives.
    pub fn as_str(self) -> &'static str {
        match self {
            NativeRedirect::Follow => "follow",
            NativeRedirect::Manual => "manual",
            NativeRedirect::Error => "error",
        }
    }

    /// Reads the typedef's string back; anything else is `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "follow" => Some(NativeRedirect::Follow),
            "manual" => Some(NativeRedirect::Manual),
            "error" => Some(NativeRedirect::Error),
            _ => None,
        }
    }
}

/// The compression formats `transformCompression` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeCompressionFormat {
    Gzip,
    Deflate,
    DeflateRaw,
}

impl NativeCompressionFormat {
    /// The string the host receives.
    pub fn as_str(self) -> &'static str {
        match self {
            NativeCompressionFormat::Gzip => "gzip",
            NativeCompressionFormat::Deflate => "deflate",
            NativeCompressionFormat::DeflateRaw => "deflate-raw",
        }
    }

    /// Reads the typedef's string back; anything else is `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "gzip" => Some(NativeCompressionFormat::Gzip),
            "deflate" => Some(NativeCompressionFormat::Deflate),
            "deflate-raw" => Some(NativeCompressionFormat::DeflateRaw),
            _ => None,
        }
    }
}

/// A request the core hands the host. The body travels beside it, as in
/// the original's `request(request, body, callback)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeRequest {
    pub id: i64,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub redirect: NativeRedirect,
}

/// The head of the host's response; the body travels beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeResponseHead {
    pub status: i64,
    pub status_text: Option<String>,
    pub url: String,
    pub redirected: Option<bool>,
    pub headers: Vec<(String, String)>,
}

/// The host values the core reads directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeHostInfo {
    /// The user's preferred languages.
    pub languages: Vec<String>,
    pub user_agent: String,
    pub platform: String,
}

/// The original's startup check: `native` is whatever the host set before
/// the bundle runs, and a missing host throws. The caller passes its host
/// handle as `Some`, or `None` when the host set nothing.
pub fn require_native_host<T>(host: Option<T>) -> Result<T, &'static str> {
    host.ok_or(NATIVE_HOST_MISSING_ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_host_stops_the_core() {
        let missing: Option<NativeHostInfo> = None;
        assert_eq!(
            require_native_host(missing),
            Err("The OpenTubeX core needs its native host")
        );
        let info = NativeHostInfo {
            languages: vec!["de-DE".to_string()],
            user_agent: "OpenTubeX tvOS".to_string(),
            platform: "tvos".to_string(),
        };
        assert_eq!(require_native_host(Some(info.clone())), Ok(info));
    }

    #[test]
    fn redirect_and_compression_strings_round_trip() {
        for redirect in [
            NativeRedirect::Follow,
            NativeRedirect::Manual,
            NativeRedirect::Error,
        ] {
            assert_eq!(NativeRedirect::parse(redirect.as_str()), Some(redirect));
        }
        assert_eq!(NativeRedirect::parse("sometimes"), None);
        for format in [
            NativeCompressionFormat::Gzip,
            NativeCompressionFormat::Deflate,
            NativeCompressionFormat::DeflateRaw,
        ] {
            assert_eq!(
                NativeCompressionFormat::parse(format.as_str()),
                Some(format)
            );
        }
        assert_eq!(NativeCompressionFormat::parse("zstd"), None);
    }
}
