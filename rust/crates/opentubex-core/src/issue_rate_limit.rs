//! Port of `_scripts/github/issueRateLimit.mjs`, with `eligibleAuthor`
//! from `_scripts/github/issueTriageCommon.mjs`. There is no JS unit
//! test for this module; the tests below cover the branches of the
//! source functions.
//!
//! Calling the GitHub API, reading the event file, and closing an
//! issue stay with the caller. It supplies each issue's fields and
//! `Date.parse(created_at)` in milliseconds (`None` for the `NaN` an
//! unparseable time gives), and acts on the decisions here. Where the
//! JavaScript would throw on a missing current user, this port counts
//! nothing instead.

pub const MAX_ISSUES: usize = 15;
pub const WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
pub const EXEMPT_ASSOCIATIONS: [&str; 3] = ["OWNER", "MEMBER", "COLLABORATOR"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Author<'a> {
    pub id: Option<u64>,
    pub login: Option<&'a str>,
    pub author_type: Option<&'a str>,
    pub typename: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Issue<'a> {
    pub number: u64,
    pub pull_request: bool,
    pub user: Option<Author<'a>>,
    pub author_association: Option<&'a str>,
    pub state: Option<&'a str>,
    /// The `created_at` string as GitHub sent it; the source compares
    /// these strings to order issues.
    pub created_at: &'a str,
    /// `Date.parse(created_at)`, or `None` when it is `NaN`.
    pub created_at_ms: Option<i64>,
}

/// A human author the triage bot may act on: not the excluded account,
/// and not a bot by type or by login suffix.
pub fn eligible_author(author: Option<Author>) -> bool {
    let Some(author) = author else { return false };
    let Some(login) = author.login.map(str::to_lowercase) else {
        return false;
    };
    !login.is_empty()
        && login != "d3sox"
        && author.author_type != Some("Bot")
        && author.typename != Some("Bot")
        && !login.ends_with("[bot]")
}

/// How many of `issues` the same author opened at or after `cutoff`
/// and before `current`, by creation string, then by number for
/// issues created in the same second.
pub fn count_earlier_issues(issues: &[Issue], current: &Issue, cutoff: i64) -> usize {
    let Some(current_user_id) = current.user.and_then(|user| user.id) else {
        return 0;
    };
    issues
        .iter()
        .filter(|issue| {
            !issue.pull_request
                && issue.user.and_then(|user| user.id) == Some(current_user_id)
                && issue.created_at_ms.is_some_and(|ms| ms >= cutoff)
                && (issue.created_at < current.created_at
                    || (issue.created_at == current.created_at && issue.number < current.number))
        })
        .count()
}

/// Issues the limit never closes: no author id, an ineligible author,
/// or a maintainer association.
pub fn is_exempt(issue: &Issue) -> bool {
    // A zero id is falsy in the JavaScript, like a missing one.
    issue.user.and_then(|user| user.id).is_none_or(|id| id == 0)
        || !eligible_author(issue.user)
        || issue
            .author_association
            .is_some_and(|association| EXEMPT_ASSOCIATIONS.contains(&association))
}

/// Whether the author already opened `MAX_ISSUES` issues in the
/// window before this one.
pub fn is_excess_issue(issues: &[Issue], issue: &Issue) -> bool {
    if issue.pull_request || is_exempt(issue) {
        return false;
    }
    // An unparseable time makes the cutoff NaN, which counts nothing.
    let Some(created_at_ms) = issue.created_at_ms else {
        return false;
    };
    count_earlier_issues(issues, issue, created_at_ms - WINDOW_MS) >= MAX_ISSUES
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IssueEvent {
    pub event: &'static str,
    pub actor_id: Option<u64>,
}

/// Only the author or a maintainer can reopen an issue, so a reopen by
/// anyone else is a maintainer overriding the limit.
pub fn reopened_by_maintainer(issue: &Issue, events: &[IssueEvent]) -> bool {
    let author_id = issue.user.and_then(|user| user.id);
    events
        .iter()
        .any(|event| event.event == "reopened" && event.actor_id != author_id)
}

/// Whether an issue from a page of recent issues is inside the
/// window; the caller keeps only those.
pub fn is_recent(created_at_ms: Option<i64>, cutoff: i64) -> bool {
    created_at_ms.is_some_and(|ms| ms >= cutoff)
}

/// Whether another page of recent issues follows: a full page whose
/// last issue is still inside the window.
pub fn has_next_page(page_len: usize, last_created_at_ms: Option<i64>, cutoff: i64) -> bool {
    page_len >= 100 && last_created_at_ms.is_some_and(|ms| ms >= cutoff)
}

/// The sweep closes an open excess issue opened inside the window.
pub fn should_close_in_sweep(issues: &[Issue], issue: &Issue, now_ms: i64) -> bool {
    issue.state == Some("open")
        && is_recent(issue.created_at_ms, now_ms - WINDOW_MS)
        && is_excess_issue(issues, issue)
}

/// The close comment, naming the limit.
pub fn rate_limit_comment() -> String {
    format!(
        "This issue was automatically closed because this account opened more than {MAX_ISSUES} issues in 24 hours. Please wait before opening another issue or add related details to an existing report. If this was a mistake, contact a maintainer in Discussions."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn author(id: u64, login: &str) -> Author<'_> {
        Author {
            id: Some(id),
            login: Some(login),
            ..Author::default()
        }
    }

    fn issue<'a>(number: u64, user: Author<'a>, created_at: &'a str, ms: i64) -> Issue<'a> {
        Issue {
            number,
            user: Some(user),
            created_at,
            created_at_ms: Some(ms),
            state: Some("open"),
            ..Issue::default()
        }
    }

    #[test]
    fn eligible_authors_are_humans_but_not_the_excluded_account() {
        assert!(eligible_author(Some(author(1, "someone"))));
        assert!(!eligible_author(None));
        assert!(!eligible_author(Some(Author::default())));
        assert!(!eligible_author(Some(author(1, ""))));
        assert!(!eligible_author(Some(author(1, "D3SoX"))));
        assert!(!eligible_author(Some(author(1, "dependabot[bot]"))));
        let mut bot = author(1, "someone");
        bot.author_type = Some("Bot");
        assert!(!eligible_author(Some(bot)));
        let mut bot = author(1, "someone");
        bot.typename = Some("Bot");
        assert!(!eligible_author(Some(bot)));
        let mut user = author(1, "someone");
        user.author_type = Some("User");
        user.typename = Some("User");
        assert!(eligible_author(Some(user)));
    }

    #[test]
    fn earlier_issues_count_by_author_window_and_order() {
        let me = author(7, "me");
        let current = issue(20, me, "2026-12-22T10:00:00Z", 1_000_000);
        let mut pull = issue(10, me, "2026-12-22T09:00:00Z", 900_000);
        pull.pull_request = true;
        let mut unparseable = issue(11, me, "not a time", 0);
        unparseable.created_at_ms = None;
        let issues = [
            issue(9, me, "2026-12-22T09:00:00Z", 900_000),
            issue(19, me, "2026-12-22T10:00:00Z", 1_000_000),
            issue(21, me, "2026-12-22T10:00:00Z", 1_000_000),
            issue(22, me, "2026-12-22T11:00:00Z", 1_100_000),
            issue(8, author(8, "other"), "2026-12-22T09:00:00Z", 900_000),
            pull,
            unparseable,
            issue(7, me, "2026-12-21T09:00:00Z", 100_000),
        ];
        // Before the current issue, at or after the cutoff: 9 and 19.
        assert_eq!(count_earlier_issues(&issues, &current, 900_000), 2);
        assert_eq!(count_earlier_issues(&issues, &current, 900_001), 1);
        let anonymous = Issue::default();
        assert_eq!(count_earlier_issues(&issues, &anonymous, 0), 0);
    }

    #[test]
    fn exempt_issues_are_never_excess() {
        let me = author(7, "me");
        let current = issue(100, me, "2026-12-22T10:00:00Z", WINDOW_MS);
        let earlier: Vec<Issue> = (0..MAX_ISSUES as u64)
            .map(|n| issue(n, me, "2026-12-22T09:00:00Z", WINDOW_MS - 1))
            .collect();
        assert!(is_excess_issue(&earlier, &current));
        assert!(should_close_in_sweep(&earlier, &current, WINDOW_MS));
        assert!(!should_close_in_sweep(
            &earlier,
            &current,
            2 * WINDOW_MS + 1
        ));

        let mut closed = current;
        closed.state = Some("closed");
        assert!(!should_close_in_sweep(&earlier, &closed, WINDOW_MS));

        for association in EXEMPT_ASSOCIATIONS {
            let mut maintainer = current;
            maintainer.author_association = Some(association);
            assert!(is_exempt(&maintainer));
            assert!(!is_excess_issue(&earlier, &maintainer));
        }
        let mut contributor = current;
        contributor.author_association = Some("CONTRIBUTOR");
        assert!(!is_exempt(&contributor));

        let mut pull = current;
        pull.pull_request = true;
        assert!(!is_excess_issue(&earlier, &pull));

        let mut no_id = current;
        no_id.user = Some(Author {
            login: Some("me"),
            ..Author::default()
        });
        assert!(is_exempt(&no_id));
        let mut zero_id = current;
        zero_id.user = Some(author(0, "me"));
        assert!(is_exempt(&zero_id));
        let mut bot = current;
        bot.user = Some(author(7, "me[bot]"));
        assert!(is_exempt(&bot));

        let mut unparseable = current;
        unparseable.created_at_ms = None;
        assert!(!is_excess_issue(&earlier, &unparseable));

        // One short of the limit is allowed.
        assert!(!is_excess_issue(&earlier[..MAX_ISSUES - 1], &current));
    }

    #[test]
    fn a_reopen_by_anyone_else_is_a_maintainer_override() {
        let current = issue(5, author(7, "me"), "2026-12-22T10:00:00Z", 0);
        let reopened = |actor_id| IssueEvent {
            event: "reopened",
            actor_id,
        };
        assert!(!reopened_by_maintainer(&current, &[]));
        assert!(!reopened_by_maintainer(&current, &[reopened(Some(7))]));
        assert!(reopened_by_maintainer(&current, &[reopened(Some(9))]));
        assert!(reopened_by_maintainer(&current, &[reopened(None)]));
        assert!(!reopened_by_maintainer(
            &current,
            &[IssueEvent {
                event: "closed",
                actor_id: Some(9),
            }]
        ));
    }

    #[test]
    fn paging_stops_at_a_short_or_old_page() {
        assert!(is_recent(Some(100), 100));
        assert!(!is_recent(Some(99), 100));
        assert!(!is_recent(None, 100));
        assert!(has_next_page(100, Some(100), 100));
        assert!(!has_next_page(99, Some(100), 100));
        assert!(!has_next_page(100, Some(99), 100));
        assert!(!has_next_page(100, None, 100));
    }

    #[test]
    fn the_comment_names_the_limit() {
        assert!(rate_limit_comment().contains("more than 15 issues in 24 hours"));
    }
}
