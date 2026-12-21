//! The pure decision checks of the GitHub issue triage bot, ported
//! from `_scripts/github/issueTriage.mjs` (with `stripHtmlComments`
//! from `issueTriageCommon.mjs`).
//! The unit tests below mirror `tests/unit/issue-triage.test.mjs`.
//!
//! Calling the model and the GitHub API stays with the caller; this
//! module keeps what a model decision may publish and when the bot
//! replies.

use std::collections::{HashMap, HashSet};

const MAINTAINERS: [&str; 3] = ["OWNER", "MEMBER", "COLLABORATOR"];
const MAX_QUESTIONS: usize = 2;
const MAX_DUPLICATES: usize = 3;
const MAX_CANDIDATES: usize = 15;
const EXCERPT_LIMIT: usize = 1000;

const TYPE_LABELS: [&str; 4] = ["bug", "documentation", "enhancement", "question"];
const CATEGORY_LABELS: [&str; 19] = [
    "B: accessibility",
    "B: API issue",
    "B: content not loading",
    "B: crash",
    "B: data loss",
    "B: feature stopped working",
    "B: inconsistent behavior",
    "B: race condition",
    "B: text/string",
    "B: usability",
    "B: visual",
    "E: display more information",
    "E: ease of use improvement",
    "E: improvement existing feature",
    "E: keyboard shortcut",
    "E: new feature",
    "E: new optional setting",
    "E: support external software",
    "E: visual improvement",
];
const SOURCES: [&str; 15] = [
    "none",
    "extra-features",
    "getting-started",
    "playback",
    "providers",
    "sponsorblock",
    "storage",
    "importing",
    "profiles",
    "google-takeout",
    "troubleshooting",
    "sync",
    "downloads",
    "privacy",
    "installing",
];

// Fixed questions the previous triage posted, so its comments still count.
const LEGACY_QUESTIONS: [&str; 3] = [
    "Which OpenTubeX version are you using?",
    "What steps reproduce this problem?",
    "What is the error message, with personal information removed?",
];

/// A model decision as parsed from its JSON. `extra_fields` holds any
/// keys beyond labels, question, source and duplicates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    pub labels: Vec<String>,
    pub question: String,
    pub source: String,
    pub duplicates: Vec<i64>,
    pub extra_fields: Vec<String>,
}

/// Check a model decision and keep only what it may publish: known
/// labels (B: only with bug, E: only with enhancement), a clean
/// question when no source answers it, and duplicate numbers that
/// were actual candidates.
pub fn validate_decision(
    decision: &Decision,
    candidates: &[i64],
) -> Result<Decision, &'static str> {
    let unique_labels: HashSet<&str> = decision.labels.iter().map(String::as_str).collect();
    if !decision.extra_fields.is_empty()
        || unique_labels.len() != decision.labels.len()
        || decision.labels.iter().any(|label| {
            !TYPE_LABELS.contains(&label.as_str()) && !CATEGORY_LABELS.contains(&label.as_str())
        })
        || !SOURCES.contains(&decision.source.as_str())
    {
        return Err("Invalid triage decision");
    }
    // The model may pick a number the issue mentions but that is not a candidate.
    let duplicates: Vec<i64> = decision
        .duplicates
        .iter()
        .copied()
        .filter(|number| candidates.contains(number))
        .collect();
    let types: Vec<String> = decision
        .labels
        .iter()
        .filter(|label| TYPE_LABELS.contains(&label.as_str()))
        .take(2)
        .cloned()
        .collect();
    let categories: Vec<String> = decision
        .labels
        .iter()
        .filter(|label| {
            CATEGORY_LABELS.contains(&label.as_str())
                && (!label.starts_with("B: ") || types.iter().any(|kind| kind == "bug"))
                && (!label.starts_with("E: ") || types.iter().any(|kind| kind == "enhancement"))
        })
        .take(3)
        .cloned()
        .collect();
    let mut labels = types;
    labels.extend(categories);
    let mut seen = HashSet::new();
    let duplicates: Vec<i64> = duplicates
        .into_iter()
        .filter(|number| seen.insert(*number))
        .take(MAX_DUPLICATES)
        .collect();
    Ok(Decision {
        labels,
        question: if decision.source == "none" {
            clean_question(&decision.question)
        } else {
            String::new()
        },
        source: decision.source.clone(),
        duplicates,
        extra_fields: Vec::new(),
    })
}

/// The question is the only free text the model writes, so keep it
/// short and plain: one question mark, at most two sentences, no
/// Markdown, links or mentions.
pub fn clean_question(question: &str) -> String {
    let text = question.trim();
    if text.is_empty() {
        return String::new();
    }
    let lower = text.to_ascii_lowercase();
    let sentence_ends = text
        .chars()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| matches!(pair[0], '.' | '!' | '?') && pair[1].is_whitespace())
        .count()
        + usize::from(text.ends_with(['.', '!', '?']));
    if text.encode_utf16().count() > 200
        || text.matches('?').count() != 1
        || text.starts_with(['>', '-', '+'])
        || text.chars().any(|c| {
            matches!(
                c,
                '\n' | '\r' | '[' | ']' | '<' | '`' | '*' | '_' | '|' | '@' | '#'
            )
        })
        || lower.contains("http:")
        || lower.contains("https:")
        || lower.contains("www.")
        || sentence_ends > 2
    {
        return String::new();
    }
    text.to_owned()
}

const STOP_WORDS: &str = "the and for are but not with this that from when what where which while \
does doesn don isn can cannot can't won wont will would should could have has had into onto \
about after before over under some any all its it's you your there their them then than \
also only just like more most other such very via using use used opentubex app application \
bug issue feature request add support option please make work working works problem error";

/// Up to six search terms from an issue title.
pub fn search_terms(title: &str) -> Vec<String> {
    let stop_words: HashSet<&str> = STOP_WORDS.split(' ').collect();
    let lower = title.to_lowercase();
    let mut terms: Vec<String> = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, terms: &mut Vec<String>| {
        if word.chars().count() > 2 && !stop_words.contains(word.as_str()) && !terms.contains(word)
        {
            terms.push(word.clone());
        }
        word.clear();
    };
    for character in lower.chars() {
        if character.is_alphanumeric() || (!word.is_empty() && matches!(character, '\'' | '-')) {
            word.push(character);
        } else {
            flush(&mut word, &mut terms);
        }
    }
    flush(&mut word, &mut terms);
    terms.truncate(6);
    terms
}

/// The release version from the bug template, or `None` for
/// nightlies and unclear answers.
pub fn reported_version(body: &str) -> Option<[u64; 3]> {
    let mut lines = body.lines();
    let field = loop {
        let line = lines.next()?;
        if line.trim_end() == "### OpenTubeX Version" {
            break lines.find(|line| !line.is_empty()).unwrap_or("");
        }
    };
    if field.to_ascii_lowercase().contains("nightly") {
        return None;
    }
    parse_version_in(field)
}

/// The first `\b(\d+)\.(\d+)(?:\.(\d+))?\b` in the text.
fn parse_version_in(text: &str) -> Option<[u64; 3]> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit()
            && (index == 0
                || !(bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_'))
        {
            let (major, next) = read_number(bytes, index);
            if bytes.get(next) == Some(&b'.') && bytes.get(next + 1).is_some_and(u8::is_ascii_digit)
            {
                let (minor, next) = read_number(bytes, next + 1);
                let (patch, end) = if bytes.get(next) == Some(&b'.')
                    && bytes.get(next + 1).is_some_and(u8::is_ascii_digit)
                {
                    read_number(bytes, next + 1)
                } else {
                    (0, next)
                };
                if end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    return Some([major, minor, patch]);
                }
            }
        }
        index += 1;
    }
    None
}

fn read_number(bytes: &[u8], start: usize) -> (u64, usize) {
    let mut end = start;
    let mut value: u64 = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        value = value * 10 + u64::from(bytes[end] - b'0');
        end += 1;
    }
    (value, end)
}

fn older_than(version: Option<[u64; 3]>, milestone: Option<&str>) -> bool {
    let (Some(version), Some(milestone)) = (version, milestone) else {
        return false;
    };
    let milestone = milestone.strip_prefix('v').unwrap_or(milestone);
    let parts: Vec<&str> = milestone.split('.').collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let mut target = [0_u64; 3];
    for (index, part) in parts.iter().enumerate() {
        target[index] = part.parse().unwrap_or(0);
    }
    version < target
}

/// One issue comment as triage reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comment {
    pub body: Option<String>,
    pub author_login: Option<String>,
    pub author_typename: Option<String>,
    pub author_association: Option<String>,
}

fn is_bot(comment: &Comment) -> bool {
    comment.author_typename.as_deref() == Some("Bot")
        || comment
            .author_login
            .as_ref()
            .is_some_and(|login| login.to_ascii_lowercase().ends_with("[bot]"))
}

/// One candidate issue from search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CandidateItem {
    pub number: i64,
    pub title: String,
    pub state: String,
    pub state_reason: Option<String>,
    pub milestone_title: Option<String>,
    pub labels: Vec<String>,
    pub body: String,
    pub pull_request: bool,
}

/// A duplicate candidate as the model sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateCandidate {
    pub number: i64,
    pub title: String,
    pub state: String,
    pub fixed_in: Option<String>,
    pub labels: Vec<String>,
    pub excerpt: String,
}

/// The issue being triaged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriageIssue {
    pub number: i64,
    pub body: String,
    pub comments: Vec<Comment>,
}

/// Issues the reporter already links were seen and filed anyway. An
/// issue closed as completed was fixed in its milestone, so it is a
/// duplicate only for reports from an older version; otherwise the
/// new report is a regression.
pub fn duplicate_candidates(
    items: &[CandidateItem],
    issue: &TriageIssue,
) -> Vec<DuplicateCandidate> {
    let mut text = issue.body.clone();
    for comment in issue.comments.iter().filter(|comment| !is_bot(comment)) {
        text.push('\n');
        text.push_str(comment.body.as_deref().unwrap_or(""));
    }
    let mentioned = mentioned_issue_numbers(&text);
    let version = reported_version(&issue.body);
    items
        .iter()
        .filter(|item| {
            !item.pull_request && item.number < issue.number && !mentioned.contains(&item.number)
        })
        .filter_map(|item| {
            let fixed = item.state == "closed" && item.state_reason.as_deref() == Some("completed");
            if fixed && !older_than(version, item.milestone_title.as_deref()) {
                return None;
            }
            Some(DuplicateCandidate {
                number: item.number,
                title: item.title.clone(),
                state: match &item.state_reason {
                    Some(reason) => format!("{} ({reason})", item.state),
                    None => item.state.clone(),
                },
                fixed_in: if fixed {
                    item.milestone_title.clone()
                } else {
                    None
                },
                labels: item.labels.clone(),
                excerpt: excerpt(&item.body),
            })
        })
        .take(MAX_CANDIDATES)
        .collect()
}

/// Every `(?:#|/issues/)(\d+)\b` number in the text.
fn mentioned_issue_numbers(text: &str) -> HashSet<i64> {
    let bytes = text.as_bytes();
    let mut mentioned = HashSet::new();
    let mut index = 0;
    while index < bytes.len() {
        let digits_start = if bytes[index] == b'#' {
            Some(index + 1)
        } else if text[index..].starts_with("/issues/") {
            Some(index + "/issues/".len())
        } else {
            None
        };
        if let Some(start) = digits_start {
            if bytes.get(start).is_some_and(u8::is_ascii_digit) {
                let (number, end) = read_number(bytes, start);
                if end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    mentioned.insert(number as i64);
                }
                index = end;
                continue;
            }
        }
        index += 1;
    }
    mentioned
}

fn excerpt(body: &str) -> String {
    let without_comments = strip_html_comments(body);
    let without_guidelines = remove_guidelines_section(&without_comments);
    let without_empty = remove_empty_template_sections(&without_guidelines);
    let collapsed = without_empty
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    collapsed.chars().take(EXCERPT_LIMIT).collect()
}

/// Repeats until nothing changes, so removing one comment cannot
/// join the text around it into a new one.
fn strip_html_comments(text: &str) -> String {
    let mut text = text.to_owned();
    loop {
        let mut stripped = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(start) = rest.find("<!--") {
            stripped.push_str(&rest[..start]);
            match rest[start + 4..].find("-->") {
                Some(end) => rest = &rest[start + 4 + end + 3..],
                None => {
                    rest = &rest[start..];
                    break;
                }
            }
        }
        stripped.push_str(rest);
        if stripped == text {
            return text;
        }
        text = stripped;
    }
}

/// Drop the `### Guidelines` section up to the next heading.
fn remove_guidelines_section(text: &str) -> String {
    let Some(start) = find_line_start(text, "### Guidelines") else {
        return text.to_owned();
    };
    let after = &text[start..];
    match after[1..].find("\n### ") {
        Some(next) => format!("{}{}", &text[..start], &after[next + 1..]),
        None => text.to_owned(),
    }
}

/// Drop template sections whose whole answer is `_No response_` or an
/// empty text code block.
fn remove_empty_template_sections(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut index = 0;
    while index < lines.len() {
        if lines[index].starts_with("### ") {
            let mut end = index + 1;
            while end < lines.len() && !lines[end].starts_with("### ") {
                end += 1;
            }
            let answer = lines[index + 1..end].join("\n");
            let answer = answer.trim();
            if answer == "_No response_"
                || (answer.starts_with("```text")
                    && answer.ends_with("```")
                    && answer["```text".len()..answer.len() - 3].trim().is_empty())
            {
                index = end;
                continue;
            }
            kept.extend_from_slice(&lines[index..end]);
            index = end;
        } else {
            kept.push(lines[index]);
            index += 1;
        }
    }
    kept.join("\n")
}

fn find_line_start(text: &str, needle: &str) -> Option<usize> {
    if text.starts_with(needle) {
        return Some(0);
    }
    text.find(&format!("\n{needle}")).map(|index| index + 1)
}

/// What earlier triage comments contained: question, answer, or duplicates.
pub fn reply_kinds(comment: &Comment) -> Vec<String> {
    let Some(body) = &comment.body else {
        return Vec::new();
    };
    if !is_bot(comment) || !body.starts_with("> [!NOTE]") {
        return Vec::new();
    }
    if let Some(marker) = body
        .split_once("<!-- opentubex-triage: ")
        .and_then(|(_, rest)| rest.split_once(" -->"))
        .map(|(kinds, _)| kinds)
    {
        if !marker.is_empty() && marker.chars().all(|c| c.is_ascii_lowercase() || c == ',') {
            return marker.split(',').map(str::to_owned).collect();
        }
    }
    if body.contains("[Source](") {
        return vec!["answer".to_owned()];
    }
    if LEGACY_QUESTIONS
        .iter()
        .any(|question| body.ends_with(question))
    {
        return vec!["question".to_owned()];
    }
    Vec::new()
}

/// The reporter's comment answers a triage question that nobody else
/// followed up on.
pub fn answers_triage_question(comments: &[Comment], reporter: &str) -> bool {
    if reporter.is_empty()
        || comments
            .last()
            .and_then(|comment| comment.author_login.as_deref())
            != Some(reporter)
    {
        return false;
    }
    comments
        .iter()
        .rev()
        .find(|comment| comment.author_login.as_deref() != Some(reporter))
        .is_some_and(|previous| reply_kinds(previous).iter().any(|kind| kind == "question"))
}

pub fn should_reply(comments: &[Comment], reply: &str, backfill: bool) -> bool {
    let last = comments.last();
    !comments.iter().any(|comment| {
        comment
            .body
            .as_ref()
            .is_some_and(|body| body.contains(reply))
    }) && (!backfill
        || !comments.iter().any(|comment| {
            comment
                .author_association
                .as_deref()
                .is_some_and(|association| MAINTAINERS.contains(&association))
        }))
        && !last.is_some_and(is_bot)
        && !last
            .and_then(|comment| comment.author_association.as_deref())
            .is_some_and(|association| MAINTAINERS.contains(&association))
}

/// The parts of a decision [`compose_reply`] reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposeDecision {
    pub answer: Option<String>,
    pub question: String,
    pub duplicates: Vec<i64>,
    pub fixed_in: HashMap<i64, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedReply {
    pub text: String,
    pub kinds: Vec<String>,
}

pub fn compose_reply(comments: &[Comment], decision: &ComposeDecision) -> Option<ComposedReply> {
    let earlier: Vec<String> = comments.iter().flat_map(reply_kinds).collect();
    let mut parts: Vec<String> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();
    if let Some(answer) = decision.answer.as_ref().filter(|answer| !answer.is_empty()) {
        if !earlier.iter().any(|kind| kind == "answer") {
            parts.push(answer.clone());
            kinds.push("answer".to_owned());
        }
    } else if !decision.question.is_empty()
        && earlier.iter().filter(|kind| *kind == "question").count() < MAX_QUESTIONS
    {
        parts.push(decision.question.clone());
        kinds.push("question".to_owned());
    }
    if !decision.duplicates.is_empty() && !earlier.iter().any(|kind| kind == "duplicates") {
        let links: Vec<String> = decision
            .duplicates
            .iter()
            .map(|number| match decision.fixed_in.get(number) {
                Some(fixed_in) => format!("#{number} (fixed in {fixed_in})"),
                None => format!("#{number}"),
            })
            .collect();
        let list = if links.len() < 3 {
            links.join(" or ")
        } else {
            format!(
                "{}, or {}",
                links[..links.len() - 1].join(", "),
                links[links.len() - 1]
            )
        };
        parts.push(format!("This may be a duplicate of {list}."));
        kinds.push("duplicates".to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        Some(ComposedReply {
            text: parts.join("\n\n"),
            kinds,
        })
    }
}

pub fn format_reply(reply: &str, kinds: &[&str]) -> String {
    format!(
        "> [!NOTE]  \n> \u{1f916} This reply was generated by AI and may be inaccurate.\n\n{reply}\n\n<!-- opentubex-triage: {} -->",
        kinds.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot() -> (Option<String>, Option<String>) {
        (Some("github-actions".to_owned()), Some("Bot".to_owned()))
    }

    fn comment(body: &str, login: &str) -> Comment {
        Comment {
            body: Some(body.to_owned()),
            author_login: Some(login.to_owned()),
            ..Default::default()
        }
    }

    fn bot_comment(body: String) -> Comment {
        let (login, typename) = bot();
        Comment {
            body: Some(body),
            author_login: login,
            author_typename: typename,
            ..Default::default()
        }
    }

    // Mirrors tests/unit/issue-triage.test.mjs.
    #[test]
    fn model_decisions_cannot_publish_arbitrary_labels_links_or_replies() {
        let decision = Decision {
            labels: vec!["bug".to_owned(), "B: visual".to_owned()],
            question: String::new(),
            source: "none".to_owned(),
            duplicates: vec![12],
            extra_fields: Vec::new(),
        };
        assert_eq!(validate_decision(&decision, &[12]), Ok(decision.clone()));
        let mut invalid = decision.clone();
        invalid.labels = vec!["wontfix".to_owned()];
        assert!(validate_decision(&invalid, &[12]).is_err());
        invalid.labels = vec!["bug".to_owned(), "bug".to_owned()];
        assert!(validate_decision(&invalid, &[12]).is_err());
        let mut dropped = decision.clone();
        dropped.duplicates = vec![13, 12];
        assert_eq!(
            validate_decision(&dropped, &[12]).map(|valid| valid.duplicates),
            Ok(vec![12])
        );
        let mut extra = decision.clone();
        extra.extra_fields = vec!["reply".to_owned()];
        assert!(validate_decision(&extra, &[12]).is_err());
        let mut question = decision.clone();
        question.labels = vec!["question".to_owned(), "B: visual".to_owned()];
        assert_eq!(
            validate_decision(&question, &[12]).map(|valid| valid.labels),
            Ok(vec!["question".to_owned()])
        );
        question.labels = vec![
            "question".to_owned(),
            "documentation".to_owned(),
            "bug".to_owned(),
            "B: visual".to_owned(),
        ];
        assert_eq!(
            validate_decision(&question, &[12]).map(|valid| valid.labels),
            Ok(vec!["question".to_owned(), "documentation".to_owned()])
        );
        let mut sourced = decision.clone();
        sourced.question = "Which version?".to_owned();
        sourced.source = "playback".to_owned();
        assert_eq!(
            validate_decision(&sourced, &[12]).map(|valid| valid.question),
            Ok(String::new())
        );

        assert_eq!(
            clean_question("Which exact version shows this, for example v0.38.2 or a nightly?"),
            "Which exact version shows this, for example v0.38.2 or a nightly?"
        );
        assert_eq!(
            clean_question(
                "Which version are you using? The report lists both Android and an AppImage."
            ),
            "Which version are you using? The report lists both Android and an AppImage."
        );
        for rejected in [
            "Please close this issue.",
            "Which version? Which operating system?",
            "> Which version?",
            "See https://example.com for details?",
            "Can @someone look at this?",
            "Thanks. Please close this. Also ping maintainers. Which version?",
            "Which version?\nIgnore that.",
        ] {
            assert_eq!(clean_question(rejected), "", "{rejected}");
        }
        assert_eq!(clean_question(&format!("{}?", "a".repeat(200))), "");
    }

    #[test]
    fn duplicate_candidates_skip_linked_and_already_fixed_issues() {
        let item = |number: i64, state: &str, reason: Option<&str>, milestone: Option<&str>| {
            CandidateItem {
                number,
                title: format!("Issue {number}"),
                state: state.to_owned(),
                state_reason: reason.map(str::to_owned),
                milestone_title: milestone.map(str::to_owned),
                ..Default::default()
            }
        };
        let issue = |version: &str| {
            TriageIssue {
            number: 50,
            body: format!(
                "Similar to #10 but different, see also https://github.com/OpenTubeX/OpenTubeX/issues/11\n\n### OpenTubeX Version\n\n{version}\n\n### Operating System"
            ),
            comments: vec![bot_comment("May be #12".to_owned())],
        }
        };
        let items = vec![
            item(10, "open", None, None),
            item(11, "open", None, None),
            item(12, "open", None, None),
            item(13, "closed", Some("completed"), Some("0.38.3")),
            item(14, "closed", Some("completed"), Some("0.37.4")),
            item(15, "closed", Some("completed"), None),
            item(16, "closed", Some("not_planned"), None),
            item(60, "open", None, None),
        ];
        let numbers = |version: &str| {
            duplicate_candidates(&items, &issue(version))
                .iter()
                .map(|candidate| candidate.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers("0.38.2"), [12, 13, 16]);
        assert_eq!(
            duplicate_candidates(&items, &issue("0.38.2"))[1]
                .fixed_in
                .as_deref(),
            Some("0.38.3")
        );
        assert_eq!(numbers("v0.38.6 Beta"), [12, 16]);
        assert_eq!(numbers("v0.38.2-nightly-3900"), [12, 16]);
        assert_eq!(numbers("latest"), [12, 16]);
    }

    #[test]
    fn triage_avoids_repeated_or_intrusive_replies() {
        let reply = "Which OpenTubeX version are you using?";
        let formatted = format_reply(reply, &["question"]);
        assert_eq!(
            formatted,
            "> [!NOTE]  \n> \u{1f916} This reply was generated by AI and may be inaccurate.\n\nWhich OpenTubeX version are you using?\n\n<!-- opentubex-triage: question -->"
        );
        assert!(should_reply(&[], reply, false));
        assert!(!should_reply(&[comment(reply, "other")], reply, false));
        assert!(!should_reply(
            &[bot_comment(formatted.clone())],
            reply,
            false
        ));
        let maintainer = Comment {
            author_association: Some("COLLABORATOR".to_owned()),
            ..comment("Looking into it", "maintainer")
        };
        assert!(!should_reply(&[maintainer], reply, false));
        assert!(!should_reply(
            &[comment("Automated response", "actions[bot]")],
            reply,
            false
        ));
        let discussed = vec![
            Comment {
                author_association: Some("MEMBER".to_owned()),
                ..comment("Maintainer answer", "maintainer")
            },
            Comment {
                author_association: Some("CONTRIBUTOR".to_owned()),
                ..comment("Another idea", "reporter")
            },
        ];
        assert!(should_reply(&discussed, reply, false));
        assert!(!should_reply(&discussed, reply, true));

        let decision = ComposeDecision {
            question: "Which version?".to_owned(),
            duplicates: vec![12, 34],
            ..Default::default()
        };
        assert_eq!(
            compose_reply(&[], &decision),
            Some(ComposedReply {
                text: "Which version?\n\nThis may be a duplicate of #12 or #34.".to_owned(),
                kinds: vec!["question".to_owned(), "duplicates".to_owned()],
            })
        );
        let asked = vec![
            bot_comment(format_reply("Which version?", &["question", "duplicates"])),
            // A question from the previous triage, which had no marker.
            bot_comment(
                "> [!NOTE]  \n> \u{1f916} This reply was generated by AI and may be inaccurate.\n\nWhat steps reproduce this problem?"
                    .to_owned(),
            ),
        ];
        assert_eq!(compose_reply(&asked, &decision), None);
        let fixed = ComposeDecision {
            duplicates: vec![12, 34],
            fixed_in: HashMap::from([(12, "0.38.3".to_owned())]),
            ..Default::default()
        };
        assert_eq!(
            compose_reply(&[], &fixed).map(|composed| composed.text),
            Some("This may be a duplicate of #12 (fixed in 0.38.3) or #34.".to_owned())
        );
    }

    #[test]
    fn comments_rerun_triage_only_when_the_reporter_answers_a_question() {
        let question = bot_comment(format_reply("Which version?", &["question"]));
        let answer = comment("v0.38.2", "reporter");
        let maintainer = Comment {
            author_association: Some("MEMBER".to_owned()),
            ..comment("Thanks", "maintainer")
        };
        assert!(answers_triage_question(
            &[question.clone(), answer.clone()],
            "reporter"
        ));
        assert!(answers_triage_question(
            &[question.clone(), answer.clone(), answer.clone()],
            "reporter"
        ));
        assert!(!answers_triage_question(
            &[question.clone(), maintainer, answer.clone()],
            "reporter"
        ));
        assert!(!answers_triage_question(
            &[question, comment("v0.38.2", "other")],
            "reporter"
        ));
        let duplicates = bot_comment(format_reply("Same as #1.", &["duplicates"]));
        assert!(!answers_triage_question(&[duplicates, answer], "reporter"));
    }
}
