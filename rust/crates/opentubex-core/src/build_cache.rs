//! Port of the pure decisions in `_scripts/build/buildCache.mjs`:
//! reusing a native helper built from the same inputs, so unchanged
//! helpers skip their toolchains while `.cache/native` is kept between
//! runs.
//!
//! Caller boundary: reading input files, computing the SHA-256 digest,
//! creating directories, running the build, renaming, copying and
//! removing all stay with the caller, as does generating the random
//! suffix of the temporary directory (`mkdtemp`). It feeds
//! [`hash_input`] to its hasher, reports which outputs exist, and acts
//! on the outcome [`prepare_outcome`] returns. Paths are POSIX-style
//! strings; the caller passes the repository root it resolved from the
//! script URL. No JavaScript unit test covers this file, so the tests
//! below follow the branches of the source.

/// Hex characters of the digest that name a cache entry:
/// `hash.digest('hex').slice(0, 24)`.
pub const KEY_HEX_LENGTH: usize = 24;

/// The exact byte stream the original feeds to SHA-256: for each input
/// file, its repository-relative path, a NUL, its contents and a NUL;
/// then each extra value (such as a tool version) and a NUL. The NUL
/// framing keeps a path, contents and value from running together into
/// a different split with the same bytes. File order matters, and a
/// value equal to a file entry still hashes differently because file
/// contents carry their own trailing NUL.
pub fn hash_input(files: &[(&str, &[u8])], values: &[&str]) -> Vec<u8> {
    let mut input = Vec::new();
    for (file, contents) in files {
        input.extend_from_slice(file.as_bytes());
        input.push(0);
        input.extend_from_slice(contents);
        input.push(0);
    }
    for value in values {
        input.extend_from_slice(value.as_bytes());
        input.push(0);
    }
    input
}

/// The cache key of a hex digest: its first [`KEY_HEX_LENGTH`]
/// characters, or the whole digest when it is shorter, as JS `slice`
/// does. Digests are ASCII hex, so characters and bytes agree.
pub fn cache_key(digest_hex: &str) -> &str {
    match digest_hex.char_indices().nth(KEY_HEX_LENGTH) {
        Some((index, _)) => &digest_hex[..index],
        None => digest_hex,
    }
}

fn join(base: &str, part: &str) -> String {
    if base.is_empty() {
        part.to_string()
    } else if base.ends_with('/') {
        format!("{base}{part}")
    } else {
        format!("{base}/{part}")
    }
}

/// The directory holding every cached build of one helper:
/// `<root>/.cache/native/<name>`, one directory per helper and target.
pub fn cache_parent(root: &str, name: &str) -> String {
    join(&join(&join(root, ".cache"), "native"), name)
}

/// The directory of one cached build: `<parent>/<key>`.
pub fn entry_directory(parent: &str, key: &str) -> String {
    join(parent, key)
}

/// The prefix of the temporary build directory inside the parent:
/// `${key}.tmp-`, to which `mkdtemp` appends its random suffix. Building
/// there and publishing whole keeps an interrupted or parallel build
/// from leaving or removing files the other is using.
pub fn temporary_prefix(key: &str) -> String {
    format!("{key}.tmp-")
}

/// Where outputs are copied to: `path.resolve(root, destination)`, so an
/// absolute destination stands and a relative one resolves against the
/// repository root. The caller passes normalized paths; `.` and `..`
/// segments are its to resolve, as `path.resolve` would.
pub fn destination_directory(root: &str, destination: &str) -> String {
    if destination.starts_with('/') {
        destination.to_string()
    } else {
        join(root, destination)
    }
}

/// Whether a cache entry is complete: every output exists
/// (`outputs.every(...)`). No outputs at all is trivially complete, so
/// such a build is never run.
pub fn is_complete(outputs_exist: &[bool]) -> bool {
    outputs_exist.iter().all(|exists| *exists)
}

/// How preparing a cache entry ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareOutcome {
    /// The entry was already complete; nothing was built.
    Cached,
    /// The build ran and its directory was renamed into place.
    Built,
    /// The build or its rename failed, but a parallel build had
    /// published the same inputs first, so the entry is complete and
    /// the error is swallowed.
    ParallelPublished,
    /// The build failed and no complete entry appeared; the error is
    /// rethrown.
    Failed,
}

/// The outcome of `prepare`, from what the caller observed: whether the
/// entry was complete before building, whether building and renaming
/// succeeded, and whether the entry is complete afterwards. The
/// temporary directory is removed in every case (`finally`), including
/// after a successful rename, when it no longer exists and the forced
/// removal is a no-op.
pub fn prepare_outcome(
    complete_before: bool,
    build_succeeded: bool,
    complete_after: bool,
) -> PrepareOutcome {
    if complete_before {
        PrepareOutcome::Cached
    } else if build_succeeded {
        PrepareOutcome::Built
    } else if complete_after {
        PrepareOutcome::ParallelPublished
    } else {
        PrepareOutcome::Failed
    }
}

/// Whether older cache entries are pruned after preparing: only in CI,
/// where builds run one at a time, and only after a build actually
/// published (a cached entry returns early and a failure throws, both
/// before the prune). Elsewhere another build could still be copying
/// an older entry, so they are left to `pnpm run clean`. The caller
/// reports whether `process.env.CI` is truthy, so values such as
/// `"false"` and `"0"` count as CI, and only a missing or empty value
/// does not.
pub fn should_prune(ci: Option<&str>, outcome: PrepareOutcome) -> bool {
    matches!(ci, Some(value) if !value.is_empty())
        && matches!(
            outcome,
            PrepareOutcome::Built | PrepareOutcome::ParallelPublished
        )
}

/// The entries a CI prune removes: every entry of the parent except the
/// one just published, in listing order.
pub fn pruned_entries<'a>(entries: &[&'a str], key: &str) -> Vec<&'a str> {
    entries
        .iter()
        .copied()
        .filter(|entry| *entry != key)
        .collect()
}

/// The copies that publish a build to its destination: each output from
/// the cache entry to the same name under the destination, in order.
pub fn output_copies(
    entry_directory: &str,
    destination: &str,
    outputs: &[&str],
) -> Vec<(String, String)> {
    outputs
        .iter()
        .map(|output| (join(entry_directory, output), join(destination, output)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_input_frames_files_and_values_with_nuls() {
        assert_eq!(hash_input(&[], &[]), Vec::<u8>::new());
        assert_eq!(
            hash_input(&[("a.rs", b"one"), ("b.rs", b"")], &["tool 1.0"]),
            b"a.rs\0one\0b.rs\0\0tool 1.0\0".to_vec()
        );
        // The framing separates splits that would otherwise collide.
        assert_ne!(
            hash_input(&[("a", b"b")], &[]),
            hash_input(&[("a\0b", b"")], &[])
        );
        assert_ne!(hash_input(&[], &["x"]), hash_input(&[("x", b"")], &[]));
        // Order is part of the identity.
        assert_ne!(
            hash_input(&[("a", b"1"), ("b", b"2")], &[]),
            hash_input(&[("b", b"2"), ("a", b"1")], &[])
        );
    }

    #[test]
    fn cache_key_is_the_first_24_hex_characters() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(cache_key(digest), "0123456789abcdef01234567");
        assert_eq!(cache_key("abc"), "abc");
        assert_eq!(cache_key(""), "");
        assert_eq!(cache_key(&"f".repeat(24)), "f".repeat(24));
    }

    #[test]
    fn paths_follow_the_cache_layout() {
        assert_eq!(
            cache_parent("/repo", "cast-sender-linux"),
            "/repo/.cache/native/cast-sender-linux"
        );
        assert_eq!(
            cache_parent("/repo/", "helper"),
            "/repo/.cache/native/helper"
        );
        assert_eq!(cache_parent("", "helper"), ".cache/native/helper");
        assert_eq!(
            entry_directory("/repo/.cache/native/helper", "abc123"),
            "/repo/.cache/native/helper/abc123"
        );
        assert_eq!(temporary_prefix("abc123"), "abc123.tmp-");
        assert_eq!(
            destination_directory("/repo", "build/helper"),
            "/repo/build/helper"
        );
        assert_eq!(destination_directory("/repo", "/opt/helper"), "/opt/helper");
        assert_eq!(destination_directory("/", "build"), "/build");
    }

    #[test]
    fn completeness_needs_every_output() {
        assert!(is_complete(&[true, true]));
        assert!(!is_complete(&[true, false]));
        assert!(!is_complete(&[false]));
        // `every` on an empty list is true: nothing is ever built.
        assert!(is_complete(&[]));
    }

    #[test]
    fn prepare_outcomes_cover_cache_build_parallel_and_failure() {
        assert_eq!(prepare_outcome(true, false, false), PrepareOutcome::Cached);
        assert_eq!(prepare_outcome(false, true, true), PrepareOutcome::Built);
        // A parallel build published first: the error is swallowed.
        assert_eq!(
            prepare_outcome(false, false, true),
            PrepareOutcome::ParallelPublished
        );
        assert_eq!(prepare_outcome(false, false, false), PrepareOutcome::Failed);
    }

    #[test]
    fn only_ci_prunes_and_only_after_publishing() {
        assert!(should_prune(Some("true"), PrepareOutcome::Built));
        assert!(should_prune(
            Some("true"),
            PrepareOutcome::ParallelPublished
        ));
        // Any non-empty CI value is truthy in JS, even "false".
        assert!(should_prune(Some("false"), PrepareOutcome::Built));
        assert!(should_prune(Some("0"), PrepareOutcome::Built));
        assert!(!should_prune(Some(""), PrepareOutcome::Built));
        assert!(!should_prune(None, PrepareOutcome::Built));
        // A cache hit returns early and a failure throws, before pruning.
        assert!(!should_prune(Some("true"), PrepareOutcome::Cached));
        assert!(!should_prune(Some("true"), PrepareOutcome::Failed));
        assert_eq!(
            pruned_entries(&["old1", "newkey", "old2"], "newkey"),
            ["old1", "old2"]
        );
        assert_eq!(pruned_entries(&["newkey"], "newkey"), Vec::<&str>::new());
        assert_eq!(pruned_entries(&[], "newkey"), Vec::<&str>::new());
    }

    #[test]
    fn output_copies_keep_names_and_order() {
        assert_eq!(
            output_copies("/cache/entry", "/repo/build", &["helper", "helper.pdb"]),
            [
                (
                    "/cache/entry/helper".to_string(),
                    "/repo/build/helper".to_string()
                ),
                (
                    "/cache/entry/helper.pdb".to_string(),
                    "/repo/build/helper.pdb".to_string()
                ),
            ]
        );
        assert_eq!(
            output_copies("/cache/entry", "/repo/build", &[]),
            Vec::<(String, String)>::new()
        );
    }
}
