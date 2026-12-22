//! Port of `_scripts/github/tokenExpiry.mjs`.
//!
//! Caller boundary: running `gh`/`snapcraft`/`gpg`, fetching the GitLab and
//! Cloudflare APIs, reading secrets from the environment, and creating or
//! closing GitHub issues stay with the caller. This module keeps the pure
//! slice: which secrets are checked and how, parsing each check's output,
//! and the open/close/skip decision with its exact issue text. Expiry
//! instants are epoch milliseconds; the caller parses the ISO strings the
//! GitHub/GitLab/Cloudflare/Snap parsers return into that form.
//!
//! No JS test covers this script, so the tests below follow the source
//! branches directly.

pub const INBOX: &str = "OpenTubeX/OpenTubeX";
pub const BOT: &str = "opentubex-token-check[bot]";
pub const WARN_DAYS: i64 = 30;
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How a secret's expiry is checked, as the original's string values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Github,
    Gitlab,
    Cloudflare,
    Snap,
    Gpg,
}

impl TokenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenKind::Github => "github",
            TokenKind::Gitlab => "gitlab",
            TokenKind::Cloudflare => "cloudflare",
            TokenKind::Snap => "snap",
            TokenKind::Gpg => "gpg",
        }
    }

    pub fn renewal(self) -> &'static str {
        match self {
            TokenKind::Github => "Create a new fine-grained token with the same repository access and permissions, and replace the secret.",
            TokenKind::Gitlab => "Rotate the token in the GitLab account that owns it, or create a new one with the same scopes, and replace the secret.",
            TokenKind::Cloudflare => "Roll the token in the Cloudflare dashboard, or extend its TTL, and replace the secret if its value changed.",
            TokenKind::Snap => "Run `snapcraft export-login --expires <date> -` and replace the secret with the output.",
            TokenKind::Gpg => "Extend the expiry with `gpg --quick-set-expire <fingerprint> <date> '*'` (and for the primary key), replace the secret with the exported secret key, and publish the updated public key.",
        }
    }
}

/// Secrets in OpenTubeX repositories that expire, in the original's order.
pub const SECRET_KINDS: &[(&str, TokenKind)] = &[
    ("GITLAB_SYNC_BOT_TOKEN", TokenKind::Gitlab),
    ("GITLAB_MIRROR_TOKEN", TokenKind::Gitlab),
    ("PUSH_TOKEN", TokenKind::Github),
    ("PACKAGE_SUBMISSION_TOKEN", TokenKind::Github),
    ("SCORECARD_TOKEN", TokenKind::Github),
    ("UPSTREAM_SYNC_TOKEN", TokenKind::Github),
    ("CLOUDFLARE_API_TOKEN", TokenKind::Cloudflare),
    ("SNAPCRAFT_STORE_CREDENTIALS", TokenKind::Snap),
    ("APT_GPG_PRIVATE_KEY", TokenKind::Gpg),
    ("ARCH_GPG_PRIVATE_KEY", TokenKind::Gpg),
    ("RPM_GPG_PRIVATE_KEY", TokenKind::Gpg),
];

/// The workflow passes every secret it knows; each repository has a few of
/// them. Keeps the known secrets present (non-empty) in `SECRET_KINDS` order.
pub fn present_secrets<'a>(present: &[&str]) -> Vec<(&'a str, TokenKind)> {
    SECRET_KINDS
        .iter()
        .copied()
        .filter(|(name, _)| present.contains(name))
        .collect()
}

/// What one check found: an expiry (`None` = does not expire), a problem
/// (the secret no longer works), or an unknown expiry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckResult {
    Expires(Option<String>),
    Problem(String),
    Unknown(String),
}

/// The `github-authentication-token-expiration` header of `gh api --include
/// rate_limit`, normalized the way the original feeds it to `Date`:
/// `2027-01-02 03:04:05 UTC` becomes `2027-01-02T03:04:05Z`.
pub fn github_expiry(headers: &str) -> Option<String> {
    for line in headers.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("github-authentication-token-expiration") {
            let value = value.trim().replace(" UTC", "Z");
            // JS string replace only touches the first space.
            return Some(value.replacen(' ', "T", 1));
        }
    }
    None
}

pub fn github_problem(stderr: Option<&str>) -> CheckResult {
    let detail = stderr
        .and_then(|text| {
            text.match_indices("HTTP ").find_map(|(index, _)| {
                let digits = &text[index + 5..];
                let code: String = digits.chars().take(3).collect();
                (code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| format!("HTTP {code}"))
            })
        })
        .unwrap_or_else(|| "request failed".to_string());
    CheckResult::Problem(format!("GitHub rejects it ({detail})"))
}

/// GitLab tokens stop working at the start of their expiry date. Tokens
/// without an API scope may not read their own details (403).
pub fn gitlab_result(status: u16, expires_at: Option<&str>) -> CheckResult {
    if status == 403 {
        return CheckResult::Unknown("its scopes cannot read its expiry".to_string());
    }
    if status != 200 {
        return CheckResult::Problem(format!("GitLab rejects it (HTTP {status})"));
    }
    CheckResult::Expires(expires_at.map(|date| format!("{date}T00:00:00Z")))
}

/// Account-owned Cloudflare tokens verify through the account instead, so
/// the caller retries there when the user verify fails and an account is set.
pub fn cloudflare_should_try_account(user_verify_success: bool, has_account: bool) -> bool {
    !user_verify_success && has_account
}

pub fn cloudflare_result(
    success: bool,
    status_active: bool,
    expires_on: Option<&str>,
) -> CheckResult {
    if !success || !status_active {
        return CheckResult::Problem("Cloudflare rejects it".to_string());
    }
    CheckResult::Expires(expires_on.map(str::to_string))
}

/// The `expires:` line of `snapcraft whoami`.
pub fn snap_expiry(whoami: &str) -> Option<String> {
    whoami.lines().find_map(|line| {
        line.strip_prefix("expires:")
            .map(|value| value.trim().to_string())
    })
}

pub fn snap_problem() -> CheckResult {
    CheckResult::Problem("The Snap Store rejects it".to_string())
}

/// Expiry from `gpg --with-colons --list-secret-keys` output, in epoch
/// milliseconds (`None` = does not expire). Signatures need a valid signing
/// key, and no key outlives the primary key.
pub fn gpg_expiry_ms(listing: &str) -> Result<Option<i64>, CheckResult> {
    let rows: Vec<Vec<&str>> = listing
        .lines()
        .map(|row| row.split(':').collect())
        .collect();
    let until = |row: &Vec<&str>| -> i64 {
        match row.get(6) {
            Some(value) if !value.is_empty() => {
                value.parse::<i64>().map_or(i64::MAX, |secs| secs * 1000)
            }
            _ => i64::MAX,
        }
    };
    let primary = rows.iter().find(|row| row.first() == Some(&"sec"));
    let signers: Vec<&Vec<&str>> = rows
        .iter()
        .filter(|row| {
            matches!(row.first(), Some(&"sec") | Some(&"ssb"))
                && row.get(11).is_some_and(|caps| caps.contains('s'))
        })
        .collect();
    let (Some(primary), false) = (primary, signers.is_empty()) else {
        return Err(CheckResult::Problem(
            "It contains no signing key".to_string(),
        ));
    };
    let last = until(primary).min(signers.iter().map(|row| until(row)).max().unwrap());
    Ok((last != i64::MAX).then_some(last))
}

/// UTC calendar date of an epoch-millisecond instant, as the original's
/// `toISOString().slice(0, 10)`.
pub fn iso_date(epoch_ms: i64) -> String {
    // Civil-from-days algorithm (Howard Hinnant), days since 1970-01-01.
    let days = epoch_ms.div_euclid(DAY_MS) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A check outcome with the expiry already parsed to epoch milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    Expires(Option<i64>),
    Problem(String),
    Unknown(String),
}

pub fn log_line(name: &str, outcome: &CheckOutcome) -> String {
    match outcome {
        CheckOutcome::Problem(problem) => format!("{name}: {problem}"),
        CheckOutcome::Unknown(unknown) => format!("{name}: {unknown}"),
        CheckOutcome::Expires(Some(ms)) => format!("{name}: expires {}", iso_date(*ms)),
        CheckOutcome::Expires(None) => format!("{name}: does not expire"),
    }
}

pub fn issue_marker(repository: &str, name: &str) -> String {
    format!("<!-- token-expiry:{repository}:{name} -->")
}

/// Whether the open issue list already holds this secret's issue: the
/// original matches an issue whose body starts with the marker.
pub fn has_open_issue<'a>(bodies: impl IntoIterator<Item = Option<&'a str>>, marker: &str) -> bool {
    bodies
        .into_iter()
        .any(|body| body.is_some_and(|body| body.starts_with(marker)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueAction {
    /// Expiry unknown: leave everything as it is.
    Skip,
    /// Open the renewal issue with this status sentence.
    Open { status: String },
    /// Needs renewing, but the issue is already open.
    AlreadyOpen,
    /// Renewed: comment this, then close the issue as completed.
    Close { comment: String },
    /// Healthy and no issue open.
    Nothing,
}

pub fn issue_action(
    name: &str,
    outcome: &CheckOutcome,
    now_ms: i64,
    issue_open: bool,
) -> IssueAction {
    let (problem, expires) = match outcome {
        CheckOutcome::Unknown(_) => return IssueAction::Skip,
        CheckOutcome::Problem(problem) => (Some(problem.as_str()), None),
        CheckOutcome::Expires(expires) => (None, *expires),
    };
    let soon = expires.is_some_and(|ms| ms - now_ms < WARN_DAYS * DAY_MS);
    if problem.is_some() || soon {
        if issue_open {
            return IssueAction::AlreadyOpen;
        }
        let status = match (problem, expires) {
            (Some(problem), _) => format!("{problem}, so it has expired or was revoked."),
            (None, Some(ms)) if ms < now_ms => format!("It expired on {}.", iso_date(ms)),
            (None, Some(ms)) => format!("It expires on {}.", iso_date(ms)),
            (None, None) => unreachable!("soon implies an expiry"),
        };
        IssueAction::Open { status }
    } else if issue_open {
        let comment = match expires {
            Some(ms) => format!("Renewed: `{name}` now expires on {}.", iso_date(ms)),
            None => format!("Renewed: `{name}` no longer expires."),
        };
        IssueAction::Close { comment }
    } else {
        IssueAction::Nothing
    }
}

pub fn issue_title(repository: &str, name: &str) -> String {
    format!("Renew {name} in {repository}")
}

pub fn issue_body(repository: &str, name: &str, kind: TokenKind, status: &str) -> String {
    format!(
        "{}\nThe [`{name}`](https://github.com/{repository}/settings/secrets/actions) secret in {repository} needs renewing. {status}\n\n{}\n\nThis issue closes itself after the next check finds the renewed secret. To check now, run the Token expiry workflow in {repository}.",
        issue_marker(repository, name),
        kind.renewal()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_secrets_keep_known_order_and_skip_absent() {
        let present = present_secrets(&["PUSH_TOKEN", "UNKNOWN", "GITLAB_SYNC_BOT_TOKEN"]);
        assert_eq!(
            present,
            [
                ("GITLAB_SYNC_BOT_TOKEN", TokenKind::Gitlab),
                ("PUSH_TOKEN", TokenKind::Github)
            ]
        );
        assert_eq!(SECRET_KINDS.len(), 11);
    }

    #[test]
    fn github_header_is_normalized_and_problem_reads_status() {
        let headers =
            "HTTP/2 200\nGitHub-Authentication-Token-Expiration: 2027-01-02 03:04:05 UTC\n";
        assert_eq!(
            github_expiry(headers).as_deref(),
            Some("2027-01-02T03:04:05Z")
        );
        assert_eq!(github_expiry("x: y"), None);
        assert_eq!(
            github_problem(Some("gh: HTTP 401 Bad credentials")),
            CheckResult::Problem("GitHub rejects it (HTTP 401)".to_string())
        );
        assert_eq!(
            github_problem(None),
            CheckResult::Problem("GitHub rejects it (request failed)".to_string())
        );
    }

    #[test]
    fn gitlab_and_cloudflare_branches() {
        assert_eq!(
            gitlab_result(403, None),
            CheckResult::Unknown("its scopes cannot read its expiry".to_string())
        );
        assert_eq!(
            gitlab_result(401, None),
            CheckResult::Problem("GitLab rejects it (HTTP 401)".to_string())
        );
        assert_eq!(
            gitlab_result(200, Some("2027-03-04")),
            CheckResult::Expires(Some("2027-03-04T00:00:00Z".to_string()))
        );
        assert_eq!(gitlab_result(200, None), CheckResult::Expires(None));
        assert!(cloudflare_should_try_account(false, true));
        assert!(!cloudflare_should_try_account(true, true));
        assert!(!cloudflare_should_try_account(false, false));
        assert_eq!(
            cloudflare_result(true, false, None),
            CheckResult::Problem("Cloudflare rejects it".to_string())
        );
        assert_eq!(
            cloudflare_result(true, true, Some("2027-01-01T00:00:00Z")),
            CheckResult::Expires(Some("2027-01-01T00:00:00Z".to_string()))
        );
    }

    #[test]
    fn snap_and_gpg_parsing() {
        assert_eq!(
            snap_expiry("email: a@b.c\nexpires: 2027-05-06T00:00:00\n"),
            Some("2027-05-06T00:00:00".to_string())
        );
        assert_eq!(snap_expiry("email: a@b.c"), None);
        // Primary expires at 2000s, signing subkey at 1000s: the subkey wins.
        let listing = "sec:u:4096:1:ABC:1700000000:2000::u:::cESC:::\n\
                       ssb:u:4096:1:DEF:1700000000:1000:::::s:::\n";
        assert_eq!(gpg_expiry_ms(listing), Ok(Some(1_000_000)));
        // No expiry anywhere.
        let listing = "sec:u:4096:1:ABC:1700000000:::u:::scESC:::\n";
        assert_eq!(gpg_expiry_ms(listing), Ok(None));
        // Encryption-only subkey and a primary without sign capability.
        let listing = "sec:u:4096:1:ABC:1700000000:2000::u:::cESC:::\n\
                       ssb:u:4096:1:DEF:1700000000:1000:::::e:::\n";
        assert_eq!(
            gpg_expiry_ms(listing),
            Err(CheckResult::Problem(
                "It contains no signing key".to_string()
            ))
        );
    }

    #[test]
    fn iso_date_matches_utc_calendar() {
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(iso_date(-DAY_MS), "1969-12-31");
        // 2026-12-22T00:00:00Z
        assert_eq!(iso_date(1_797_897_600_000), "2026-12-22");
        assert_eq!(iso_date(1_797_897_600_000 + DAY_MS - 1), "2026-12-22");
    }

    #[test]
    fn issue_decisions_follow_warn_window() {
        let now = 1_797_897_600_000;
        assert_eq!(
            issue_action("X", &CheckOutcome::Unknown("?".into()), now, true),
            IssueAction::Skip
        );
        assert_eq!(
            issue_action(
                "X",
                &CheckOutcome::Expires(Some(now + 29 * DAY_MS)),
                now,
                false
            ),
            IssueAction::Open {
                status: "It expires on 2027-01-20.".to_string()
            }
        );
        // Exactly 30 days out is not soon.
        assert_eq!(
            issue_action(
                "X",
                &CheckOutcome::Expires(Some(now + 30 * DAY_MS)),
                now,
                false
            ),
            IssueAction::Nothing
        );
        assert_eq!(
            issue_action("X", &CheckOutcome::Expires(Some(now - DAY_MS)), now, false),
            IssueAction::Open {
                status: "It expired on 2026-12-21.".to_string()
            }
        );
        assert_eq!(
            issue_action("X", &CheckOutcome::Problem("bad".into()), now, true),
            IssueAction::AlreadyOpen
        );
        assert_eq!(
            issue_action("X", &CheckOutcome::Problem("bad".into()), now, false),
            IssueAction::Open {
                status: "bad, so it has expired or was revoked.".to_string()
            }
        );
    }

    #[test]
    fn renewed_secret_closes_issue_with_comment() {
        let now = 1_797_897_600_000;
        assert_eq!(
            issue_action(
                "PUSH_TOKEN",
                &CheckOutcome::Expires(Some(now + 90 * DAY_MS)),
                now,
                true
            ),
            IssueAction::Close {
                comment: "Renewed: `PUSH_TOKEN` now expires on 2027-03-22.".to_string()
            }
        );
        assert_eq!(
            issue_action("PUSH_TOKEN", &CheckOutcome::Expires(None), now, true),
            IssueAction::Close {
                comment: "Renewed: `PUSH_TOKEN` no longer expires.".to_string()
            }
        );
        assert_eq!(
            log_line("PUSH_TOKEN", &CheckOutcome::Expires(None)),
            "PUSH_TOKEN: does not expire"
        );
    }

    #[test]
    fn issue_text_and_marker_matching() {
        let marker = issue_marker("OpenTubeX/OpenTubeX", "PUSH_TOKEN");
        assert_eq!(
            marker,
            "<!-- token-expiry:OpenTubeX/OpenTubeX:PUSH_TOKEN -->"
        );
        assert!(has_open_issue(
            [
                None,
                Some("<!-- token-expiry:OpenTubeX/OpenTubeX:PUSH_TOKEN -->\nbody")
            ],
            &marker
        ));
        assert!(!has_open_issue(
            [Some(
                "see <!-- token-expiry:OpenTubeX/OpenTubeX:PUSH_TOKEN -->"
            )],
            &marker
        ));
        assert_eq!(
            issue_title("OpenTubeX/OpenTubeX", "PUSH_TOKEN"),
            "Renew PUSH_TOKEN in OpenTubeX/OpenTubeX"
        );
        let body = issue_body(
            "OpenTubeX/OpenTubeX",
            "PUSH_TOKEN",
            TokenKind::Github,
            "It expires on 2027-01-20.",
        );
        assert!(body.starts_with(&marker));
        assert!(body.contains("needs renewing. It expires on 2027-01-20."));
        assert!(body.contains(TokenKind::Github.renewal()));
    }
}
