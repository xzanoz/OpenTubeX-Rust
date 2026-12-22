//! The pure decisions of `_scripts/github/gitlabIssueSync.mjs`, the bot
//! that mirrors issues between GitLab (`opentubex/OpenTubeX`) and GitHub
//! (`OpenTubeX/OpenTubeX`). The unit tests below mirror the pure cases of
//! `tests/unit/gitlab-issue-sync.test.mjs`.
//!
//! Caller boundary: the GitLab/GitHub API calls, the Markdown/HTML
//! parsing (`content`, `formatReport`, template matching), media
//! mirroring, and actually waiting between retries stay with the caller.
//! This module owns the constants, the sync markers, the retry decision,
//! the bodies the bot posts verbatim, the GitHub body truncation, and
//! the text rewrites that need no Markdown tree.

/// The GitLab project the sync reads reports from.
pub const GITLAB_PROJECT: &str = "opentubex/OpenTubeX";
/// GitLab serves uploads through the stable project ID, not the
/// repository path.
pub const GITLAB_UPLOADS_URL: &str = "https://gitlab.com/-/project/85121418/uploads/";
/// The GitHub repository issues are tracked in.
pub const GITHUB_REPOSITORY: &str = "OpenTubeX/OpenTubeX";
/// GitLab rate-limits GitHub's image proxy, so images are copied to
/// GitHub, into this repository's release.
pub const MEDIA_REPOSITORY: &str = "OpenTubeX/media";
pub const MEDIA_RELEASE: &str = "gitlab-uploads";
/// Image extensions copied to the media release instead of linked.
pub const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "avif"];
/// The sync posted as `github-actions[bot]` before it had its own bot.
pub const GITHUB_BOTS: [&str; 2] = ["opentubex-gitlab-sync[bot]", "github-actions[bot]"];
/// The GitLab account the sync posted as before it had its own bot.
pub const FORMER_GITLAB_AUTHOR: u64 = 3_150_127;
/// GitLab video embed extensions that become a normal link on GitHub.
pub const VIDEO_EXTENSIONS: [&str; 5] = ["mp4", "m4v", "mov", "webm", "ogv"];

/// The hidden marker tying a mirrored body to its counterpart:
/// `<!-- opentubex-sync:<kind>:<id> -->`.
pub fn marker(kind: &str, id: u64) -> String {
    format!("<!-- opentubex-sync:{kind}:{id} -->")
}

/// The id from a leading sync marker of `kind`, mirroring
/// `/^<!-- opentubex-sync:<kind>:(\d+) -->/`: only at the very start of
/// the body, so a user-supplied marker later in the text cannot forge a
/// backlink or suppress a comment.
pub fn marked_id(body: Option<&str>, kind: &str) -> Option<u64> {
    let rest = body?.strip_prefix(&format!("<!-- opentubex-sync:{kind}:"))?;
    let digits: usize = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || !rest[digits..].starts_with(" -->") {
        return None;
    }
    rest[..digits].parse().ok()
}

/// The mirrored issue state from its marker line, wherever in the body
/// that whole line sits (`opened` or `closed`).
pub fn linked_state(body: Option<&str>) -> Option<&'static str> {
    for line in body?.lines() {
        match line {
            "<!-- opentubex-sync:state:opened -->" => return Some("opened"),
            "<!-- opentubex-sync:state:closed -->" => return Some("closed"),
            _ => {}
        }
    }
    None
}

/// The GitLab note linking a report to its GitHub counterpart.
pub fn link_body(issue_number: u64, issue_url: &str, state: &str) -> String {
    format!(
        "{}\n<!-- opentubex-sync:state:{state} -->\n\
         This report is tracked on [GitHub]({issue_url}). Comments, comment edits, \
         and status changes are mirrored both ways. Edit this GitLab report to \
         update its GitHub title and description. Triage is managed on GitHub.",
        marker("link", issue_number)
    )
}

/// The GitLab note closing a report that uses no issue template.
/// `form_names` are the template names, quoted and joined with " or "
/// exactly as the bot writes them.
pub fn rejection_body(source_iid: u64, form_names: &[&str]) -> String {
    let names = form_names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" or ");
    format!(
        "{}\nThis report does not use an issue template, so it was closed and not \
         copied to [GitHub](https://github.com/{GITHUB_REPOSITORY}/issues), where \
         OpenTubeX tracks issues. Edit the description, choose the {names} template \
         from the template dropdown, fill it in, and reopen this report. Questions \
         and discussions belong in \
         [GitHub Discussions](https://github.com/{GITHUB_REPOSITORY}/discussions).",
        marker("template", source_iid)
    )
}

/// Whether an HTTP status is worth retrying: rate-limited or a server
/// error. GitLab.com allows 60 note requests per minute and reports
/// when the quota resets.
pub fn is_transient(status: u16) -> bool {
    status == 429 || status >= 500
}

/// One failed request, reduced to what the retry decision reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestFailure {
    /// An HTTP error response with this status.
    Http(u16),
    /// A sync error that is not an HTTP response; never retried.
    Sync,
    /// A network error (connection dropped, timeout, ...).
    Network,
}

/// What the caller does after a failed attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryDecision {
    /// Wait this many milliseconds, then repeat the request.
    RetryAfterMs(u64),
    /// Give up and surface the failure.
    GiveUp,
}

/// The retry decision of `retrying`: idempotent requests are retried up
/// to three attempts because GitLab.com intermittently drops
/// connections or times out and GitHub sometimes answers with 5xx.
///
/// `attempt` is the attempt that just failed, counting from 1.
/// `retry_delay_ms` is the configured base delay; a caller that passes
/// 0 disables retries for everything except a rate-limited request,
/// which was rejected before it ran, so even a POST can be repeated
/// after its `retry_after_seconds` reset (plus one second, since
/// Retry-After is rounded), as long as that reset is within 300
/// seconds. Non-transient HTTP errors and sync errors never retry.
pub fn retry_decision(
    failure: RequestFailure,
    attempt: u32,
    retry_delay_ms: u64,
    retry_after_seconds: Option<i64>,
) -> RetryDecision {
    match failure {
        RequestFailure::Http(status) if !is_transient(status) => {
            return RetryDecision::GiveUp;
        }
        RequestFailure::Sync => return RetryDecision::GiveUp,
        _ => {}
    }
    let limited = retry_after_seconds.is_some_and(|seconds| (0..=300).contains(&seconds));
    if (!limited && retry_delay_ms == 0) || attempt >= 3 {
        return RetryDecision::GiveUp;
    }
    if limited {
        RetryDecision::RetryAfterMs((retry_after_seconds.unwrap() as u64 + 1) * 1000)
    } else {
        RetryDecision::RetryAfterMs(retry_delay_ms * u64::from(attempt))
    }
}

/// GitHub's issue/comment body limit the mirrored text is fitted into.
pub const GITHUB_BODY_LIMIT: usize = 65_536;

/// `header`, a blank line, and as much of `body` as fits the GitHub
/// limit, with a truncation notice when it does not. Lengths are
/// UTF-16 code units, as in the JavaScript: conservative for astral
/// characters, and the excerpt never splits a surrogate pair.
pub fn github_body(header: &str, body: &str) -> String {
    let available = GITHUB_BODY_LIMIT.saturating_sub(utf16_len(header) + 2);
    if utf16_len(body) <= available {
        return format!("{header}\n\n{body}");
    }
    let notice =
        "> Truncated to fit GitHub. Read the full text at the original GitLab link above.\n\n";
    let excerpt = take_utf16(body, available.saturating_sub(notice.len()));
    format!("{header}\n\n{notice}{excerpt}")
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The longest prefix of `text` within `units` UTF-16 code units,
/// dropping a trailing astral character rather than splitting it.
fn take_utf16(text: &str, units: usize) -> &str {
    let mut used = 0;
    for (index, ch) in text.char_indices() {
        if used + ch.len_utf16() > units {
            return &text[..index];
        }
        used += ch.len_utf16();
    }
    text
}

/// Escape GitLab quick actions in one Markdown text node going from
/// GitHub to GitLab: a `/command` at the start of a line (after up to
/// three spaces) becomes `&#47;command`, so a mirrored comment cannot
/// close or label the GitLab report. GitLab matches command names with
/// Unicode case folding after deleting `\r`, so `\r` also ends a line
/// here. The caller keeps code blocks and inline code out of this, as
/// the Markdown walk does.
pub fn escape_quick_actions(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line_start = true;
    let mut spaces = 0usize;
    let chars: Vec<char> = text.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if line_start && *ch == ' ' && spaces < 3 {
            spaces += 1;
            out.push(*ch);
            continue;
        }
        if line_start && *ch == '/' && is_command_start(&chars, index) {
            out.push_str("&#47;");
            line_start = false;
            continue;
        }
        out.push(*ch);
        if *ch == '\n' || *ch == '\r' {
            line_start = true;
            spaces = 0;
        } else if line_start {
            line_start = false;
        }
    }
    out
}

/// Whether the `/` at `index` starts a command name: one or more
/// letters, numbers, or underscores, then whitespace or the end.
fn is_command_start(chars: &[char], index: usize) -> bool {
    let mut i = index + 1;
    while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
        i += 1;
    }
    i > index + 1 && (i == chars.len() || chars[i].is_whitespace())
}

/// Rewrite GitLab-relative upload paths in one Markdown text node to
/// their absolute uploads URL: `/uploads/...` preceded by the start of
/// the text or one of `(<"'` or whitespace.
pub fn rewrite_upload_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        match rest.find("/uploads/") {
            Some(index)
                if index == 0
                    || matches!(rest.as_bytes()[index - 1], b'(' | b'<' | b'"' | b'\'')
                    || rest.as_bytes()[index - 1].is_ascii_whitespace() =>
            {
                out.push_str(&rest[..index]);
                out.push_str(GITLAB_UPLOADS_URL);
                rest = &rest[index + "/uploads/".len()..];
            }
            Some(index) => {
                out.push_str(&rest[..index + 1]);
                rest = &rest[index + 1..];
            }
            None => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

/// The absolute form of a GitLab upload URL, or the URL unchanged when
/// it is not a `/uploads/` path. `mirrored` is the media-mirror lookup:
/// a copied image's GitHub URL wins over the GitLab uploads URL.
pub fn upload_url(url: &str, mirrored: Option<&str>) -> String {
    if url.starts_with("/uploads/") {
        mirrored
            .map(str::to_string)
            .unwrap_or_else(|| format!("{GITLAB_UPLOADS_URL}{}", &url["/uploads/".len()..]))
    } else {
        url.to_string()
    }
}

/// Whether an image node's URL is really a GitLab video embed, which
/// GitHub needs as a normal link instead: a video extension on the
/// path, matched case-insensitively, ignoring any query or fragment.
pub fn is_video_embed(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let extension = path.rsplit('.').next().unwrap_or_default();
    path.contains('.') && VIDEO_EXTENSIONS.contains(&extension.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_round_trip_and_only_at_the_start() {
        assert_eq!(marker("issue", 1), "<!-- opentubex-sync:issue:1 -->");
        assert_eq!(
            marked_id(Some("<!-- opentubex-sync:issue:42 -->\nReport"), "issue"),
            Some(42)
        );
        // A user-supplied marker later in the body forges nothing.
        assert_eq!(
            marked_id(Some("Report\n<!-- opentubex-sync:issue:42 -->"), "issue"),
            None
        );
        assert_eq!(
            marked_id(Some("<!-- opentubex-sync:issue:x -->"), "issue"),
            None
        );
        assert_eq!(marked_id(None, "issue"), None);
    }

    #[test]
    fn linked_state_reads_its_marker_line() {
        assert_eq!(
            linked_state(Some(
                "<!-- opentubex-sync:link:5 -->\n<!-- opentubex-sync:state:closed -->\nText"
            )),
            Some("closed")
        );
        assert_eq!(linked_state(Some("no marker")), None);
        assert_eq!(linked_state(None), None);
    }

    #[test]
    fn link_and_rejection_bodies_match_the_bot_text() {
        let link = link_body(
            500,
            "https://github.com/OpenTubeX/OpenTubeX/issues/500",
            "opened",
        );
        assert!(link.starts_with(
            "<!-- opentubex-sync:link:500 -->\n<!-- opentubex-sync:state:opened -->\n"
        ));
        assert!(
            link.contains("tracked on [GitHub](https://github.com/OpenTubeX/OpenTubeX/issues/500)")
        );
        let rejection = rejection_body(3, &["Bug Report", "Feature Request"]);
        assert!(rejection.starts_with("<!-- opentubex-sync:template:3 -->\n"));
        assert!(rejection.contains("choose the \"Bug Report\" or \"Feature Request\" template"));
    }

    #[test]
    fn transient_failures_retry_up_to_three_attempts() {
        // The JavaScript test: a network error then a 502, then success.
        assert_eq!(
            retry_decision(RequestFailure::Network, 1, 1, None),
            RetryDecision::RetryAfterMs(1)
        );
        assert_eq!(
            retry_decision(RequestFailure::Http(502), 2, 1, None),
            RetryDecision::RetryAfterMs(2)
        );
        // A 404 is not retried, and three 503s give up on the third.
        assert_eq!(
            retry_decision(RequestFailure::Http(404), 1, 1, None),
            RetryDecision::GiveUp
        );
        assert_eq!(
            retry_decision(RequestFailure::Http(503), 3, 1, None),
            RetryDecision::GiveUp
        );
        assert_eq!(
            retry_decision(RequestFailure::Sync, 1, 1, None),
            RetryDecision::GiveUp
        );
    }

    #[test]
    fn note_creation_retries_only_when_rate_limited() {
        // No base delay (a POST): a timeout is not repeated...
        assert_eq!(
            retry_decision(RequestFailure::Network, 1, 0, None),
            RetryDecision::GiveUp
        );
        // ...but a rate-limited note was rejected, so it waits for the
        // reset (Retry-After 0, plus one second) and posts again.
        assert_eq!(
            retry_decision(RequestFailure::Http(429), 1, 0, Some(0)),
            RetryDecision::RetryAfterMs(1000)
        );
        // A reset too far out is not waited for.
        assert_eq!(
            retry_decision(RequestFailure::Http(429), 1, 0, Some(301)),
            RetryDecision::GiveUp
        );
    }

    #[test]
    fn escapes_only_line_start_quick_actions() {
        assert_eq!(
            escape_quick_actions("/close\n  /label ~bug"),
            "&#47;close\n  &#47;label ~bug"
        );
        // Case folding and \r line ends, as GitLab matches them.
        assert_eq!(
            escape_quick_actions("/Close\r\n/REOPEN now\r/clo\u{17f}e\n/assign_reviewer2"),
            "&#47;Close\r\n&#47;REOPEN now\r&#47;clo\u{17f}e\n&#47;assign_reviewer2"
        );
        // Not a command: mid-line, four spaces in, or no name after it.
        assert_eq!(escape_quick_actions("see /close"), "see /close");
        assert_eq!(escape_quick_actions("    /close"), "    /close");
        assert_eq!(escape_quick_actions("/ close"), "/ close");
    }

    #[test]
    fn rewrites_gitlab_uploads_to_the_project_url() {
        assert_eq!(
            rewrite_upload_paths("![video](/uploads/hash/video.mp4)"),
            "![video](https://gitlab.com/-/project/85121418/uploads/hash/video.mp4)"
        );
        assert_eq!(
            upload_url("/uploads/hash/pic.png", None),
            "https://gitlab.com/-/project/85121418/uploads/hash/pic.png"
        );
        assert_eq!(
            upload_url(
                "/uploads/hash/pic.png",
                Some("https://github.com/media/pic.png")
            ),
            "https://github.com/media/pic.png"
        );
        assert_eq!(
            upload_url("https://example.invalid/a.png", None),
            "https://example.invalid/a.png"
        );
        assert!(is_video_embed("/uploads/hash/video.mp4"));
        assert!(is_video_embed(
            "https://gitlab.com/uploads/hash/CLIP.WEBM?x=1"
        ));
        assert!(!is_video_embed("/uploads/hash/pic.png"));
    }

    #[test]
    fn github_body_fits_the_limit_with_a_notice() {
        assert_eq!(github_body("Header", "Body"), "Header\n\nBody");
        let long = "x".repeat(GITHUB_BODY_LIMIT);
        let fitted = github_body("Header", &long);
        assert!(utf16_len(&fitted) <= GITHUB_BODY_LIMIT);
        assert!(fitted.contains("> Truncated to fit GitHub."));
        // An astral character at the cut is dropped, never split.
        let astral = format!("{}\u{1f600}", "x".repeat(GITHUB_BODY_LIMIT));
        let fitted = github_body("H", &astral);
        assert!(!fitted.contains('\u{fffd}'));
        assert!(utf16_len(&fitted) <= GITHUB_BODY_LIMIT);
    }
}
