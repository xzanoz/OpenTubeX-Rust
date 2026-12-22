//! Port of `_scripts/rspack/botGuardScript.config.js`: the Rspack
//! configuration that bundles the BotGuard script.
//!
//! Caller boundary: Rspack itself, reading the entry source, and writing
//! the bundle stay with the caller. It supplies the configuration
//! directory (`__dirname`), builds with the values fixed here, and uses
//! the output as a function body, which is why the mode is always
//! production: the debug output does not work for that. Paths are
//! POSIX-style strings. No JavaScript unit test covers this file, so
//! the tests below follow the source.

/// The configuration name, which is also the entry name and therefore
/// the output file stem.
pub const NAME: &str = "botGuardScript";

/// Always production, whatever the surrounding build mode is.
pub const MODE: &str = "production";

/// No source maps: `devtool: false`.
pub const DEVTOOL: bool = false;

/// The bundle runs in a web page: `target: 'web'`.
pub const TARGET: &str = "web";

/// The output file name pattern: `'[name].js'`.
pub const OUTPUT_FILENAME_PATTERN: &str = "[name].js";

/// The library type of the output: a modern ES module.
pub const LIBRARY_TYPE: &str = "modern-module";

/// The output is an ES module: `output.module: true`.
pub const OUTPUT_MODULE: bool = true;

/// The entry source relative to the configuration directory:
/// `../../src/botGuardScript.js`, two levels up from `_scripts/rspack`.
pub const ENTRY_RELATIVE_PATH: &str = "../../src/botGuardScript.js";

/// The output directory relative to the configuration directory:
/// `../../dist`.
pub const OUTPUT_RELATIVE_PATH: &str = "../../dist";

/// Resolves a relative path against a directory the way `path.join`
/// does for the shapes this configuration uses: `.` segments drop,
/// `..` climbs one level and stays at the filesystem root when there
/// is nothing left to climb, and duplicate separators collapse.
pub fn join_relative(directory: &str, relative: &str) -> String {
    let absolute = directory.starts_with('/');
    let mut parts: Vec<&str> = directory
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            _ => parts.push(part),
        }
    }
    if absolute {
        format!("/{}", parts.join("/"))
    } else if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// The entry file Rspack bundles: `path.join(__dirname,
/// '../../src/botGuardScript.js')`.
pub fn entry_path(config_directory: &str) -> String {
    join_relative(config_directory, ENTRY_RELATIVE_PATH)
}

/// The directory the bundle is written to: `path.join(__dirname,
/// '../../dist')`.
pub fn output_path(config_directory: &str) -> String {
    join_relative(config_directory, OUTPUT_RELATIVE_PATH)
}

/// The emitted file name: the `[name]` placeholder of
/// [`OUTPUT_FILENAME_PATTERN`] filled with the entry name. Only the
/// first placeholder is replaced, as Rspack substitutes each occurrence
/// of the tokens it knows and this pattern has one.
pub fn output_filename(entry_name: &str) -> String {
    OUTPUT_FILENAME_PATTERN.replacen("[name]", entry_name, 1)
}

/// The full path of the emitted bundle under the output directory.
pub fn output_file(config_directory: &str) -> String {
    join_relative(&output_path(config_directory), &output_filename(NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_and_output_resolve_from_the_config_directory() {
        assert_eq!(
            entry_path("/repo/_scripts/rspack"),
            "/repo/src/botGuardScript.js"
        );
        assert_eq!(output_path("/repo/_scripts/rspack"), "/repo/dist");
        assert_eq!(
            output_file("/repo/_scripts/rspack"),
            "/repo/dist/botGuardScript.js"
        );
        assert_eq!(
            entry_path("/repo/_scripts/rspack/"),
            "/repo/src/botGuardScript.js"
        );
        assert_eq!(entry_path("_scripts/rspack"), "src/botGuardScript.js");
        assert_eq!(output_path("_scripts/rspack"), "dist");
    }

    #[test]
    fn climbing_past_the_root_stays_at_the_root() {
        assert_eq!(join_relative("/", "../../dist"), "/dist");
        assert_eq!(join_relative("/rspack", "../../dist"), "/dist");
        // A relative directory keeps the climbs it cannot resolve.
        assert_eq!(join_relative("rspack", "../../dist"), "../dist");
        assert_eq!(join_relative(".", "dist"), "dist");
        assert_eq!(join_relative("/repo", "./dist//x"), "/repo/dist/x");
        assert_eq!(join_relative("/repo", "."), "/repo");
    }

    #[test]
    fn configuration_values_match_the_source() {
        assert_eq!(NAME, "botGuardScript");
        assert_eq!(MODE, "production");
        assert_eq!(TARGET, "web");
        assert_eq!(LIBRARY_TYPE, "modern-module");
        assert_eq!((DEVTOOL, OUTPUT_MODULE), (false, true));
        assert_eq!(output_filename(NAME), "botGuardScript.js");
        assert_eq!(output_filename("other"), "other.js");
    }
}
