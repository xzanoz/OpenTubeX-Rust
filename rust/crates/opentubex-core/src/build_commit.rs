//! Port of `_scripts/rspack/buildCommit.js`: which commit a bundle
//! embeds as its build commit.
//!
//! Caller boundary: spawning `git`, reading the environment, and the
//! script directory used as the working directory stay with the caller.
//! It runs [`GIT_COMMAND`] with [`GIT_ARGS`] as described by
//! [`git_invocation`], reports the captured output on success or `None`
//! when the call throws (git missing, not a checkout, non-zero exit),
//! and passes the `GITHUB_SHA` value in. No JavaScript unit test covers
//! this file, so the tests below follow the branches of the source.

/// The program the original runs: `execFileSync('git', ...)`, found on
/// the caller's `PATH` without a shell.
pub const GIT_COMMAND: &str = "git";

/// The arguments: the checked-out commit, not the commit a release
/// workflow was dispatched from, so F-Droid can reproduce the bundle
/// without GitHub's environment.
pub const GIT_ARGS: [&str; 2] = ["rev-parse", "HEAD"];

/// How one of the child's standard streams is wired (`stdio`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stdio {
    /// `ignore`: the stream is discarded.
    Ignore,
    /// `pipe`: the stream is captured.
    Pipe,
}

/// The exact `execFileSync` call the caller makes: UTF-8 output, stdin
/// and stderr ignored, stdout piped. Ignoring stderr keeps a missing
/// checkout quiet, since the fallback is expected there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GitInvocation {
    pub command: &'static str,
    pub args: [&'static str; 2],
    pub encoding: &'static str,
    pub stdin: Stdio,
    pub stdout: Stdio,
    pub stderr: Stdio,
}

/// The invocation, with the script directory as working directory left
/// to the caller (`cwd: __dirname`).
pub fn git_invocation() -> GitInvocation {
    GitInvocation {
        command: GIT_COMMAND,
        args: GIT_ARGS,
        encoding: "utf8",
        stdin: Stdio::Ignore,
        stdout: Stdio::Pipe,
        stderr: Stdio::Ignore,
    }
}

/// JS `String.prototype.trim`: White_Space plus line terminators, which
/// includes the zero-width no-break space U+FEFF that Rust's
/// `char::is_whitespace` does not count.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// The embedded build commit. A successful git call wins and its output
/// is trimmed, even when that leaves an empty string; the environment
/// is only consulted when the call throws. The fallback is
/// `process.env.GITHUB_SHA ?? ''`: a set-but-empty variable stays empty,
/// and only a missing one becomes the empty string too, so both give
/// `""` while a set value is used exactly as-is, untrimmed.
pub fn build_commit(git_output: Option<&str>, github_sha: Option<&str>) -> String {
    match git_output {
        Some(output) => js_trim(output).to_string(),
        None => github_sha.unwrap_or("").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invocation_matches_the_source_call() {
        let invocation = git_invocation();
        assert_eq!(invocation.command, "git");
        assert_eq!(invocation.args, ["rev-parse", "HEAD"]);
        assert_eq!(invocation.encoding, "utf8");
        assert_eq!(invocation.stdin, Stdio::Ignore);
        assert_eq!(invocation.stdout, Stdio::Pipe);
        assert_eq!(invocation.stderr, Stdio::Ignore);
    }

    #[test]
    fn checked_out_commit_wins_over_the_environment() {
        assert_eq!(build_commit(Some("abc123\n"), Some("def456")), "abc123");
        assert_eq!(build_commit(Some("  abc123 \r\n"), None), "abc123");
        assert_eq!(build_commit(Some("\u{feff}abc123\u{2028}"), None), "abc123");
        // Interior whitespace is not touched.
        assert_eq!(build_commit(Some("abc 123\n"), None), "abc 123");
    }

    #[test]
    fn empty_git_output_does_not_fall_back() {
        // The call succeeded, so the environment is never read.
        assert_eq!(build_commit(Some(""), Some("def456")), "");
        assert_eq!(build_commit(Some(" \n"), Some("def456")), "");
    }

    #[test]
    fn environment_is_the_fallback_when_git_throws() {
        assert_eq!(build_commit(None, Some("def456")), "def456");
        // `?? ''`: set-but-empty and missing both give the empty string,
        // and a set value is not trimmed.
        assert_eq!(build_commit(None, Some("")), "");
        assert_eq!(build_commit(None, None), "");
        assert_eq!(build_commit(None, Some(" def456\n")), " def456\n");
    }
}
