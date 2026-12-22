//! Port of `e2e/flaky-reporter.mjs`.
//!
//! The Playwright reporter lists tests that failed and then passed on
//! retry: CI sets `E2E_FLAKY_REPORT` to collect them for the flaky-test
//! issue and annotates each one on GitHub Actions. Reading the environment,
//! making the file path relative to the working directory, writing the
//! report, and printing annotations stay with the caller; this module
//! keeps the selection, title, JSON, and annotation formatting. There is
//! no JS unit test for this module; the tests below come from the source
//! branches.

/// One finished test as the caller reads it from the Playwright suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    /// Playwright outcome, such as `expected`, `unexpected`, or `flaky`.
    pub outcome: String,
    pub project: String,
    /// Root, project, file, then describe blocks and the title.
    pub title_path: Vec<String>,
    /// Path relative to the repository root, as annotations resolve there.
    pub file: String,
    pub line: u32,
}

/// One flaky test in the report, in the JavaScript object's key order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlakyTest {
    pub project: String,
    pub title: String,
    pub file: String,
    pub line: u32,
}

/// The tests that failed and then passed on retry. The title drops the
/// root, project, and file entries of the title path and joins the rest
/// (describe blocks and the title) with ` › `.
pub fn flaky_tests(results: &[TestResult]) -> Vec<FlakyTest> {
    results
        .iter()
        .filter(|result| result.outcome == "flaky")
        .map(|result| FlakyTest {
            project: result.project.clone(),
            title: result
                .title_path
                .iter()
                .skip(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" › "),
            file: result.file.clone(),
            line: result.line,
        })
        .collect()
}

/// Whether `onEnd` writes anything: no output path in the environment, or
/// no flaky tests, and the reporter returns without writing.
pub fn should_write_report(output: Option<&str>, flaky: &[FlakyTest]) -> bool {
    matches!(output, Some(path) if !path.is_empty()) && !flaky.is_empty()
}

/// The report file contents: `JSON.stringify` of the flaky list, with no
/// trailing newline.
pub fn report_json(flaky: &[FlakyTest]) -> String {
    let entries: Vec<String> = flaky
        .iter()
        .map(|test| {
            format!(
                "{{\"project\":{},\"title\":{},\"file\":{},\"line\":{}}}",
                json_string(&test.project),
                json_string(&test.title),
                json_string(&test.file),
                test.line
            )
        })
        .collect();
    format!("[{}]", entries.join(","))
}

/// The GitHub Actions `::warning` annotation lines, one per flaky test.
/// Empty unless the caller reports running on GitHub Actions.
pub fn annotation_lines(flaky: &[FlakyTest], github_actions: bool) -> Vec<String> {
    if !github_actions {
        return Vec::new();
    }
    flaky
        .iter()
        .map(|test| {
            format!(
                "::warning file={},line={},title=Flaky test::[{}] {} passed only on retry",
                test.file, test.line, test.project, test.title
            )
        })
        .collect()
}

/// Playwright reporters that print to stdio suppress the default output;
/// this one does not.
pub fn prints_to_stdio() -> bool {
    false
}

/// A JSON string literal, escaped as `JSON.stringify` escapes it.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(outcome: &str, title_path: &[&str]) -> TestResult {
        TestResult {
            outcome: outcome.to_string(),
            project: "chromium".to_string(),
            title_path: title_path.iter().map(|part| part.to_string()).collect(),
            file: "e2e/tests/offline/home.spec.mjs".to_string(),
            line: 42,
        }
    }

    #[test]
    fn only_flaky_tests_are_listed_with_their_describe_title() {
        let results = vec![
            result("expected", &["", "chromium", "home.spec.mjs", "loads"]),
            result(
                "flaky",
                &["", "chromium", "home.spec.mjs", "home", "loads shelves"],
            ),
            result("unexpected", &["", "chromium", "home.spec.mjs", "fails"]),
        ];
        assert_eq!(
            flaky_tests(&results),
            vec![FlakyTest {
                project: "chromium".to_string(),
                title: "home › loads shelves".to_string(),
                file: "e2e/tests/offline/home.spec.mjs".to_string(),
                line: 42,
            }]
        );
    }

    #[test]
    fn a_short_title_path_leaves_an_empty_title() {
        let results = vec![result("flaky", &["", "chromium"])];
        assert_eq!(flaky_tests(&results)[0].title, "");
    }

    #[test]
    fn no_output_path_or_no_flaky_tests_writes_nothing() {
        let flaky = flaky_tests(&[result("flaky", &["", "p", "f", "t"])]);
        assert!(!should_write_report(None, &flaky));
        assert!(!should_write_report(Some(""), &flaky));
        assert!(!should_write_report(Some("flaky.json"), &[]));
        assert!(should_write_report(Some("flaky.json"), &flaky));
    }

    #[test]
    fn report_json_matches_json_stringify() {
        let flaky = vec![FlakyTest {
            project: "chromium".to_string(),
            title: "say \"hi\" \\ done\nnext".to_string(),
            file: "e2e/a.spec.mjs".to_string(),
            line: 7,
        }];
        assert_eq!(
            report_json(&flaky),
            r#"[{"project":"chromium","title":"say \"hi\" \\ done\nnext","file":"e2e/a.spec.mjs","line":7}]"#
        );
        assert_eq!(report_json(&[]), "[]");
    }

    #[test]
    fn annotations_only_on_github_actions() {
        let flaky = flaky_tests(&[result("flaky", &["", "chromium", "f", "loads"])]);
        assert!(annotation_lines(&flaky, false).is_empty());
        assert_eq!(
            annotation_lines(&flaky, true),
            vec![
                "::warning file=e2e/tests/offline/home.spec.mjs,line=42,title=Flaky test::[chromium] loads passed only on retry"
                    .to_string()
            ]
        );
        assert!(!prints_to_stdio());
    }
}
