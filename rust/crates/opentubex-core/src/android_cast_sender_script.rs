//! Port of the pure argument handling in `_scripts/android/castSender.mjs`.
//!
//! Caller boundary: reading the test-root PEM file, base64-encoding it,
//! running the Android Go build, and writing the license bundle stay with
//! the caller. This module fixes the argument positions, the usage error,
//! and the extra build options a test root adds.

pub const USAGE_ERROR: &str =
    "Usage: node _scripts/android/castSender.mjs OUTPUT NDK [ABIS] [TEST_ROOT_PEM]";

/// The script's arguments after `process.argv.slice(2)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidCastSenderArgs {
    pub output: String,
    pub ndk: String,
    /// Passed through untouched; the Go build applies its own default when
    /// this is `None`. An empty string is kept, as JS keeps it.
    pub abis: Option<String>,
    /// Path of the receiver test's temporary root PEM, when given.
    pub test_root: Option<String>,
}

/// Destructures `[output, ndk, abis, testRoot]`; arguments past the fourth
/// are ignored, as in JS. Missing or empty `output`/`ndk` throw the usage
/// error (`if (!output || !ndk)`), so an empty string counts as missing.
pub fn parse_args(args: &[&str]) -> Result<AndroidCastSenderArgs, &'static str> {
    let output = args.first().copied().unwrap_or("");
    let ndk = args.get(1).copied().unwrap_or("");
    if output.is_empty() || ndk.is_empty() {
        return Err(USAGE_ERROR);
    }
    Ok(AndroidCastSenderArgs {
        output: output.to_owned(),
        ndk: ndk.to_owned(),
        abis: args.get(2).map(|value| (*value).to_owned()),
        test_root: args.get(3).map(|value| (*value).to_owned()),
    })
}

/// The extra Go build options: empty without a test root, otherwise the
/// `casttestroot` tag plus a linker flag carrying the root's base64.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CastSenderBuildOptions {
    pub tags: Option<String>,
    pub linker_flags: Option<String>,
}

/// `testRoot ? { tags: 'casttestroot', linkerFlags: ... } : {}`. An empty
/// test-root path is falsy in JS and adds nothing, even though the caller
/// would have read the file only in the truthy branch. The caller supplies
/// the PEM contents already base64-encoded, as `Buffer.toString('base64')`
/// produces: standard alphabet, padded, no line breaks.
pub fn build_options(test_root: Option<&str>, test_root_base64: &str) -> CastSenderBuildOptions {
    match test_root {
        Some(path) if !path.is_empty() => CastSenderBuildOptions {
            tags: Some("casttestroot".to_owned()),
            linker_flags: Some(format!("-X main.castTestRoot={test_root_base64}")),
        },
        _ => CastSenderBuildOptions::default(),
    }
}

/// The built library's file name inside the output directory.
pub const LIBRARY_NAME: &str = "libopentubex_cast.so";

/// Where the license bundle goes: `join(output, 'licenses')`. The caller
/// joins with the platform separator; this is the final component.
pub const LICENSES_DIR: &str = "licenses";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_four_arguments() {
        let args = parse_args(&["out", "/opt/ndk", "arm64-v8a,x86_64", "root.pem"]).unwrap();
        assert_eq!(args.output, "out");
        assert_eq!(args.ndk, "/opt/ndk");
        assert_eq!(args.abis.as_deref(), Some("arm64-v8a,x86_64"));
        assert_eq!(args.test_root.as_deref(), Some("root.pem"));
    }

    #[test]
    fn optional_arguments_default_to_none() {
        let args = parse_args(&["out", "/opt/ndk"]).unwrap();
        assert_eq!(args.abis, None);
        assert_eq!(args.test_root, None);
    }

    #[test]
    fn missing_or_empty_required_arguments_throw_usage() {
        for args in [
            vec![],
            vec!["out"],
            vec!["", "/opt/ndk"],
            vec!["out", ""],
            vec!["", ""],
        ] {
            assert_eq!(parse_args(&args), Err(USAGE_ERROR), "{args:?}");
        }
    }

    #[test]
    fn empty_optional_arguments_are_kept() {
        // Only output/ndk are checked for truthiness; '' abis/testRoot pass
        // through to the build and the ternary below.
        let args = parse_args(&["out", "/opt/ndk", "", ""]).unwrap();
        assert_eq!(args.abis.as_deref(), Some(""));
        assert_eq!(args.test_root.as_deref(), Some(""));
    }

    #[test]
    fn extra_arguments_are_ignored() {
        let args = parse_args(&["out", "/opt/ndk", "x86", "root.pem", "surprise"]).unwrap();
        assert_eq!(args.test_root.as_deref(), Some("root.pem"));
    }

    #[test]
    fn no_test_root_means_no_extra_options() {
        assert_eq!(
            build_options(None, "AAAA"),
            CastSenderBuildOptions::default()
        );
        assert_eq!(
            build_options(Some(""), "AAAA"),
            CastSenderBuildOptions::default()
        );
    }

    #[test]
    fn test_root_adds_tag_and_linker_flag() {
        let options = build_options(Some("root.pem"), "LS0tLS1CRUdJTi0tLS0t");
        assert_eq!(options.tags.as_deref(), Some("casttestroot"));
        assert_eq!(
            options.linker_flags.as_deref(),
            Some("-X main.castTestRoot=LS0tLS1CRUdJTi0tLS0t")
        );
    }

    #[test]
    fn names_match_the_script() {
        assert_eq!(LIBRARY_NAME, "libopentubex_cast.so");
        assert_eq!(LICENSES_DIR, "licenses");
    }
}
