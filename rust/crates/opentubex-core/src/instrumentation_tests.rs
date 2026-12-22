//! Port of `_scripts/android/instrumentationTests.mjs`.
//!
//! The script runs one shard of the Android instrumentation tests and
//! reruns failed tests once, like Playwright's retry for the E2E tests;
//! tests that pass only on the retry are written to
//! `ANDROID_FLAKY_REPORT` for the flaky-test issue. Spawning Gradle and
//! adb, copying result directories, and writing the report stay with
//! the caller; this module keeps the argument building, the JUnit
//! report parsing, the retry selection, and the exit decisions. There
//! is no JS unit test for this module; the tests below come from the
//! source branches.

/// Where Gradle writes the connected-test JUnit reports.
pub const RESULTS: &str = "android/app/build/outputs/androidTest-results/connected/debug";
/// The HTML report directory.
pub const REPORT: &str = "android/app/build/reports/androidTests/connected";
/// Inside the uploaded results, so the first attempt's failures stay
/// visible.
pub const FIRST_ATTEMPT: &str =
    "android/app/build/outputs/androidTest-results/connected/first-attempt";
/// Where the instrumentation test sources live.
pub const SOURCES: &str = "android/app/src/androidTest/java";

/// A hung test fails after ten minutes instead of using up the shard.
pub const TIMEOUT_MSEC: u32 = 600_000;
/// The failure-diagnostics listener class.
pub const LISTENER: &str = "org.opentubex.app.FailureDiagnostics";

/// One `-Pandroid.testInstrumentationRunnerArguments.<name>=<value>`.
pub fn runner_argument(name: &str, value: &str) -> String {
    format!("-Pandroid.testInstrumentationRunnerArguments.{name}={value}")
}

/// The full Gradle command. Extra arguments come before the run's own,
/// because Gradle keeps the last value of a property, so the retry's
/// test filter wins.
pub fn gradle_args(extra_args: &[String], args: &[String]) -> Vec<String> {
    let mut command = vec![
        "./android/gradlew".to_string(),
        "--project-dir".to_string(),
        "android".to_string(),
        ":app:connectedDebugAndroidTest".to_string(),
        "-PtestAbi=x86_64".to_string(),
        runner_argument("timeout_msec", &TIMEOUT_MSEC.to_string()),
        runner_argument("listener", LISTENER),
    ];
    command.extend(extra_args.iter().cloned());
    command.extend(args.iter().cloned());
    command
}

/// Whether a results-directory entry is a JUnit report file.
pub fn is_report_file(name: &str) -> bool {
    name.starts_with("TEST-") && name.ends_with(".xml")
}

/// One test case from a JUnit report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    pub class_name: String,
    pub name: String,
    pub failed: bool,
    pub skipped: bool,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// An XML attribute value from a tag's attribute text: the JavaScript
/// `(?:^|\s)<name>="([^"]*)"`, or empty when absent.
pub fn attribute(attributes: &str, name: &str) -> String {
    let mut search_from = 0;
    while let Some(found) = attributes[search_from..].find(name) {
        let index = search_from + found;
        let boundary = index == 0 || (attributes.as_bytes()[index - 1] as char).is_whitespace();
        if boundary && attributes[index + name.len()..].starts_with("=\"") {
            let value_start = index + name.len() + 2;
            if let Some(close) = attributes[value_start..].find('"') {
                return attributes[value_start..value_start + close].to_string();
            }
            return String::new();
        }
        search_from = index + name.len();
    }
    String::new()
}

/// Whether a tag with this name opens in the body: `<name\b`.
fn opens_tag(body: &str, name: &str) -> bool {
    let needle = format!("<{name}");
    let mut search_from = 0;
    while let Some(found) = body[search_from..].find(&needle) {
        let index = search_from + found + needle.len();
        match body.as_bytes().get(index) {
            Some(byte) if is_word(*byte) => search_from = index,
            _ => return true,
        }
    }
    false
}

/// AGP reports a test that skips on an assumption as a failure; this is
/// that report shape.
fn assumption_skipped(body: &str) -> bool {
    let mut search_from = 0;
    while let Some(found) = body[search_from..].find("<failure") {
        let index = search_from + found;
        if body
            .as_bytes()
            .get(index + 8)
            .is_some_and(|byte| is_word(*byte))
        {
            search_from = index + 8;
            continue;
        }
        if let Some(tag_end) = body[index..].find('>') {
            let rest = body[index + tag_end + 1..].trim_start();
            if rest.starts_with("org.junit.AssumptionViolatedException")
                || rest.starts_with("org.junit.internal.AssumptionViolatedException")
            {
                return true;
            }
        }
        search_from = index + 8;
    }
    false
}

/// The test cases of one JUnit report:
/// `<testcase .../>` and `<testcase ...>...</testcase>` elements.
pub fn parse_test_cases(xml: &str) -> Vec<TestCase> {
    let mut cases = Vec::new();
    let mut search_from = 0;
    while let Some(found) = xml[search_from..].find("<testcase") {
        let tag_start = search_from + found;
        let after_name = tag_start + 9;
        if xml
            .as_bytes()
            .get(after_name)
            .is_some_and(|byte| is_word(*byte))
        {
            search_from = after_name;
            continue;
        }
        let Some(tag_end) = xml[after_name..].find('>') else {
            break;
        };
        let tag_end = after_name + tag_end;
        let mut attributes = &xml[after_name..tag_end];
        let (body, next) = if let Some(stripped) = attributes.strip_suffix('/') {
            attributes = stripped;
            ("", tag_end + 1)
        } else {
            match xml[tag_end + 1..].find("</testcase>") {
                Some(close) => (
                    &xml[tag_end + 1..tag_end + 1 + close],
                    tag_end + 1 + close + 11,
                ),
                None => break,
            }
        };
        let assumption = assumption_skipped(body);
        cases.push(TestCase {
            class_name: attribute(attributes, "classname"),
            name: attribute(attributes, "name"),
            failed: !assumption && (opens_tag(body, "failure") || opens_tag(body, "error")),
            skipped: assumption || opens_tag(body, "skipped"),
        });
        search_from = next;
    }
    cases
}

/// The test method name: parameterized tests append `[index]`.
pub fn method_name(name: &str) -> &str {
    match name.find('[') {
        Some(index) => &name[..index],
        None => name,
    }
}

/// Whether a source line declares the method:
/// `\b(?:void|fun)\s+<method>\s*\(` with the method matched literally.
fn declares_method(line: &str, method: &str) -> bool {
    for keyword in ["void", "fun"] {
        let mut search_from = 0;
        while let Some(found) = line[search_from..].find(keyword) {
            let index = search_from + found;
            let boundary = index == 0 || !is_word(line.as_bytes()[index - 1]);
            let rest = &line[index + keyword.len()..];
            if boundary && rest.starts_with(char::is_whitespace) {
                if let Some(after) = rest.trim_start().strip_prefix(method) {
                    if after.trim_start().starts_with('(') {
                        return true;
                    }
                }
            }
            search_from = index + keyword.len();
        }
    }
    false
}

/// Finds the test method's source file and line. `read_source` returns
/// the file text for a path, or `None` when it does not exist; the Java
/// source is tried before the Kotlin one, and the fallback is the Java
/// path at line 1.
pub fn location(test: &TestCase, read_source: &dyn Fn(&str) -> Option<String>) -> (String, usize) {
    let class_path = test.class_name.replace('.', "/");
    for extension in ["java", "kt"] {
        let file = format!("{SOURCES}/{class_path}.{extension}");
        if let Some(text) = read_source(&file) {
            let method = method_name(&test.name);
            let line = text
                .lines()
                .position(|line| declares_method(line, method))
                .map_or(1, |index| index + 1);
            return (file, line);
        }
    }
    (format!("{SOURCES}/{class_path}.java"), 1)
}

/// The retry filter argument value. Gradle runs only the first test of a
/// comma-separated `class` filter, so the tests are selected with a
/// regex; the device shell receives the arguments unquoted, and Java
/// names contain no single quotes.
pub fn retry_pattern(ids: &[String]) -> String {
    let escaped: Vec<String> = ids
        .iter()
        .map(|id| {
            let mut out = String::new();
            for ch in id.chars() {
                if ".*+?^${}()|[\\]".contains(ch) {
                    out.push('\\');
                }
                out.push(ch);
            }
            out
        })
        .collect();
    format!("'^({})$'", escaped.join("|"))
}

/// The `class#name` identifier of a test.
pub fn test_id(test: &TestCase) -> String {
    format!("{}#{}", test.class_name, test.name)
}

/// The failed tests that passed on the retry. A retry that skips on an
/// assumption does not show that the test passes.
pub fn passed_on_retry<'a>(failed: &'a [TestCase], retried: &[TestCase]) -> Vec<&'a TestCase> {
    failed
        .iter()
        .filter(|test| {
            retried.iter().any(|retry| {
                retry.class_name == test.class_name
                    && retry.name == test.name
                    && !retry.failed
                    && !retry.skipped
            })
        })
        .collect()
}

/// One flaky test in the report, in the JavaScript object's key order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlakyTest {
    pub project: String,
    pub title: String,
    pub file: String,
    pub line: usize,
}

/// The report entry for a test that passed only on retry.
pub fn flaky_entry(test: &TestCase, read_source: &dyn Fn(&str) -> Option<String>) -> FlakyTest {
    let (file, line) = location(test, read_source);
    let class = test.class_name.rsplit('.').next().unwrap_or("");
    FlakyTest {
        project: "instrumentation".to_string(),
        title: format!("{class} › {}", test.name),
        file,
        line,
    }
}

/// The GitHub Actions warning annotation for one flaky test.
pub fn warning_line(flaky: &FlakyTest) -> String {
    format!(
        "::warning file={},line={},title=Flaky test::{} passed only on retry",
        flaky.file, flaky.line, flaky.title
    )
}

/// Exit code after a successful first run. Gradle can report success
/// after the emulator has crashed and skipped the remaining tests, or
/// after test discovery crashed before any test ran, so the emulator
/// must still run and the shard must report tests.
pub fn first_attempt_exit(emulator_running: bool, reported_tests: usize) -> i32 {
    if emulator_running && reported_tests > 0 {
        0
    } else {
        1
    }
}

/// Whether the retry happens at all: without failed tests, the build,
/// the installation, or the emulator failed, and a rerun of the job
/// handles those.
pub fn should_retry(failed: usize, emulator_running: bool) -> bool {
    failed > 0 && emulator_running
}

/// Exit code after the retry: it must pass, the emulator must still
/// run, and every failed test must have passed on the retry.
pub fn retry_exit(
    retry_passed: bool,
    emulator_running: bool,
    passed_on_retry: usize,
    failed: usize,
) -> i32 {
    if retry_passed && emulator_running && passed_on_retry == failed {
        0
    } else {
        1
    }
}

/// Whether `ip route show table all` output has the guest's wlan0
/// default route: `/default via .* dev wlan0 table/` on one line.
pub fn has_wlan0_default_route(route_output: &str) -> bool {
    route_output.lines().any(|line| {
        line.find("default via ")
            .is_some_and(|start| line[start..].contains(" dev wlan0 table"))
    })
}

/// The Wi-Fi state dumps saved before reconnecting the emulator.
pub const WIFI_DIAGNOSTIC_FILES: [(&str, &[&str]); 4] = [
    ("wifi.txt", &["dumpsys", "wifi"]),
    ("connectivity.txt", &["dumpsys", "connectivity"]),
    ("addresses.txt", &["ip", "address"]),
    ("routes.txt", &["ip", "route", "show", "table", "all"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn case(class_name: &str, name: &str, failed: bool, skipped: bool) -> TestCase {
        TestCase {
            class_name: class_name.to_string(),
            name: name.to_string(),
            failed,
            skipped,
        }
    }

    #[test]
    fn builds_the_gradle_command() {
        let args = gradle_args(
            &["-Pextra=1".to_string()],
            &[runner_argument("shardIndex", "0")],
        );
        assert_eq!(args[0], "./android/gradlew");
        assert!(args.contains(
            &"-Pandroid.testInstrumentationRunnerArguments.timeout_msec=600000".to_string()
        ));
        assert!(args.contains(&"-Pandroid.testInstrumentationRunnerArguments.listener=org.opentubex.app.FailureDiagnostics".to_string()));
        // Extra arguments precede the run's own.
        let extra = args.iter().position(|arg| arg == "-Pextra=1").unwrap();
        let shard = args
            .iter()
            .position(|arg| arg.ends_with("shardIndex=0"))
            .unwrap();
        assert!(extra < shard);
        assert!(is_report_file("TEST-com.example.Foo.xml"));
        assert!(!is_report_file("Foo.xml"));
        assert!(!is_report_file("TEST-Foo.txt"));
    }

    #[test]
    fn parses_junit_reports() {
        let xml = r#"<testsuite>
<testcase classname="com.example.Foo" name="passes" time="0.1"/>
<testcase classname="com.example.Foo" name="fails"><failure message="boom">trace</failure></testcase>
<testcase classname="com.example.Bar" name="errors"><error/></testcase>
<testcase classname="com.example.Bar" name="skips"><skipped/></testcase>
<testcase classname="com.example.Bar" name="assumes"><failure> org.junit.internal.AssumptionViolatedException: no</failure></testcase>
</testsuite>"#;
        let cases = parse_test_cases(xml);
        assert_eq!(cases.len(), 5);
        assert_eq!(cases[0], case("com.example.Foo", "passes", false, false));
        assert_eq!(cases[1], case("com.example.Foo", "fails", true, false));
        assert_eq!(cases[2], case("com.example.Bar", "errors", true, false));
        assert_eq!(cases[3], case("com.example.Bar", "skips", false, true));
        // An assumption skip is reported as a failure by AGP but counts
        // as skipped, not failed.
        assert_eq!(cases[4], case("com.example.Bar", "assumes", false, true));
        assert_eq!(attribute(" classname=\"a.B\" name=\"x\"", "name"), "x");
        assert_eq!(attribute(" classname=\"a.B\"", "name"), "");
    }

    #[test]
    fn locates_the_test_method() {
        let test = case("com.example.FooTest", "testThing[2]", true, false);
        let read = |path: &str| match path {
            "android/app/src/androidTest/java/com/example/FooTest.kt" => {
                Some("class FooTest {\n  fun testThing() {}\n}\n".to_string())
            }
            _ => None,
        };
        assert_eq!(
            location(&test, &read),
            (
                "android/app/src/androidTest/java/com/example/FooTest.kt".to_string(),
                2
            )
        );
        let missing = |_: &str| None;
        assert_eq!(
            location(&test, &missing),
            (
                "android/app/src/androidTest/java/com/example/FooTest.java".to_string(),
                1
            )
        );
        assert_eq!(method_name("testThing[2]"), "testThing");
    }

    #[test]
    fn retry_selection_and_pattern() {
        let failed = vec![
            case("com.example.Foo", "a+b", true, false),
            case("com.example.Bar", "b", true, false),
        ];
        let ids: Vec<String> = failed.iter().map(test_id).collect();
        assert_eq!(
            retry_pattern(&ids),
            "'^(com\\.example\\.Foo#a\\+b|com\\.example\\.Bar#b)$'"
        );
        let retried = vec![
            case("com.example.Foo", "a+b", false, false),
            case("com.example.Bar", "b", false, true),
        ];
        let passed = passed_on_retry(&failed, &retried);
        assert_eq!(passed.len(), 1);
        assert_eq!(passed[0].name, "a+b");
        let entry = flaky_entry(passed[0], &|_| None);
        assert_eq!(entry.project, "instrumentation");
        assert_eq!(entry.title, "Foo › a+b");
        assert_eq!(
            warning_line(&entry),
            "::warning file=android/app/src/androidTest/java/com/example/Foo.java,line=1,title=Flaky test::Foo › a+b passed only on retry"
        );
    }

    #[test]
    fn exit_decisions_match_the_script() {
        assert_eq!(first_attempt_exit(true, 3), 0);
        assert_eq!(first_attempt_exit(true, 0), 1);
        assert_eq!(first_attempt_exit(false, 3), 1);
        assert!(should_retry(1, true));
        assert!(!should_retry(0, true));
        assert!(!should_retry(1, false));
        assert_eq!(retry_exit(true, true, 2, 2), 0);
        assert_eq!(retry_exit(true, true, 1, 2), 1);
        assert_eq!(retry_exit(false, true, 2, 2), 1);
        assert_eq!(retry_exit(true, false, 2, 2), 1);
    }

    #[test]
    fn wifi_route_check() {
        assert!(has_wlan0_default_route(
            "default via 10.0.2.2 dev wlan0 table 1024 proto dhcp\n"
        ));
        assert!(!has_wlan0_default_route(
            "default via 10.0.2.2 dev eth0 table 1024\n"
        ));
        assert!(!has_wlan0_default_route(""));
    }
}
