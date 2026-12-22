//! Port of `_scripts/build/clean.mjs`: the directories `pnpm run clean`
//! removes.
//!
//! Caller boundary: the script directory (`import.meta.dirname`) and
//! the removals themselves stay with the caller. It resolves the
//! repository root two levels above the script directory, removes every
//! target from [`clean_targets`] with the options fixed here, and starts
//! them together as the original's `Promise.all` does. Paths are
//! POSIX-style strings. No JavaScript unit test covers this file, so
//! the tests below follow the source.

/// How each target is removed: `rm(path, { recursive: true, force: true })`,
/// so a missing directory is not an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoveOptions {
    pub recursive: bool,
    pub force: bool,
}

/// The removal options every target shares.
pub const REMOVE_OPTIONS: RemoveOptions = RemoveOptions {
    recursive: true,
    force: true,
};

/// The target directories relative to the repository root, in source
/// order: the build and distribution output, the Rspack cache
/// (development and E2E builds keep it between runs, see
/// `persistentCache.js`, but a clean removes it), and the native helper
/// cache (see `buildCache.mjs`).
pub const CLEAN_TARGETS: [&str; 4] = [
    "build",
    "dist",
    "node_modules/.cache/rspack",
    ".cache/native",
];

fn join(base: &str, part: &str) -> String {
    if base.is_empty() {
        part.to_string()
    } else if base.ends_with('/') {
        format!("{base}{part}")
    } else {
        format!("{base}/{part}")
    }
}

/// The repository root the script cleans: `join(import.meta.dirname,
/// '../..')`, two levels above `_scripts/build`. The caller passes the
/// script directory; `..` segments are resolved here, and climbing past
/// the filesystem root stays at the root, as `path.join` does.
pub fn repository_root(script_directory: &str) -> String {
    let mut parts: Vec<&str> = script_directory
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    for _ in 0..2 {
        parts.pop();
    }
    if script_directory.starts_with('/') {
        format!("/{}", parts.join("/"))
    } else if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Every directory to remove under `root`, in source order. All four
/// removals start together; a failure of one does not stop the others
/// from having started, and `force` makes a missing target succeed.
pub fn clean_targets(root: &str) -> Vec<String> {
    CLEAN_TARGETS
        .iter()
        .map(|target| join(root, target))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_two_levels_above_the_script() {
        assert_eq!(repository_root("/repo/_scripts/build"), "/repo");
        assert_eq!(repository_root("/repo/_scripts/build/"), "/repo");
        assert_eq!(repository_root("_scripts/build"), ".");
        assert_eq!(repository_root("a/b/c/d"), "a/b");
        // Climbing past the root stays at the root.
        assert_eq!(repository_root("/build"), "/");
        assert_eq!(repository_root("/"), "/");
    }

    #[test]
    fn targets_are_the_four_output_and_cache_directories() {
        assert_eq!(
            clean_targets("/repo"),
            [
                "/repo/build",
                "/repo/dist",
                "/repo/node_modules/.cache/rspack",
                "/repo/.cache/native",
            ]
        );
        assert_eq!(clean_targets("/repo/")[0], "/repo/build");
        assert_eq!(clean_targets("/")[1], "/dist");
        assert_eq!(clean_targets("")[2], "node_modules/.cache/rspack");
        assert_eq!(clean_targets(".")[3], "./.cache/native");
    }

    #[test]
    fn removal_is_recursive_and_forced() {
        assert_eq!(
            REMOVE_OPTIONS,
            RemoveOptions {
                recursive: true,
                force: true
            }
        );
        assert_eq!(CLEAN_TARGETS.len(), 4);
    }
}
