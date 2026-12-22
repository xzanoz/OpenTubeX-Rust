//! Port of `_scripts/ios/flakyTests.mjs`.
//!
//! The script reads `xcrun xcresulttool get test-results tests` output for
//! a run with `-retry-tests-on-failure` and reports the tests that failed
//! and then passed on the retry. Reading the results file and the Swift
//! sources, writing `IOS_FLAKY_REPORT`, and printing the warnings stay
//! with the caller; this module keeps the node walk, the flaky selection,
//! the title and location lookup over source text the caller supplies,
//! and the report formatting. There is no JS unit test for this module;
//! the tests below come from the source branches.

/// Directory the test method sources are searched in.
pub const SOURCES: &str = "ios/App/AppTests";

/// One node of the xcresult test tree, as the caller reads it from JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestNode {
    /// `nodeType`, such as `Test Case` or `Repetition`.
    pub node_type: String,
    pub name: String,
    /// `nodeIdentifier`, absent on some nodes.
    pub node_identifier: Option<String>,
    /// `result` of a repetition, such as `Failed` or `Passed`.
    pub result: Option<String>,
    pub children: Vec<TestNode>,
}

/// One flaky test in the report, in the JavaScript object's key order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlakyTest {
    pub project: String,
    pub title: String,
    pub file: String,
    pub line: usize,
}

/// Every `Test Case` node in the tree, in document order. Other nodes are
/// walked through their children; a test case's own children (its
/// repetitions) are not walked.
pub fn test_cases<'a>(nodes: &'a [TestNode], out: &mut Vec<&'a TestNode>) {
    for node in nodes {
        if node.node_type == "Test Case" {
            out.push(node);
        } else {
            test_cases(&node.children, out);
        }
    }
}

/// A test is flaky when some repetition failed and the last one passed.
pub fn is_flaky(test: &TestNode) -> bool {
    let runs: Vec<Option<&str>> = test
        .children
        .iter()
        .filter(|child| child.node_type == "Repetition")
        .map(|run| run.result.as_deref())
        .collect();
    runs.contains(&Some("Failed")) && runs.last() == Some(&Some("Passed"))
}

/// The report title: the identifier without a trailing `()`, with `/`
/// separators shown as `›`, or the name when there is no identifier.
pub fn flaky_title(test: &TestNode) -> String {
    match &test.node_identifier {
        Some(identifier) => identifier
            .strip_suffix("()")
            .unwrap_or(identifier)
            .replace('/', " › "),
        None => test.name.clone(),
    }
}

/// The test method name: the node name up to its argument list.
pub fn method_name(name: &str) -> &str {
    match name.find('(') {
        Some(index) => &name[..index],
        None => name,
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether a line declares `func <method>(`, the JavaScript
/// `\bfunc\s+<method>\s*\(` search with the method matched literally.
fn declares_method(line: &str, method: &str) -> bool {
    let bytes = line.as_bytes();
    let mut start = 0;
    while let Some(found) = line[start..].find("func") {
        let index = start + found;
        let boundary_before = index == 0 || !is_word(bytes[index - 1]);
        let mut rest = &line[index + 4..];
        if boundary_before && rest.starts_with(char::is_whitespace) {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(method) {
                if after.trim_start().starts_with('(') {
                    return true;
                }
            }
        }
        start = index + 4;
    }
    false
}

/// Finds the test method's source file and line. `sources` is the
/// directory listing as `(entry name, file text)` pairs; only `.swift`
/// entries are searched, in sorted name order. When nothing declares the
/// method, the fallback is `AppTests.swift` line 1.
pub fn location(name: &str, sources: &[(String, String)]) -> (String, usize) {
    let method = method_name(name);
    let mut entries: Vec<&(String, String)> = sources
        .iter()
        .filter(|(entry, _)| entry.ends_with(".swift"))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (entry, text) in entries {
        if let Some(index) = text.lines().position(|line| declares_method(line, method)) {
            return (format!("{SOURCES}/{entry}"), index + 1);
        }
    }
    (format!("{SOURCES}/AppTests.swift"), 1)
}

/// The flaky tests of one run, ready for the report.
pub fn flaky_tests(
    nodes: &[TestNode],
    project: &str,
    sources: &[(String, String)],
) -> Vec<FlakyTest> {
    let mut cases = Vec::new();
    test_cases(nodes, &mut cases);
    cases
        .into_iter()
        .filter(|test| is_flaky(test))
        .map(|test| {
            let (file, line) = location(&test.name, sources);
            FlakyTest {
                project: project.to_string(),
                title: flaky_title(test),
                file,
                line,
            }
        })
        .collect()
}

/// The GitHub Actions warning annotation for one flaky test.
pub fn warning_line(flaky: &FlakyTest, project: &str) -> String {
    format!(
        "::warning file={},line={},title=Flaky test::{} passed only on retry on {project}",
        flaky.file, flaky.line, flaky.title
    )
}

fn json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// The report file body: `JSON.stringify` of the flaky list.
pub fn report_json(flaky: &[FlakyTest]) -> String {
    let mut out = String::from("[");
    for (index, test) in flaky.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str("{\"project\":");
        json_string(&test.project, &mut out);
        out.push_str(",\"title\":");
        json_string(&test.title, &mut out);
        out.push_str(",\"file\":");
        json_string(&test.file, &mut out);
        out.push_str(&format!(",\"line\":{}}}", test.line));
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(node_type: &str, name: &str, children: Vec<TestNode>) -> TestNode {
        TestNode {
            node_type: node_type.to_string(),
            name: name.to_string(),
            children,
            ..Default::default()
        }
    }

    fn repetition(result: &str) -> TestNode {
        TestNode {
            node_type: "Repetition".to_string(),
            result: Some(result.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn walks_through_non_test_nodes_only() {
        let tree = vec![node(
            "Test Suite",
            "suite",
            vec![
                node("Test Case", "testA()", vec![repetition("Passed")]),
                node(
                    "Test Suite",
                    "inner",
                    vec![node("Test Case", "testB()", vec![])],
                ),
            ],
        )];
        let mut cases = Vec::new();
        test_cases(&tree, &mut cases);
        let names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names, ["testA()", "testB()"]);
    }

    #[test]
    fn flaky_needs_a_failure_then_a_final_pass() {
        let case = |runs: &[&str]| {
            node(
                "Test Case",
                "testA()",
                runs.iter().map(|run| repetition(run)).collect(),
            )
        };
        assert!(is_flaky(&case(&["Failed", "Passed"])));
        assert!(is_flaky(&case(&["Passed", "Failed", "Passed"])));
        assert!(!is_flaky(&case(&["Passed"])));
        assert!(!is_flaky(&case(&["Failed", "Failed"])));
        assert!(!is_flaky(&case(&["Failed", "Passed", "Failed"])));
        assert!(!is_flaky(&case(&[])));
        // Non-repetition children do not count as runs.
        let mut mixed = case(&["Failed", "Passed"]);
        mixed.children.push(node("Attachment", "log", vec![]));
        assert!(is_flaky(&mixed));
    }

    #[test]
    fn title_comes_from_the_identifier_or_the_name() {
        let mut test = node("Test Case", "testA()", vec![]);
        test.node_identifier = Some("AppTests/testA()".to_string());
        assert_eq!(flaky_title(&test), "AppTests › testA");
        test.node_identifier = Some("AppTests/testA".to_string());
        assert_eq!(flaky_title(&test), "AppTests › testA");
        test.node_identifier = None;
        assert_eq!(flaky_title(&test), "testA()");
    }

    #[test]
    fn location_searches_sorted_swift_sources() {
        let sources = vec![
            ("BTests.swift".to_string(), "func testA() {}\n".to_string()),
            (
                "ATests.swift".to_string(),
                "// header\n    func testA () {}\n".to_string(),
            ),
            ("notes.txt".to_string(), "func testA() {}\n".to_string()),
        ];
        assert_eq!(
            location("testA()", &sources),
            ("ios/App/AppTests/ATests.swift".to_string(), 2)
        );
        assert_eq!(
            location("testMissing()", &sources),
            ("ios/App/AppTests/AppTests.swift".to_string(), 1)
        );
        // A longer method name sharing the prefix does not match.
        let prefix = vec![(
            "ATests.swift".to_string(),
            "func testAlpha() {}\n".to_string(),
        )];
        assert_eq!(location("testA()", &prefix).1, 1);
        assert_eq!(method_name("testA(value: 1)"), "testA");
        assert_eq!(method_name("testA"), "testA");
    }

    #[test]
    fn report_and_warning_match_the_script() {
        let tree = vec![
            node(
                "Test Case",
                "testA()",
                vec![repetition("Failed"), repetition("Passed")],
            ),
            node("Test Case", "testB()", vec![repetition("Passed")]),
        ];
        let flaky = flaky_tests(&tree, "iPhone", &[]);
        assert_eq!(flaky.len(), 1);
        assert_eq!(
            report_json(&flaky),
            "[{\"project\":\"iPhone\",\"title\":\"testA()\",\"file\":\"ios/App/AppTests/AppTests.swift\",\"line\":1}]"
        );
        assert_eq!(
            warning_line(&flaky[0], "iPhone"),
            "::warning file=ios/App/AppTests/AppTests.swift,line=1,title=Flaky test::testA() passed only on retry on iPhone"
        );
        assert_eq!(report_json(&[]), "[]");
    }
}
