//! The pure console-formatting and bookkeeping decisions of
//! `src/tvos/runtime/prelude.js` (`format`, `logger`, and the
//! `console` object it installs): how values are rendered for the
//! native log, which level each console method logs at, and the
//! counter/timer state.
//!
//! Caller boundary: installing globals, the native log sink, the
//! `TextEncoder`/`Event`/`AbortController`/timer implementations,
//! JSON serialization, and `Date.now()` stay with the caller, which
//! supplies serialized values and timestamps. There is no
//! JavaScript unit test for this file, so the tests below follow
//! its code. Preserved quirks: `trace` logs at `debug` and
//! `group`/`table`/`dir` at `log`, `groupEnd` does nothing, a
//! repeated error in a cause chain renders as `[Circular cause]`,
//! `timeEnd` for a label never started reports `0 ms`, and an
//! assertion with no values keeps its trailing space.

use std::collections::HashMap;

/// The globals the prelude assigns, in source order. `console` and
/// the `SharedArrayBuffer` stub are installed separately.
pub const INSTALLED_GLOBALS: [&str; 15] = [
    "console",
    "TextEncoder",
    "TextDecoder",
    "atob",
    "btoa",
    "DOMException",
    "Event",
    "CustomEvent",
    "EventTarget",
    "AbortController",
    "AbortSignal",
    "reportError",
    "setTimeout",
    "setInterval",
    "clearTimeout",
];

/// The remaining timer globals, assigned after the list above.
pub const INSTALLED_TIMER_GLOBALS: [&str; 2] = ["clearInterval", "queueMicrotask"];

/// JSContext has no `SharedArrayBuffer`; the stub libraries check
/// values against reports an empty, non-growable buffer.
pub const SHARED_ARRAY_BUFFER_BYTE_LENGTH: usize = 0;
/// The stub is never growable.
pub const SHARED_ARRAY_BUFFER_GROWABLE: bool = false;
/// The stub's maximum byte length is also zero.
pub const SHARED_ARRAY_BUFFER_MAX_BYTE_LENGTH: usize = 0;

/// One error in a `cause` chain. `id` stands in for object identity,
/// which is how the source detects a looping chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleError {
    /// Identity of the error object.
    pub id: u64,
    /// `error.name`.
    pub name: String,
    /// `error.message`.
    pub message: String,
    /// `error.stack`, when present and non-empty in the source.
    pub stack: Option<String>,
}

/// A value passed to a console method, pre-classified by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleValue {
    /// A string, logged as itself.
    Text(String),
    /// An error and its `cause` chain, outermost first.
    Error(Vec<ConsoleError>),
    /// Anything else: its JSON serialization (`None` when
    /// `JSON.stringify` returns `undefined`) and its `String(value)`
    /// fallback, which the source uses when stringifying yields
    /// `undefined` or throws.
    Other {
        /// `JSON.stringify(value)` with the BigInt replacer applied.
        json: Option<String>,
        /// `String(value)`.
        string: String,
    },
}

/// The source's `format`: strings pass through, errors render as
/// `name: message` plus stack and `Caused by:` chain, and other
/// values render as JSON with a `String(value)` fallback.
pub fn format_value(value: &ConsoleValue) -> String {
    match value {
        ConsoleValue::Text(text) => text.clone(),
        ConsoleValue::Error(chain) => format_error_chain(chain, &mut Vec::new()),
        ConsoleValue::Other { json, string } => json.clone().unwrap_or_else(|| string.clone()),
    }
}

fn format_error_chain(chain: &[ConsoleError], seen: &mut Vec<u64>) -> String {
    let Some((error, rest)) = chain.split_first() else {
        return String::new();
    };
    if seen.contains(&error.id) {
        return "[Circular cause]".to_owned();
    }
    seen.push(error.id);
    let mut rendered = format!("{}: {}", error.name, error.message);
    if let Some(stack) = &error.stack {
        if !stack.is_empty() {
            rendered.push('\n');
            rendered.push_str(stack);
        }
    }
    if !rest.is_empty() {
        rendered.push_str("\nCaused by: ");
        rendered.push_str(&format_error_chain(rest, seen));
    }
    rendered
}

/// The JSON replacer's rendering of a BigInt: the digits with an
/// `n` suffix, as a JSON string.
pub fn format_bigint_json(value: i128) -> String {
    format!("\"{value}n\"")
}

/// A console method the prelude installs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleMethod {
    /// `console.log`
    Log,
    /// `console.info`
    Info,
    /// `console.debug`
    Debug,
    /// `console.warn`
    Warn,
    /// `console.error`
    Error,
    /// `console.trace`
    Trace,
    /// `console.group`
    Group,
    /// `console.groupCollapsed`
    GroupCollapsed,
    /// `console.groupEnd`
    GroupEnd,
    /// `console.table`
    Table,
    /// `console.dir`
    Dir,
    /// `console.assert`
    Assert,
    /// `console.count`
    Count,
    /// `console.time`
    Time,
    /// `console.timeEnd`
    TimeEnd,
}

/// The native log level a plain logging method forwards to, or
/// `None` for the methods with their own behavior (`groupEnd`
/// does nothing at all).
pub fn console_level(method: ConsoleMethod) -> Option<&'static str> {
    match method {
        ConsoleMethod::Log
        | ConsoleMethod::Group
        | ConsoleMethod::GroupCollapsed
        | ConsoleMethod::Table
        | ConsoleMethod::Dir => Some("log"),
        ConsoleMethod::Info => Some("info"),
        ConsoleMethod::Debug | ConsoleMethod::Trace => Some("debug"),
        ConsoleMethod::Warn => Some("warn"),
        ConsoleMethod::Error => Some("error"),
        ConsoleMethod::GroupEnd
        | ConsoleMethod::Assert
        | ConsoleMethod::Count
        | ConsoleMethod::Time
        | ConsoleMethod::TimeEnd => None,
    }
}

/// Joins formatted values the way `logger` does before handing the
/// line to the native log.
pub fn format_log_line(values: &[ConsoleValue]) -> String {
    values
        .iter()
        .map(format_value)
        .collect::<Vec<_>>()
        .join(" ")
}

/// `console.assert`: a truthy condition logs nothing; a falsy one
/// logs `Assertion failed: ` plus the formatted values at `error`.
pub fn assert_message(condition: bool, values: &[ConsoleValue]) -> Option<String> {
    if condition {
        None
    } else {
        Some(format!("Assertion failed: {}", format_log_line(values)))
    }
}

/// The `console.count` / `console.time` state.
#[derive(Clone, Debug, Default)]
pub struct ConsoleState {
    counters: HashMap<String, u64>,
    timings: HashMap<String, i64>,
}

impl ConsoleState {
    /// An empty console state.
    pub fn new() -> Self {
        Self::default()
    }

    /// `console.count(label)`: bumps the counter (labels default to
    /// `"default"`) and returns the line logged at `log` level.
    pub fn count(&mut self, label: Option<&str>) -> String {
        let label = label.unwrap_or("default");
        let count = self.counters.entry(label.to_owned()).or_insert(0);
        *count += 1;
        format!("{label}: {count}")
    }

    /// `console.time(label)`: records the start the caller read
    /// from `Date.now()`, replacing any previous one.
    pub fn time(&mut self, label: Option<&str>, now_ms: i64) {
        self.timings
            .insert(label.unwrap_or("default").to_owned(), now_ms);
    }

    /// `console.timeEnd(label)`: returns the line logged at `log`
    /// level and forgets the start. A label never started measures
    /// from now, so it reports `0 ms`.
    pub fn time_end(&mut self, label: Option<&str>, now_ms: i64) -> String {
        let label = label.unwrap_or("default");
        let started = self.timings.remove(label).unwrap_or(now_ms);
        format!("{label}: {} ms", now_ms - started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(id: u64, name: &str, message: &str) -> ConsoleError {
        ConsoleError {
            id,
            name: name.to_owned(),
            message: message.to_owned(),
            stack: None,
        }
    }

    #[test]
    fn strings_and_json_pass_through_with_string_fallback() {
        assert_eq!(format_value(&ConsoleValue::Text("hi".to_owned())), "hi");
        assert_eq!(
            format_value(&ConsoleValue::Other {
                json: Some("{\"a\":1}".to_owned()),
                string: "[object Object]".to_owned(),
            }),
            "{\"a\":1}"
        );
        assert_eq!(
            format_value(&ConsoleValue::Other {
                json: None,
                string: "undefined".to_owned(),
            }),
            "undefined"
        );
        assert_eq!(format_bigint_json(-42), "\"-42n\"");
    }

    #[test]
    fn error_chain_renders_stack_causes_and_cycles() {
        let mut outer = error(1, "TypeError", "boom");
        outer.stack = Some("at f".to_owned());
        let chain = vec![
            outer,
            error(2, "Error", "root"),
            error(1, "TypeError", "boom"),
        ];
        assert_eq!(
            format_value(&ConsoleValue::Error(chain)),
            "TypeError: boom\nat f\nCaused by: Error: root\nCaused by: [Circular cause]"
        );
    }

    #[test]
    fn levels_collapse_trace_and_grouping_methods() {
        assert_eq!(console_level(ConsoleMethod::Trace), Some("debug"));
        assert_eq!(console_level(ConsoleMethod::GroupCollapsed), Some("log"));
        assert_eq!(console_level(ConsoleMethod::Table), Some("log"));
        assert_eq!(console_level(ConsoleMethod::Warn), Some("warn"));
        assert_eq!(console_level(ConsoleMethod::GroupEnd), None);
        assert_eq!(console_level(ConsoleMethod::Count), None);
    }

    #[test]
    fn assert_only_logs_when_falsy() {
        assert_eq!(assert_message(true, &[]), None);
        assert_eq!(
            assert_message(false, &[ConsoleValue::Text("nope".to_owned())]),
            Some("Assertion failed: nope".to_owned())
        );
        assert_eq!(
            assert_message(false, &[]),
            Some("Assertion failed: ".to_owned())
        );
    }

    #[test]
    fn counters_default_and_increment_per_label() {
        let mut state = ConsoleState::new();
        assert_eq!(state.count(None), "default: 1");
        assert_eq!(state.count(None), "default: 2");
        assert_eq!(state.count(Some("hits")), "hits: 1");
        assert_eq!(state.count(Some("hits")), "hits: 2");
    }

    #[test]
    fn timers_measure_and_forget_and_default_to_zero() {
        let mut state = ConsoleState::new();
        state.time(Some("load"), 1_000);
        assert_eq!(state.time_end(Some("load"), 1_250), "load: 250 ms");
        assert_eq!(state.time_end(Some("load"), 2_000), "load: 0 ms");
        assert_eq!(state.time_end(None, 5), "default: 0 ms");
    }
}
