//! Port of the pure dispatch logic in `src/tvos/core.js`.
//!
//! Caller boundary: running the library/sync/YouTube methods, parsing the
//! input JSON, awaiting a data-scope switch, dispatching DOM events, and
//! installing `globalThis.OpenTubeXCore` stay with the caller. This module
//! fixes the method table, which methods wait for a scope switch, the
//! visibility state/events, and the callback payloads. A result arrives
//! already JSON-encoded (`None` for JS `null`/`undefined`); an error code
//! arrives as its JSON text, since JS allows any type there.

/// One method the native app may invoke, in the original's table order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreMethod {
    pub name: &'static str,
    /// Whether the read waits for a profile scope switch to settle first.
    pub waits_for_scope: bool,
    /// Whether it exists only when `TVOS_CORE_TESTING` is set.
    pub testing_only: bool,
}

const fn method(name: &'static str, waits_for_scope: bool) -> CoreMethod {
    CoreMethod {
        name,
        waits_for_scope,
        testing_only: false,
    }
}

const fn testing_method(name: &'static str) -> CoreMethod {
    CoreMethod {
        name,
        waits_for_scope: false,
        testing_only: true,
    }
}

pub const CORE_METHODS: &[CoreMethod] = &[
    method("start", false),
    method("visibility", false),
    method("messages", false),
    method("search", false),
    method("searchMore", false),
    method("searchSuggestions", false),
    method("channel", false),
    method("channelMore", false),
    method("playlist", false),
    method("playlistMore", false),
    method("playback", false),
    method("profiles", false),
    method("switchProfile", false),
    method("subscriptions", false),
    method("subscribe", false),
    method("unsubscribe", false),
    method("feed", true),
    method("history", true),
    method("continueWatching", true),
    method("saveProgress", false),
    method("removeFromHistory", false),
    method("playlists", true),
    method("userPlaylist", true),
    method("addToPlaylist", false),
    method("removeFromPlaylist", false),
    method("playlistsContaining", true),
    method("syncStatus", false),
    method("syncNow", false),
    method("syncDisconnect", false),
    method("startPairing", false),
    method("pairing", false),
    method("confirmPairing", false),
    method("cancelPairing", false),
    testing_method("testRegister"),
    testing_method("testApprovePairing"),
    testing_method("testCreateProfile"),
    testing_method("testHoldScopedAction"),
    testing_method("testReleaseScopedAction"),
];

/// JS truthiness of `process.env.TVOS_CORE_TESTING`: any non-empty string,
/// including `"0"` and `"false"`, enables the testing methods.
pub fn testing_enabled(env_value: Option<&str>) -> bool {
    env_value.is_some_and(|value| !value.is_empty())
}

/// `Object.hasOwn(api, method)`: inherited names such as `toString` and
/// `constructor` are not methods, and testing methods exist only when
/// testing is enabled.
pub fn lookup_method(name: &str, testing: bool) -> Option<CoreMethod> {
    CORE_METHODS
        .iter()
        .copied()
        .find(|candidate| candidate.name == name && (testing || !candidate.testing_only))
}

pub fn unknown_method_message(name: &str) -> String {
    format!("Unknown core method {name}")
}

/// The document state and events `visibility` produces, in dispatch order:
/// `visibilitychange` on the document, then `pageshow`/`pagehide` globally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibilityChange {
    pub visibility_state: &'static str,
    pub hidden: bool,
    pub document_event: &'static str,
    pub global_event: &'static str,
}

pub fn visibility_change(visible: bool) -> VisibilityChange {
    VisibilityChange {
        visibility_state: if visible { "visible" } else { "hidden" },
        hidden: !visible,
        document_event: "visibilitychange",
        global_event: if visible { "pageshow" } else { "pagehide" },
    }
}

/// The success callback payload: `JSON.stringify(result ?? null)`, where the
/// caller supplies the already-encoded result.
pub fn success_payload(result_json: Option<&str>) -> &str {
    result_json.unwrap_or("null")
}

/// The event payload `emit` forwards: `JSON.stringify(data ?? null)`.
pub fn emit_payload(data_json: Option<&str>) -> &str {
    data_json.unwrap_or("null")
}

fn escape_json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// The failure callback payload:
/// `JSON.stringify({ message: String(error?.message || error), code: error?.code })`.
///
/// `message` is `error.message` when present; an absent or empty message
/// falls back to `error_text`, the string form of the error itself, matching
/// the `||`. `code_json` is the JSON text of `error.code`; `None` models
/// `undefined`, which `JSON.stringify` omits from the object.
pub fn error_payload(message: Option<&str>, error_text: &str, code_json: Option<&str>) -> String {
    let message = match message {
        Some(message) if !message.is_empty() => message,
        _ => error_text,
    };
    let mut out = String::from("{\"message\":");
    escape_json_string(message, &mut out);
    if let Some(code) = code_json {
        out.push_str(",\"code\":");
        out.push_str(code);
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_table_order_and_scope_waits() {
        assert_eq!(CORE_METHODS.len(), 38);
        assert_eq!(CORE_METHODS[0].name, "start");
        assert_eq!(CORE_METHODS[32].name, "cancelPairing");
        let waiting: Vec<&str> = CORE_METHODS
            .iter()
            .filter(|method| method.waits_for_scope)
            .map(|method| method.name)
            .collect();
        assert_eq!(
            waiting,
            [
                "feed",
                "history",
                "continueWatching",
                "playlists",
                "userPlaylist",
                "playlistsContaining"
            ]
        );
    }

    #[test]
    fn testing_env_truthiness() {
        assert!(!testing_enabled(None));
        assert!(!testing_enabled(Some("")));
        assert!(testing_enabled(Some("0")));
        assert!(testing_enabled(Some("false")));
        assert!(testing_enabled(Some("1")));
    }

    #[test]
    fn lookup_gates_testing_methods() {
        assert!(lookup_method("search", false).is_some());
        assert!(lookup_method("testRegister", false).is_none());
        assert!(lookup_method("testRegister", true).is_some());
        assert!(lookup_method("testReleaseScopedAction", true).is_some());
    }

    #[test]
    fn lookup_rejects_inherited_and_near_names() {
        for name in [
            "toString",
            "constructor",
            "hasOwnProperty",
            "Search",
            " search",
            "",
        ] {
            assert!(lookup_method(name, true).is_none(), "{name}");
        }
        assert_eq!(
            unknown_method_message("toString"),
            "Unknown core method toString"
        );
    }

    #[test]
    fn visibility_states_and_events() {
        assert_eq!(
            visibility_change(true),
            VisibilityChange {
                visibility_state: "visible",
                hidden: false,
                document_event: "visibilitychange",
                global_event: "pageshow",
            }
        );
        assert_eq!(visibility_change(false).visibility_state, "hidden");
        assert!(visibility_change(false).hidden);
        assert_eq!(visibility_change(false).global_event, "pagehide");
    }

    #[test]
    fn nullish_payloads_become_null() {
        assert_eq!(success_payload(None), "null");
        assert_eq!(success_payload(Some("0")), "0");
        assert_eq!(success_payload(Some("false")), "false");
        assert_eq!(emit_payload(None), "null");
        assert_eq!(emit_payload(Some("\"\"")), "\"\"");
    }

    #[test]
    fn error_payload_omits_undefined_code() {
        assert_eq!(
            error_payload(Some("boom"), "Error: boom", None),
            "{\"message\":\"boom\"}"
        );
        assert_eq!(
            error_payload(Some("boom"), "Error: boom", Some("\"E_SYNC\"")),
            "{\"message\":\"boom\",\"code\":\"E_SYNC\"}"
        );
        assert_eq!(
            error_payload(Some("boom"), "Error: boom", Some("42")),
            "{\"message\":\"boom\",\"code\":42}"
        );
    }

    #[test]
    fn error_payload_falls_back_on_empty_or_absent_message() {
        assert_eq!(
            error_payload(Some(""), "plain failure", None),
            "{\"message\":\"plain failure\"}"
        );
        assert_eq!(error_payload(None, "null", None), "{\"message\":\"null\"}");
        // A whitespace message is truthy in JS and stays.
        assert_eq!(
            error_payload(Some(" "), "ignored", None),
            "{\"message\":\" \"}"
        );
    }

    #[test]
    fn error_payload_escapes_like_json_stringify() {
        assert_eq!(
            error_payload(Some("a\"b\\c\nd\te\u{1}fé"), "ignored", None),
            "{\"message\":\"a\\\"b\\\\c\\nd\\te\\u0001fé\"}"
        );
    }
}
