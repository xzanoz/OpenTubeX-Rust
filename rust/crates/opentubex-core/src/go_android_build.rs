//! Port of the pure decisions in `_scripts/go/build.mjs`.
//!
//! Caller boundary: removing/creating directories, running `go build` and
//! `go list`, reading license files, and joining paths with the platform
//! separator stay with the caller. This module fixes the ABI table, the
//! compiler path components, the environment overrides, the `go build`
//! arguments, and how `go list` output becomes license entries.

/// One Android ABI: its `GOARCH` and NDK compiler triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidTarget {
    pub abi: &'static str,
    pub go_arch: &'static str,
    pub triple: &'static str,
}

/// `androidTargets`, in declaration order; the default ABI list is its keys
/// joined with commas.
pub const ANDROID_TARGETS: &[AndroidTarget] = &[
    AndroidTarget {
        abi: "arm64-v8a",
        go_arch: "arm64",
        triple: "aarch64-linux-android",
    },
    AndroidTarget {
        abi: "armeabi-v7a",
        go_arch: "arm",
        triple: "armv7a-linux-androideabi",
    },
    AndroidTarget {
        abi: "x86_64",
        go_arch: "amd64",
        triple: "x86_64-linux-android",
    },
    AndroidTarget {
        abi: "x86",
        go_arch: "386",
        triple: "i686-linux-android",
    },
];

pub const DEFAULT_ABIS: &str = "arm64-v8a,armeabi-v7a,x86_64,x86";
pub const BUILD_TIMEOUT_MS: u64 = 180_000;
/// Directories removed from the output before building, in order.
pub const CLEANED_DIRS: [&str; 2] = ["jniLibs", "licenses"];

/// The NDK prebuilt host directory for `process.platform`. Any other
/// platform maps to JS `undefined`, which makes the original's `path.join`
/// throw; here it is `None`.
pub fn ndk_host(platform: &str) -> Option<&'static str> {
    match platform {
        "linux" => Some("linux-x86_64"),
        "darwin" => Some("darwin-x86_64"),
        "win32" => Some("windows-x86_64"),
        _ => None,
    }
}

/// One ABI's build plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbiBuild {
    pub abi: String,
    /// `join(output, 'jniLibs', abi)` as path components.
    pub directory: Vec<String>,
    /// Environment overrides over the caller's inherited environment, in
    /// the original's order. `GOARM` is `7` for every ABI, as written.
    pub env: Vec<(String, String)>,
    /// The full `go` argument list.
    pub args: Vec<String>,
}

/// Extra Go build options; empty strings are falsy in JS and add nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtraBuild<'a> {
    pub tags: Option<&'a str>,
    pub linker_flags: Option<&'a str>,
}

fn compiler_components(ndk: &str, host: &str, triple: &str, platform: &str) -> Vec<String> {
    let suffix = if platform == "win32" { ".cmd" } else { "" };
    vec![
        ndk.to_owned(),
        "toolchains".to_owned(),
        "llvm".to_owned(),
        "prebuilt".to_owned(),
        host.to_owned(),
        "bin".to_owned(),
        format!("{triple}26-clang{suffix}"),
    ]
}

/// Plans one `go build` per ABI in `abis` (the comma-separated argument, or
/// [`DEFAULT_ABIS`] when the caller passes `None`).
///
/// JS splits on every comma, so an empty string is one empty ABI and a
/// trailing comma adds one; both throw `Unsupported Android Go ABI: `.
/// The caller joins path components with its platform separator (the `CC`
/// value arrives pre-joined through `join_path`) and runs the builds in
/// order; the original returns the last ABI's options. An unknown platform
/// fails before any ABI is checked, where the original's `path.join`
/// throws on the undefined host.
pub fn plan_android_go_builds(
    output: &str,
    executable: &str,
    ndk: &str,
    platform: &str,
    abis: Option<&str>,
    extra: ExtraBuild<'_>,
    join_path: &dyn Fn(&[String]) -> String,
) -> Result<Vec<AbiBuild>, String> {
    let host = ndk_host(platform)
        .ok_or_else(|| format!("Unsupported Android Go build platform: {platform}"))?;
    let mut builds = Vec::new();
    for abi in abis.unwrap_or(DEFAULT_ABIS).split(',') {
        let target = ANDROID_TARGETS
            .iter()
            .find(|target| target.abi == abi)
            .ok_or_else(|| format!("Unsupported Android Go ABI: {abi}"))?;
        let directory = vec![output.to_owned(), "jniLibs".to_owned(), abi.to_owned()];
        let compiler = compiler_components(ndk, host, target.triple, platform);
        let env = vec![
            ("GOOS".to_owned(), "android".to_owned()),
            ("GOARCH".to_owned(), target.go_arch.to_owned()),
            ("GOARM".to_owned(), "7".to_owned()),
            ("CGO_ENABLED".to_owned(), "1".to_owned()),
            ("CC".to_owned(), join_path(&compiler)),
        ];
        let mut args: Vec<String> = [
            "build",
            "-mod=readonly",
            "-trimpath",
            "-buildvcs=false",
            "-buildmode=pie",
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
        if let Some(tags) = extra.tags.filter(|tags| !tags.is_empty()) {
            args.push(format!("-tags={tags}"));
        }
        // `-ldflags=-s -w -buildid=` plus ` ${linkerFlags}` when present:
        // the space lands after `-buildid=`, exactly as written.
        let linker = match extra.linker_flags.filter(|flags| !flags.is_empty()) {
            Some(flags) => format!(" {flags}"),
            None => String::new(),
        };
        args.push(format!("-ldflags=-s -w -buildid={linker}"));
        args.push("-o".to_owned());
        let mut output_file = directory.clone();
        output_file.push(executable.to_owned());
        args.push(join_path(&output_file));
        args.push(".".to_owned());
        builds.push(AbiBuild {
            abi: abi.to_owned(),
            directory,
            env,
            args,
        });
    }
    Ok(builds)
}

/// JS `String.prototype.trim` whitespace, including the byte order mark.
fn is_js_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// JS default `Array.prototype.sort` order: UTF-16 code units.
fn js_sort(values: &mut [String]) {
    values.sort_by(|a, b| {
        a.encode_utf16()
            .collect::<Vec<u16>>()
            .cmp(&b.encode_utf16().collect::<Vec<u16>>())
    });
}

/// One module from `go list` output: `path|directory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoModule {
    pub name: String,
    /// `None` when the line has no `|`, where JS destructures `undefined`.
    pub directory: Option<String>,
}

/// `[...new Set(stdout.trim().split('\n').filter(Boolean))].sort()`, then
/// each line split on `|`: extra `|` parts are dropped, as destructuring
/// drops them. Whitespace-only lines survive `filter(Boolean)`.
pub fn parse_go_modules(stdout: &str) -> Vec<GoModule> {
    let trimmed = stdout.trim_matches(is_js_whitespace);
    let mut lines: Vec<String> = Vec::new();
    for line in trimmed.split('\n') {
        if !line.is_empty() && !lines.iter().any(|seen| seen == line) {
            lines.push(line.to_owned());
        }
    }
    js_sort(&mut lines);
    lines
        .iter()
        .map(|line| {
            let mut parts = line.split('|');
            GoModule {
                name: parts.next().unwrap_or_default().to_owned(),
                directory: parts.next().map(str::to_owned),
            }
        })
        .collect()
}

fn fold_case(ch: char) -> char {
    // The non-ASCII folds JS case-insensitive matching applies here.
    match ch {
        'ſ' => 's',
        '\u{212a}' => 'k',
        ch => ch.to_ascii_lowercase(),
    }
}

/// `/^(license|copying|notice)(\.|$)/i` on a file name.
pub fn is_license_file(file: &str) -> bool {
    let folded: String = file.chars().map(fold_case).collect();
    ["license", "copying", "notice"].iter().any(|prefix| {
        folded
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

/// The license files among a directory listing, JS-sorted.
pub fn license_files(files: &[&str]) -> Vec<String> {
    let mut matched: Vec<String> = files
        .iter()
        .filter(|file| is_license_file(file))
        .map(|file| (*file).to_owned())
        .collect();
    js_sort(&mut matched);
    matched
}

/// The error when a linked module ships no license file.
pub fn missing_license_error(module_name: &str) -> String {
    format!("Missing Go dependency license: {module_name}")
}

/// One license entry: `${name} (${file})\n${contents}`.
pub fn license_entry(module_name: &str, file: &str, contents: &str) -> String {
    format!("{module_name} ({file})\n{contents}")
}

/// The trailing entry for Go's own license.
pub fn go_stdlib_entry(contents: &str) -> String {
    format!("Go standard library\n{contents}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(components: &[String]) -> String {
        components.join("/")
    }

    fn plan(
        platform: &str,
        abis: Option<&str>,
        extra: ExtraBuild<'_>,
    ) -> Result<Vec<AbiBuild>, String> {
        plan_android_go_builds(
            "out",
            "libopentubex_cast.so",
            "/opt/ndk",
            platform,
            abis,
            extra,
            &join,
        )
    }

    #[test]
    fn default_abis_build_all_four_in_order() {
        let builds = plan("linux", None, ExtraBuild::default()).unwrap();
        let abis: Vec<&str> = builds.iter().map(|build| build.abi.as_str()).collect();
        assert_eq!(abis, ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"]);
        assert_eq!(builds[0].directory, ["out", "jniLibs", "arm64-v8a"]);
        assert_eq!(
            builds[0].env,
            [
                ("GOOS".to_owned(), "android".to_owned()),
                ("GOARCH".to_owned(), "arm64".to_owned()),
                ("GOARM".to_owned(), "7".to_owned()),
                ("CGO_ENABLED".to_owned(), "1".to_owned()),
                (
                    "CC".to_owned(),
                    "/opt/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang"
                        .to_owned()
                ),
            ]
        );
        assert_eq!(
            builds[0].args,
            [
                "build",
                "-mod=readonly",
                "-trimpath",
                "-buildvcs=false",
                "-buildmode=pie",
                "-ldflags=-s -w -buildid=",
                "-o",
                "out/jniLibs/arm64-v8a/libopentubex_cast.so",
                ".",
            ]
        );
    }

    #[test]
    fn windows_compiler_gets_cmd_suffix_and_host() {
        let builds = plan("win32", Some("x86"), ExtraBuild::default()).unwrap();
        assert_eq!(builds.len(), 1);
        let cc = &builds[0].env[4].1;
        assert!(cc.contains("windows-x86_64"), "{cc}");
        assert!(cc.ends_with("i686-linux-android26-clang.cmd"), "{cc}");
        assert_eq!(builds[0].env[1].1, "386");
    }

    #[test]
    fn darwin_host_and_arm_goarch() {
        let builds = plan("darwin", Some("armeabi-v7a"), ExtraBuild::default()).unwrap();
        assert!(builds[0].env[4].1.contains("darwin-x86_64"));
        assert!(builds[0].env[4]
            .1
            .contains("armv7a-linux-androideabi26-clang"));
        assert_eq!(builds[0].env[1].1, "arm");
    }

    #[test]
    fn tags_and_linker_flags_land_exactly() {
        let extra = ExtraBuild {
            tags: Some("casttestroot"),
            linker_flags: Some("-X main.castTestRoot=AAAA"),
        };
        let builds = plan("linux", Some("x86_64"), extra).unwrap();
        assert_eq!(builds[0].args[5], "-tags=casttestroot");
        assert_eq!(
            builds[0].args[6],
            "-ldflags=-s -w -buildid= -X main.castTestRoot=AAAA"
        );
    }

    #[test]
    fn empty_tags_and_flags_are_falsy() {
        let extra = ExtraBuild {
            tags: Some(""),
            linker_flags: Some(""),
        };
        let builds = plan("linux", Some("x86_64"), extra).unwrap();
        assert_eq!(builds[0].args.len(), 9);
        assert_eq!(builds[0].args[5], "-ldflags=-s -w -buildid=");
    }

    #[test]
    fn unsupported_abi_errors_like_js() {
        assert_eq!(
            plan("linux", Some("mips"), ExtraBuild::default()).unwrap_err(),
            "Unsupported Android Go ABI: mips"
        );
        // ''.split(',') is [''], and a trailing comma adds an empty ABI.
        assert_eq!(
            plan("linux", Some(""), ExtraBuild::default()).unwrap_err(),
            "Unsupported Android Go ABI: "
        );
        assert_eq!(
            plan("linux", Some("x86,"), ExtraBuild::default()).unwrap_err(),
            "Unsupported Android Go ABI: "
        );
        // Case and spaces are not normalized.
        assert!(plan("linux", Some("X86"), ExtraBuild::default()).is_err());
        assert!(plan("linux", Some("x86, x86_64"), ExtraBuild::default()).is_err());
    }

    #[test]
    fn unknown_platform_fails_before_abi_check() {
        assert!(plan("freebsd", Some("mips"), ExtraBuild::default()).is_err());
        assert_eq!(ndk_host("freebsd"), None);
    }

    #[test]
    fn parse_go_modules_dedupes_sorts_and_splits() {
        let stdout = "example.com/b|/mod/b\nexample.com/a|/mod/a\nexample.com/b|/mod/b\n\n";
        assert_eq!(
            parse_go_modules(stdout),
            [
                GoModule {
                    name: "example.com/a".to_owned(),
                    directory: Some("/mod/a".to_owned()),
                },
                GoModule {
                    name: "example.com/b".to_owned(),
                    directory: Some("/mod/b".to_owned()),
                },
            ]
        );
    }

    #[test]
    fn parse_go_modules_edge_lines() {
        assert!(parse_go_modules("").is_empty());
        assert!(parse_go_modules("  \n\t").is_empty());
        // A line without '|' has no directory; extra parts are dropped.
        let modules = parse_go_modules("lonely\na|b|c");
        assert_eq!(modules[0].name, "a");
        assert_eq!(modules[0].directory.as_deref(), Some("b"));
        assert_eq!(modules[1].name, "lonely");
        assert_eq!(modules[1].directory, None);
        // A whitespace-only interior line is truthy and survives.
        let modules = parse_go_modules("a|/a\n \nb|/b");
        assert_eq!(modules.len(), 3);
        assert_eq!(modules[0].name, " ");
    }

    #[test]
    fn license_file_matching() {
        for file in [
            "LICENSE",
            "license",
            "License.txt",
            "COPYING",
            "copying.md",
            "NOTICE",
            "notice.txt",
        ] {
            assert!(is_license_file(file), "{file}");
        }
        for file in [
            "LICENSE-MIT",
            "licenses",
            "my-license",
            "README.md",
            "notice2",
        ] {
            assert!(!is_license_file(file), "{file}");
        }
    }

    #[test]
    fn license_files_sorted_js_order() {
        // JS sorts by UTF-16 code units: uppercase before lowercase.
        assert_eq!(
            license_files(&["notice.txt", "README", "LICENSE", "copying"]),
            ["LICENSE", "copying", "notice.txt"]
        );
        assert!(license_files(&["README.md"]).is_empty());
    }

    #[test]
    fn license_entry_formats() {
        assert_eq!(
            missing_license_error("example.com/a"),
            "Missing Go dependency license: example.com/a"
        );
        assert_eq!(
            license_entry("example.com/a", "LICENSE", "MIT"),
            "example.com/a (LICENSE)\nMIT"
        );
        assert_eq!(go_stdlib_entry("BSD"), "Go standard library\nBSD");
    }
}
