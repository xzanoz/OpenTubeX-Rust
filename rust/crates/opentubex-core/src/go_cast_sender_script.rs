//! Port of the pure decisions in `_scripts/go/castSender.mjs`.
//!
//! Caller boundary: reading the cast-sender directory and license files,
//! the build cache, running `go build`, and writing the license bundle stay
//! with the caller. This module fixes which files are build inputs, the
//! platform/architecture mapping, the cache key parts, the environment
//! overrides, and the license bundle's tail entries.

/// Files in `_scripts/go/cast-sender` that determine the desktop build:
/// `/\.(go|mod|sum|pem|LICENSE)$/` on the file name. The match is
/// case-sensitive, so `LICENSE` counts but `license` and `main.GO` do not,
/// and a name that is only the extension (`.go`) still matches.
pub fn is_cast_sender_input(file: &str) -> bool {
    [".go", ".mod", ".sum", ".pem", ".LICENSE"]
        .iter()
        .any(|suffix| file.ends_with(suffix))
}

/// `getCastSenderInputs`: matching files JS-sorted (UTF-16 code units) and
/// prefixed, then the two build scripts appended unsorted.
pub fn cast_sender_inputs(files: &[&str]) -> Vec<String> {
    let mut matched: Vec<String> = files
        .iter()
        .filter(|file| is_cast_sender_input(file))
        .map(|file| (*file).to_owned())
        .collect();
    matched.sort_by(|a, b| {
        a.encode_utf16()
            .collect::<Vec<u16>>()
            .cmp(&b.encode_utf16().collect::<Vec<u16>>())
    });
    let mut inputs: Vec<String> = matched
        .iter()
        .map(|file| format!("_scripts/go/cast-sender/{file}"))
        .collect();
    inputs.push("_scripts/go/castSender.mjs".to_owned());
    inputs.push("_scripts/go/build.mjs".to_owned());
    inputs
}

/// The desktop build plan for one platform/architecture pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastSenderPlan {
    pub go_platform: &'static str,
    pub go_arch: &'static str,
    pub executable: &'static str,
    /// Cache outputs, in order.
    pub outputs: [&'static str; 2],
    /// Build-cache name: `cast-sender-${goPlatform}-${goArch}`.
    pub cache_name: String,
    /// Environment overrides over the caller's inherited environment.
    pub env: Vec<(String, String)>,
    pub timeout_ms: u64,
}

/// `prepareCastSender`'s mapping. Unknown platform or architecture throws
/// `Unsupported Cast sender platform: ${platform}/${arch}`; note `ia32`,
/// `arm`, and `win32` spelled `windows` are all unsupported. The executable
/// gets `.exe` only on `win32`.
pub fn cast_sender_plan(platform: &str, arch: &str) -> Result<CastSenderPlan, String> {
    let go_platform = match platform {
        "linux" => "linux",
        "darwin" => "darwin",
        "win32" => "windows",
        _ => {
            return Err(format!(
                "Unsupported Cast sender platform: {platform}/{arch}"
            ))
        }
    };
    let go_arch = match arch {
        "x64" => "amd64",
        "arm64" => "arm64",
        _ => {
            return Err(format!(
                "Unsupported Cast sender platform: {platform}/{arch}"
            ))
        }
    };
    let executable = if platform == "win32" {
        "opentubex-cast.exe"
    } else {
        "opentubex-cast"
    };
    Ok(CastSenderPlan {
        go_platform,
        go_arch,
        executable,
        outputs: [executable, "cast-sender-licenses.txt"],
        cache_name: format!("cast-sender-{go_platform}-{go_arch}"),
        env: vec![
            ("CGO_ENABLED".to_owned(), "0".to_owned()),
            ("GOOS".to_owned(), go_platform.to_owned()),
            ("GOARCH".to_owned(), go_arch.to_owned()),
        ],
        timeout_ms: 180_000,
    })
}

/// The `go build` arguments, with the caller's resolved output path.
pub fn go_build_args(output_executable: &str) -> Vec<String> {
    [
        "build",
        "-mod=readonly",
        "-trimpath",
        "-ldflags=-s -w",
        "-o",
        output_executable,
        ".",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect()
}

/// Inherited Go settings that change the binary, as cache-key values:
/// `${name}=${process.env[name] ?? ''}`. Unset and empty both render as
/// `name=`; the caller supplies each variable's value or `None`.
pub fn cache_env_values(values: &[Option<&str>; 4]) -> Vec<String> {
    ["GOAMD64", "GOARM64", "GOEXPERIMENT", "GOFLAGS"]
        .iter()
        .zip(values.iter())
        .map(|(name, value)| format!("{name}={}", value.unwrap_or("")))
        .collect()
}

/// The default output directory when the script is run without an argument:
/// `prepareCastSender(process.argv[2])` passes `undefined`, which selects
/// the `'dist'` default. An empty-string argument is kept as-is.
pub fn output_dir(argument: Option<&str>) -> &str {
    argument.unwrap_or("dist")
}

/// Whether the module is being run as the main script:
/// `process.argv[1] === fileURLToPath(import.meta.url)`.
pub fn is_main_script(argv1: Option<&str>, module_path: &str) -> bool {
    argv1 == Some(module_path)
}

/// The license bundle's final entries, appended after the dependency
/// licenses, and the join that writes them: entries separated by a blank
/// line, no trailing newline added.
pub fn chromium_license_entry(contents: &str) -> String {
    format!("Chromium Cast protocol definitions\n{contents}")
}

pub fn openscreen_license_entry(contents: &str) -> String {
    format!("OpenScreen Cast trust roots\n{contents}")
}

pub fn join_licenses(entries: &[String]) -> String {
    entries.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_file_matching_is_case_sensitive() {
        for file in [
            "main.go",
            "go.mod",
            "go.sum",
            "root.pem",
            "cast.LICENSE",
            ".go",
        ] {
            assert!(is_cast_sender_input(file), "{file}");
        }
        for file in ["license", "main.GO", "go.mod.bak", "notes.txt", "gogo"] {
            assert!(!is_cast_sender_input(file), "{file}");
        }
    }

    #[test]
    fn inputs_sorted_prefixed_then_scripts_appended() {
        let inputs = cast_sender_inputs(&[
            "main.go",
            "README.md",
            "go.mod",
            "cert.pem",
            "go.sum",
            "helper.go",
        ]);
        assert_eq!(
            inputs,
            [
                "_scripts/go/cast-sender/cert.pem",
                "_scripts/go/cast-sender/go.mod",
                "_scripts/go/cast-sender/go.sum",
                "_scripts/go/cast-sender/helper.go",
                "_scripts/go/cast-sender/main.go",
                "_scripts/go/castSender.mjs",
                "_scripts/go/build.mjs",
            ]
        );
    }

    #[test]
    fn inputs_with_no_matches_still_list_scripts() {
        assert_eq!(
            cast_sender_inputs(&["README.md"]),
            ["_scripts/go/castSender.mjs", "_scripts/go/build.mjs"]
        );
        assert_eq!(cast_sender_inputs(&[]).len(), 2);
    }

    #[test]
    fn plan_for_each_supported_platform() {
        let linux = cast_sender_plan("linux", "x64").unwrap();
        assert_eq!(linux.go_platform, "linux");
        assert_eq!(linux.go_arch, "amd64");
        assert_eq!(linux.executable, "opentubex-cast");
        assert_eq!(
            linux.outputs,
            ["opentubex-cast", "cast-sender-licenses.txt"]
        );
        assert_eq!(linux.cache_name, "cast-sender-linux-amd64");
        assert_eq!(linux.timeout_ms, 180_000);
        assert_eq!(
            linux.env,
            [
                ("CGO_ENABLED".to_owned(), "0".to_owned()),
                ("GOOS".to_owned(), "linux".to_owned()),
                ("GOARCH".to_owned(), "amd64".to_owned()),
            ]
        );

        let mac = cast_sender_plan("darwin", "arm64").unwrap();
        assert_eq!(mac.go_platform, "darwin");
        assert_eq!(mac.cache_name, "cast-sender-darwin-arm64");

        let windows = cast_sender_plan("win32", "x64").unwrap();
        assert_eq!(windows.go_platform, "windows");
        assert_eq!(windows.executable, "opentubex-cast.exe");
        assert_eq!(windows.outputs[0], "opentubex-cast.exe");
        assert_eq!(windows.cache_name, "cast-sender-windows-amd64");
    }

    #[test]
    fn unsupported_platform_or_arch_throws() {
        for (platform, arch) in [
            ("freebsd", "x64"),
            ("windows", "x64"),
            ("linux", "ia32"),
            ("linux", "arm"),
            ("", ""),
        ] {
            assert_eq!(
                cast_sender_plan(platform, arch).unwrap_err(),
                format!("Unsupported Cast sender platform: {platform}/{arch}")
            );
        }
    }

    #[test]
    fn build_args_exact() {
        assert_eq!(
            go_build_args("dist/opentubex-cast"),
            [
                "build",
                "-mod=readonly",
                "-trimpath",
                "-ldflags=-s -w",
                "-o",
                "dist/opentubex-cast",
                ".",
            ]
        );
    }

    #[test]
    fn cache_env_values_unset_and_empty_render_same() {
        assert_eq!(
            cache_env_values(&[None, Some(""), Some("v2"), None]),
            ["GOAMD64=", "GOARM64=", "GOEXPERIMENT=v2", "GOFLAGS="]
        );
    }

    #[test]
    fn output_dir_default_only_for_missing_argument() {
        assert_eq!(output_dir(None), "dist");
        assert_eq!(output_dir(Some("")), "");
        assert_eq!(output_dir(Some("release")), "release");
    }

    #[test]
    fn main_script_detection() {
        assert!(is_main_script(
            Some("/repo/_scripts/go/castSender.mjs"),
            "/repo/_scripts/go/castSender.mjs"
        ));
        assert!(!is_main_script(None, "/repo/_scripts/go/castSender.mjs"));
        assert!(!is_main_script(
            Some("/repo/_scripts/build/build.mjs"),
            "/repo/_scripts/go/castSender.mjs"
        ));
    }

    #[test]
    fn license_tail_entries_and_join() {
        let entries = vec![
            "dep (LICENSE)\nMIT".to_owned(),
            chromium_license_entry("BSD"),
            openscreen_license_entry("Apache"),
        ];
        assert_eq!(
            join_licenses(&entries),
            "dep (LICENSE)\nMIT\n\nChromium Cast protocol definitions\nBSD\n\nOpenScreen Cast trust roots\nApache"
        );
        assert_eq!(join_licenses(&[]), "");
    }
}
