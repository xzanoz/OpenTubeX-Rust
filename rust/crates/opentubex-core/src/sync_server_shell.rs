//! Port of the pure decisions in
//! `src/renderer/store/modules/sync-server-shell.js`, the lightweight
//! Vuex shell that keeps the sync client, encryption, and recovery
//! phrase code out of the initial bundle until sync is used.
//!
//! Caller boundary: the dynamic import of the full module, the Vuex
//! store, and the loaded module's getters and actions stay with the
//! caller. This module holds the account key, the cleared-activity
//! filter, the configured check, which actions skip while
//! unconfigured, the action list, and the initial state defaults.
//! Preserved quirk: every `.` in the JSON account key is escaped as
//! `\u002e`, so the key can sit inside a dotted settings path.

/// One activity entry, reduced to the id the filter reads. The id is
/// `<cutoff-comparable prefix>:<rest>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityEntry<'a> {
    pub id: &'a str,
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
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The key under which the cleared-through cutoff for one account is
/// stored: the JSON array of URL, username, and device id, with every
/// dot escaped.
pub fn activity_account_key(url: &str, username: &str, device_id: &str) -> String {
    let mut json = String::from("[");
    json_string(url, &mut json);
    json.push(',');
    json_string(username, &mut json);
    json.push(',');
    json_string(device_id, &mut json);
    json.push(']');
    json.replace('.', "\\u002e")
}

/// The activity entries still shown: with a string cutoff for this
/// account, only entries whose id prefix sorts after it; without
/// one, all of them.
pub fn uncleared_activity<'a>(
    entries: &[ActivityEntry<'a>],
    cutoff: Option<&str>,
) -> Vec<ActivityEntry<'a>> {
    match cutoff {
        Some(cutoff) => entries
            .iter()
            .filter(|entry| entry.id.split(':').next().unwrap_or("") > cutoff)
            .cloned()
            .collect(),
        None => entries.to_vec(),
    }
}

/// Whether sync counts as configured: enabled and holding a token.
/// Either one alone is not enough.
pub fn is_sync_configured(enabled: bool, token: Option<&str>) -> bool {
    enabled && token.is_some_and(|token| !token.is_empty())
}

/// Actions that do nothing when sync is unconfigured and the full
/// module has not loaded yet, so startup and local edits never pull
/// the sync chunk while off.
pub const SKIP_WHEN_UNCONFIGURED: &[&str] = &[
    "initializeSyncServer",
    "startSyncServerLive",
    "stopSyncServerLive",
    "startSyncServerAutoSync",
    "restartSyncServerAutoSync",
    "stopSyncServerAutoSync",
    "scheduleSyncServer",
    "flushPendingSyncServerEdits",
    "resumeHiddenEventSyncs",
    "applySyncServerDataScope",
];

/// Every action the shell forwards to the full module, in the
/// shell's own order.
pub const ACTION_NAMES: &[&str] = &[
    "stopSyncServerLive",
    "startSyncServerLive",
    "applySyncServerToken",
    "clearSyncServerActivity",
    "refreshSyncServerEvents",
    "sendSyncServerVideo",
    "openSyncServerSession",
    "deleteSyncServerSession",
    "deleteSyncServerDeviceSessions",
    "deleteSyncServerSessions",
    "replaceSyncWatchStatsDevice",
    "completeSyncServerPairing",
    "authenticateSyncServer",
    "loginSyncServerWithOidc",
    "receiveSyncServerOidcCallback",
    "cancelSyncServerOidc",
    "expireSyncServerSession",
    "forgetRestoredSyncServerDevice",
    "disconnectSyncServer",
    "deleteSyncServerAccount",
    "deleteSyncServerOidcAccount",
    "syncWithSyncServer",
    "resolveSyncServerDeletion",
    "dismissSyncServerDeletion",
    "applySyncServerDataScope",
    "syncSyncServerInBackground",
    "initializeSyncServer",
    "startSyncServerAutoSync",
    "refreshSyncServerDevices",
    "replaceSyncServerToken",
    "restartSyncServerAutoSync",
    "stopSyncServerAutoSync",
    "scheduleSyncServer",
    "flushPendingSyncServerEdits",
    "resumeHiddenEventSyncs",
    "setSyncServerAutoSync",
    "applySyncServerEnabled",
    "setSyncServerEnabled",
];

/// Whether dispatching `name` is a no-op right now: only while the
/// full module is unloaded, the action is a skip-listed one, and
/// sync is unconfigured. Once loaded, even skip-listed actions run.
pub fn action_skips(name: &str, module_loaded: bool, configured: bool) -> bool {
    !module_loaded && !configured && SKIP_WHEN_UNCONFIGURED.contains(&name)
}

/// Which error text the getter returns: empty stays empty; with the
/// full module loaded its getter decides (it may localize), without
/// it the stored text is shown as-is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorText {
    Empty,
    Stored,
    FromLoadedModule,
}

pub fn error_text(stored: &str, module_loaded: bool) -> ErrorText {
    if stored.is_empty() {
        ErrorText::Empty
    } else if module_loaded {
        ErrorText::FromLoadedModule
    } else {
        ErrorText::Stored
    }
}

/// The other devices: every known device id except this device's.
pub fn other_device_ids<'a>(device_ids: &[&'a str], own_device_id: &str) -> Vec<&'a str> {
    device_ids
        .iter()
        .copied()
        .filter(|id| *id != own_device_id)
        .collect()
}

/// The device name shown beside another device's session: the known
/// name, or empty when the device is unknown.
pub fn session_device_name(known_name: Option<&str>) -> &str {
    known_name.unwrap_or("")
}

/// The shell's initial status.
pub const INITIAL_STATUS: &str = "idle";

/// Setting a plain error clears the quiet flag; setting a quiet
/// error sets it. Returns the new quiet flag.
pub fn error_quiet_flag(quiet_mutation: bool) -> bool {
    quiet_mutation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_key_is_json_with_dots_escaped() {
        assert_eq!(
            activity_account_key("https://sync.example.com", "zan", "dev.1"),
            r#"["https://sync\u002eexample\u002ecom","zan","dev\u002e1"]"#
        );
        assert_eq!(
            activity_account_key("a\"b", "c\\d", "e\nf"),
            r#"["a\"b","c\\d","e\nf"]"#
        );
    }

    #[test]
    fn uncleared_activity_filters_by_id_prefix() {
        let entries = [
            ActivityEntry { id: "100:a" },
            ActivityEntry { id: "200:b" },
            ActivityEntry { id: "200" },
        ];
        assert_eq!(uncleared_activity(&entries, None).len(), 3);
        let kept = uncleared_activity(&entries, Some("100"));
        assert_eq!(
            kept.iter().map(|e| e.id).collect::<Vec<_>>(),
            ["200:b", "200"]
        );
        assert!(uncleared_activity(&entries, Some("999")).is_empty());
    }

    #[test]
    fn configured_needs_enabled_and_token() {
        assert!(is_sync_configured(true, Some("tok")));
        assert!(!is_sync_configured(true, Some("")));
        assert!(!is_sync_configured(true, None));
        assert!(!is_sync_configured(false, Some("tok")));
    }

    #[test]
    fn skip_list_only_applies_unloaded_and_unconfigured() {
        assert!(action_skips("scheduleSyncServer", false, false));
        assert!(!action_skips("scheduleSyncServer", true, false));
        assert!(!action_skips("scheduleSyncServer", false, true));
        assert!(!action_skips("syncWithSyncServer", false, false));
        for name in SKIP_WHEN_UNCONFIGURED {
            assert!(ACTION_NAMES.contains(name), "{name}");
        }
        assert_eq!(ACTION_NAMES.len(), 38);
    }

    #[test]
    fn error_text_and_device_helpers() {
        assert_eq!(error_text("", true), ErrorText::Empty);
        assert_eq!(error_text("boom", false), ErrorText::Stored);
        assert_eq!(error_text("boom", true), ErrorText::FromLoadedModule);
        assert_eq!(other_device_ids(&["a", "b", "c"], "b"), ["a", "c"]);
        assert_eq!(session_device_name(Some("Phone")), "Phone");
        assert_eq!(session_device_name(None), "");
        assert!(!error_quiet_flag(false));
        assert!(error_quiet_flag(true));
        assert_eq!(INITIAL_STATUS, "idle");
    }
}
