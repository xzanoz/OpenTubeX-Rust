//! Port of `src/renderer/helpers/sync-auto-sync-notice.js` (with the
//! `dismissNotice` half of `oneTimeNotice.js`).
//! Tests mirror `tests/unit/sync-auto-sync-notice.test.mjs`.
//! The caller owns local storage and passes `None` when it is unavailable;
//! storage errors are swallowed, as in JS. Showing the notice once across
//! windows (`showAutoSyncNoticeOnce`) stays with the caller's lock.

use std::collections::HashMap;

pub const STORAGE_KEY: &str = "opentubex.sync-auto-sync-notice";

pub struct SyncSettings {
    pub sync_server_enabled: bool,
    pub sync_server_token: Option<String>,
    pub sync_server_auto_sync: bool,
    pub sync_server_resume_auto_sync: bool,
}

/// The slice of Web Storage the notice needs; `Err` is a throwing access.
#[allow(clippy::result_unit_err)]
pub trait NoticeStorage {
    fn get_item(&mut self, key: &str) -> Result<Option<String>, ()>;
    fn set_item(&mut self, key: &str, value: &str) -> Result<(), ()>;
}

impl NoticeStorage for HashMap<String, String> {
    fn get_item(&mut self, key: &str) -> Result<Option<String>, ()> {
        Ok(self.get(key).cloned())
    }

    fn set_item(&mut self, key: &str, value: &str) -> Result<(), ()> {
        self.insert(key.to_string(), value.to_string());
        Ok(())
    }
}

/// Evaluate eligibility only on the first launch containing this notice. A
/// new installation must not become eligible once it saves its first app
/// version.
pub fn should_show_auto_sync_notice(
    last_used_version: Option<&str>,
    settings: &SyncSettings,
    storage: Option<&mut dyn NoticeStorage>,
) -> bool {
    let Some(storage) = storage else {
        return false;
    };
    let Ok(state) = storage.get_item(STORAGE_KEY) else {
        return false;
    };
    if state.as_deref() == Some("done") {
        return false;
    }
    let eligible = last_used_version.is_some_and(|version| !version.is_empty())
        && settings.sync_server_enabled
        && settings
            .sync_server_token
            .as_deref()
            .is_some_and(|token| !token.is_empty())
        && !settings.sync_server_auto_sync
        && !settings.sync_server_resume_auto_sync;
    if !eligible {
        let _ = storage.set_item(STORAGE_KEY, "done");
        return false;
    }
    storage.set_item(STORAGE_KEY, "pending").is_ok()
}

/// Marks the notice as handled on this device.
pub fn dismiss_auto_sync_notice(storage: Option<&mut dyn NoticeStorage>) {
    if let Some(storage) = storage {
        let _ = storage.set_item(STORAGE_KEY, "done");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SyncSettings {
        SyncSettings {
            sync_server_enabled: true,
            sync_server_token: Some("test-token".to_string()),
            sync_server_auto_sync: false,
            sync_server_resume_auto_sync: false,
        }
    }

    #[test]
    fn an_existing_client_keeps_the_notice_across_launches_until_dismissed() {
        let mut storage = HashMap::new();
        assert!(should_show_auto_sync_notice(
            Some("0.34.0"),
            &settings(),
            Some(&mut storage)
        ));
        assert!(should_show_auto_sync_notice(
            Some("0.34.0"),
            &settings(),
            Some(&mut storage)
        ));
        dismiss_auto_sync_notice(Some(&mut storage));
        assert!(!should_show_auto_sync_notice(
            Some("0.35.0"),
            &settings(),
            Some(&mut storage)
        ));
    }

    #[test]
    fn unavailable_local_storage_does_not_interrupt_startup_or_dismissal() {
        assert!(!should_show_auto_sync_notice(
            Some("0.34.0"),
            &settings(),
            None
        ));
        dismiss_auto_sync_notice(None);
    }
}
