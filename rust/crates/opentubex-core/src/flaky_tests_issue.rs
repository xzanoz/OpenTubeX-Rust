//! Flaky-tests issue body, ported from `_scripts/github/flakyTestsIssue.mjs`.
//! The unit tests below mirror `tests/unit/flaky-tests-issue.test.mjs`.
//!
//! Only the pure body merge is ported; reading the shard report files and
//! writing the body back stay with the caller. Each list item carries its
//! own data in an HTML comment, so deleting the line after fixing a test
//! also resets its count.

const MAX_BRANCHES: usize = 5;

/// Each kind of test has its own issue and its own report file in the
/// shard artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlakyKind {
    E2e,
    Android,
    Ios,
}

impl FlakyKind {
    pub fn report(self) -> &'static str {
        match self {
            FlakyKind::E2e => "e2e-flaky.json",
            FlakyKind::Android => "android-flaky.json",
            FlakyKind::Ios => "ios-flaky.json",
        }
    }

    fn description(self) -> &'static str {
        match self {
            FlakyKind::E2e => "E2E tests",
            FlakyKind::Android => "Android instrumentation and WebView script tests",
            FlakyKind::Ios => "iOS and iPadOS simulator tests",
        }
    }

    fn workflow(self) -> &'static str {
        match self {
            FlakyKind::E2e => "E2E",
            FlakyKind::Android => "Android Tests",
            FlakyKind::Ios => "iOS and iPadOS",
        }
    }
}

/// One flaky test from a run's report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlakyTest<'a> {
    pub project: &'a str,
    pub title: &'a str,
    pub file: &'a str,
    pub line: i64,
}

/// The run whose flaky tests are merged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlakyRun<'a> {
    pub run_url: &'a str,
    pub branch: &'a str,
    pub date: &'a str,
    pub kind: FlakyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    file: String,
    title: String,
    line: i64,
    projects: Vec<String>,
    count: i64,
    branches: Vec<String>,
    last_seen: String,
    last_run: String,
}

// Test titles and branch names come from PR runs; keep them inert in Markdown.
fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'").replace('\n', " "))
}

/// The entry JSON of one body line, if it carries one: the JavaScript
/// `/<!-- flaky-test (\{.*\}) -->\s*$/`, whose `.*` is greedy.
fn entry_json(line: &str) -> Option<&str> {
    let start = line.find("<!-- flaky-test {")? + "<!-- flaky-test ".len();
    let rest = &line[start..];
    // The last `} -->` that leaves only whitespace after it.
    let mut search = rest.len();
    loop {
        let end = rest[..search].rfind("} -->")?;
        if rest[end + 5..].trim().is_empty() {
            return Some(&rest[..end + 1]);
        }
        search = end;
    }
}

fn parse_entries(body: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in body.split('\n') {
        let Some(json) = entry_json(line) else {
            continue;
        };
        // A hand-edited entry that no longer parses is dropped.
        let Some(entry) = parse_entry(json) else {
            continue;
        };
        // The JavaScript `Map` keyed by file and title keeps the first
        // position and the last value.
        match entries
            .iter_mut()
            .find(|old| old.file == entry.file && old.title == entry.title)
        {
            Some(old) => *old = entry,
            None => entries.push(entry),
        }
    }
    entries
}

/// Merge one run's flaky tests into the issue body.
pub fn update_flaky_tests_body(body: &str, flaky_tests: &[FlakyTest], run: &FlakyRun) -> String {
    let mut entries = parse_entries(body);
    for test in flaky_tests {
        let index = match entries
            .iter()
            .position(|entry| entry.file == test.file && entry.title == test.title)
        {
            Some(index) => index,
            None => {
                entries.push(Entry {
                    file: test.file.to_owned(),
                    title: test.title.to_owned(),
                    line: test.line,
                    projects: Vec::new(),
                    count: 0,
                    branches: Vec::new(),
                    last_seen: String::new(),
                    last_run: String::new(),
                });
                entries.len() - 1
            }
        };
        let entry = &mut entries[index];
        entry.line = test.line;
        entry.count += 1;
        if !entry.projects.iter().any(|project| project == test.project) {
            entry.projects.push(test.project.to_owned());
        }
        entry.projects.sort();
        let mut branches = vec![run.branch.to_owned()];
        for branch in &entry.branches {
            if !branches.contains(branch) {
                branches.push(branch.clone());
            }
        }
        branches.truncate(MAX_BRANCHES);
        entry.branches = branches;
        entry.last_seen = run.date.to_owned();
        entry.last_run = run.run_url.to_owned();
    }

    entries.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.last_seen.cmp(&a.last_seen))
            .then_with(|| a.file.cmp(&b.file))
    });
    let items: Vec<String> = entries
        .iter()
        .map(|entry| {
            // Escapes keep "|" and "-->" from ending the comment or a
            // Markdown table.
            let data = entry_to_json(entry)
                .replace('>', "\\u003e")
                .replace('|', "\\u007c");
            format!(
                "- **{}×** {} {} ({}), last on {} in [this run]({}) on {} <!-- flaky-test {} -->",
                entry.count,
                code(&format!("{}:{}", entry.file, entry.line)),
                code(&entry.title),
                entry
                    .projects
                    .iter()
                    .map(|project| code(project))
                    .collect::<Vec<_>>()
                    .join(", "),
                entry.last_seen,
                entry.last_run,
                entry
                    .branches
                    .iter()
                    .map(|branch| code(branch))
                    .collect::<Vec<_>>()
                    .join(", "),
                data
            )
        })
        .collect();

    let mut lines = vec![
        format!(
            "{} that failed and then passed on retry in CI, most frequent first. \
             The Flaky Tests workflow updates this list after every {} run.",
            run.kind.description(),
            run.kind.workflow()
        ),
        String::new(),
        "Fix these in batches. After fixing a test, delete its line; it comes back if the test flakes again."
            .to_owned(),
        String::new(),
    ];
    if items.is_empty() {
        lines.push("No flaky tests recorded.".to_owned());
    } else {
        lines.extend(items);
    }
    lines.push(String::new());
    lines.join("\n")
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn entry_to_json(entry: &Entry) -> String {
    let list = |items: &[String]| {
        items
            .iter()
            .map(|item| json_string(item))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{{\"file\":{},\"title\":{},\"line\":{},\"projects\":[{}],\"count\":{},\
         \"branches\":[{}],\"lastSeen\":{},\"lastRun\":{}}}",
        json_string(&entry.file),
        json_string(&entry.title),
        entry.line,
        list(&entry.projects),
        entry.count,
        list(&entry.branches),
        json_string(&entry.last_seen),
        json_string(&entry.last_run)
    )
}

/// Just enough JSON for an entry object: string keys, and string, number
/// or string-array values. Anything else does not parse, as a hand-edited
/// entry would not survive the JavaScript either.
struct Json<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Json<'_> {
    fn ws(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.pos += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Option<()> {
        self.ws();
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            Some(())
        } else {
            None
        }
    }

    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let byte = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match byte {
                b'"' => return Some(out),
                b'\\' => {
                    let escape = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.unicode_escape()?),
                        _ => return None,
                    }
                }
                // Raw control characters are not valid JSON strings.
                0..=0x1f => return None,
                _ => {
                    // Copy the whole UTF-8 sequence.
                    let start = self.pos - 1;
                    let len = utf8_len(byte)?;
                    let text = std::str::from_utf8(self.bytes.get(start..start + len)?).ok()?;
                    out.push_str(text);
                    self.pos = start + len;
                }
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let text = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
        self.pos += 4;
        u32::from_str_radix(text, 16).ok()
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if (0xd800..0xdc00).contains(&first) {
            // A high surrogate must be followed by a low one.
            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                return None;
            }
            self.pos += 2;
            let second = self.hex4()?;
            if !(0xdc00..0xe000).contains(&second) {
                return None;
            }
            char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00))
        } else {
            char::from_u32(first)
        }
    }

    fn number(&mut self) -> Option<i64> {
        self.ws();
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
            self.pos += 1;
        }
        // Counts and lines are integers; a fraction or exponent is a
        // hand edit this port does not carry.
        if matches!(self.bytes.get(self.pos), Some(b'.' | b'e' | b'E')) {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse()
            .ok()
    }

    fn string_array(&mut self) -> Option<Vec<String>> {
        self.eat(b'[')?;
        let mut items = Vec::new();
        if self.eat(b']').is_some() {
            return Some(items);
        }
        loop {
            items.push(self.string()?);
            if self.eat(b']').is_some() {
                return Some(items);
            }
            self.eat(b',')?;
        }
    }
}

fn utf8_len(first: u8) -> Option<usize> {
    match first {
        0x00..=0x7f => Some(1),
        0xc0..=0xdf => Some(2),
        0xe0..=0xef => Some(3),
        0xf0..=0xf7 => Some(4),
        _ => None,
    }
}

fn parse_entry(json: &str) -> Option<Entry> {
    let mut parser = Json {
        bytes: json.as_bytes(),
        pos: 0,
    };
    let mut entry = Entry {
        file: String::new(),
        title: String::new(),
        line: 0,
        projects: Vec::new(),
        count: 0,
        branches: Vec::new(),
        last_seen: String::new(),
        last_run: String::new(),
    };
    let mut seen = [false; 8];
    parser.eat(b'{')?;
    if parser.eat(b'}').is_none() {
        loop {
            let key = parser.string()?;
            parser.eat(b':')?;
            let slot = match key.as_str() {
                "file" => {
                    entry.file = parser.string()?;
                    0
                }
                "title" => {
                    entry.title = parser.string()?;
                    1
                }
                "line" => {
                    entry.line = parser.number()?;
                    2
                }
                "projects" => {
                    entry.projects = parser.string_array()?;
                    3
                }
                "count" => {
                    entry.count = parser.number()?;
                    4
                }
                "branches" => {
                    entry.branches = parser.string_array()?;
                    5
                }
                "lastSeen" => {
                    entry.last_seen = parser.string()?;
                    6
                }
                "lastRun" => {
                    entry.last_run = parser.string()?;
                    7
                }
                _ => return None,
            };
            seen[slot] = true;
            if parser.eat(b'}').is_some() {
                break;
            }
            parser.eat(b',')?;
        }
    }
    parser.ws();
    if parser.pos != json.len() || !seen.iter().all(|slot| *slot) {
        return None;
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILMSTRIP: FlakyTest = FlakyTest {
        project: "offline",
        title: "finger drags on the seek bar show the filmstrip, taps do not",
        file: "e2e/tests/offline/seekbar-filmstrip.spec.mjs",
        line: 356,
    };

    fn run(body: &str, tests: &[FlakyTest], branch: &str) -> String {
        update_flaky_tests_body(
            body,
            tests,
            &FlakyRun {
                run_url: &format!("https://example.test/runs/{branch}"),
                branch,
                date: "2026-10-28",
                kind: FlakyKind::E2e,
            },
        )
    }

    fn items(body: &str) -> Vec<&str> {
        body.split('\n')
            .filter(|line| line.starts_with("- "))
            .collect()
    }

    #[test]
    fn keeps_untrusted_titles_and_branches_inert() {
        let hostile = FlakyTest {
            title: "ping @someone `x` | --> --!> <b>[link](https://evil.test)",
            ..FILMSTRIP
        };
        let body = run("", &[hostile], "feature/`a`-->");
        let line = items(&body)[0];

        assert!(
            line.contains("`ping @someone 'x' | --> --!> <b>[link](https://evil.test)`"),
            "{line}"
        );
        assert!(line.contains("on `feature/'a'-->`"), "{line}");
        // No ">" may end the comment early, whether as "-->" or "--!>".
        let data = &line[line.find("<!-- flaky-test").unwrap()..];
        assert!(data.ends_with(" -->"), "{data}");
        assert!(!data[..data.len() - 1].contains('>'));
        assert!(!data.contains('|'));
        let again = run(&body, &[hostile], "pr-b");
        assert!(items(&again)[0].contains("**2×**"), "{again}");
    }

    #[test]
    fn counts_projects_and_branches_accumulate() {
        let mut body = String::new();
        for (project, branch) in [
            ("offline", "main"),
            ("online", "pr-1"),
            ("offline", "pr-2"),
            ("offline", "pr-3"),
            ("offline", "pr-4"),
            ("offline", "pr-5"),
            ("offline", "pr-6"),
        ] {
            body = run(
                &body,
                &[FlakyTest {
                    project,
                    ..FILMSTRIP
                }],
                branch,
            );
        }
        let line = items(&body)[0];
        assert!(line.contains("**7×**"), "{line}");
        assert!(line.contains("(`offline`, `online`)"), "{line}");
        // Newest branch first, at most five kept.
        assert!(
            line.contains("on `pr-6`, `pr-5`, `pr-4`, `pr-3`, `pr-2` "),
            "{line}"
        );
    }

    #[test]
    fn most_frequent_first_then_most_recent() {
        let other = FlakyTest {
            title: "another test",
            file: "e2e/tests/other.spec.mjs",
            ..FILMSTRIP
        };
        let body = run("", &[FILMSTRIP, other], "main");
        let body = run(&body, &[other], "main");
        let lines = items(&body);
        assert!(lines[0].contains("another test"), "{body}");
        assert!(lines[1].contains("filmstrip"), "{body}");
    }

    #[test]
    fn an_empty_run_records_nothing() {
        let body = run("", &[], "main");
        assert!(body.contains("No flaky tests recorded."));
        assert!(body.starts_with("E2E tests that failed"));
        assert!(body.ends_with('\n'));
    }

    #[test]
    fn a_hand_edited_entry_that_no_longer_parses_is_dropped() {
        let body = "- **9×** `x` <!-- flaky-test {not json} -->\n";
        let body = run(body, &[FILMSTRIP], "main");
        assert_eq!(items(&body).len(), 1);
        assert!(items(&body)[0].contains("**1×**"));
    }

    #[test]
    fn kinds_have_their_own_header_and_report() {
        let body = update_flaky_tests_body(
            "",
            &[],
            &FlakyRun {
                run_url: "https://example.test/runs/1",
                branch: "main",
                date: "2026-10-28",
                kind: FlakyKind::Android,
            },
        );
        assert!(body.starts_with(
            "Android instrumentation and WebView script tests that failed and then passed on retry in CI, most frequent first. The Flaky Tests workflow updates this list after every Android Tests run."
        ));
        assert_eq!(FlakyKind::Ios.report(), "ios-flaky.json");
    }
}
