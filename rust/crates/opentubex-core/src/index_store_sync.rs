//! Port of the pure logic in `src/renderer/store/index.js`: the Vuex
//! module/plugin registry, the setting-name derivation from mutation and
//! action types, and the `syncOnLocalChanges` /
//! `reloadRecommendationEvidenceAfterHistoryRemoval` decisions.
//!
//! Caller boundary: the Vuex store, its modules and plugins, sync-reason
//! tables, setting syncability, profile signatures, and JSON
//! serialization of shared setting values stay with the caller; it
//! supplies those results and this module keeps the revision bookkeeping
//! and scheduling decisions. There is no direct JS unit test for this
//! module (the sync scheduling tests exercise it through a harness), so
//! the tests below come from the source branches.

/// One Vuex module as registered in `createStore`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreModule {
    pub name: &'static str,
    /// Wrapped in `withScopedActions`: these show the data of the active
    /// data scope.
    pub scoped_actions: bool,
}

/// The store's modules, in registration order.
pub const STORE_MODULES: &[StoreModule] = &[
    StoreModule {
        name: "aiSlopList",
        scoped_actions: false,
    },
    StoreModule {
        name: "downloads",
        scoped_actions: false,
    },
    StoreModule {
        name: "history",
        scoped_actions: true,
    },
    StoreModule {
        name: "recommendations",
        scoped_actions: true,
    },
    StoreModule {
        name: "invidious",
        scoped_actions: false,
    },
    StoreModule {
        name: "playlists",
        scoped_actions: true,
    },
    StoreModule {
        name: "profiles",
        scoped_actions: false,
    },
    StoreModule {
        name: "settings",
        scoped_actions: false,
    },
    StoreModule {
        name: "searchHistory",
        scoped_actions: true,
    },
    StoreModule {
        name: "subscriptionCache",
        scoped_actions: false,
    },
    StoreModule {
        name: "subscriptionGroups",
        scoped_actions: false,
    },
    StoreModule {
        name: "playlistGroups",
        scoped_actions: false,
    },
    StoreModule {
        name: "utils",
        scoped_actions: false,
    },
    StoreModule {
        name: "player",
        scoped_actions: false,
    },
    StoreModule {
        name: "tabs",
        scoped_actions: false,
    },
    StoreModule {
        name: "watchStats",
        scoped_actions: true,
    },
    StoreModule {
        name: "wellbeing",
        scoped_actions: false,
    },
    StoreModule {
        name: "watchQueue",
        scoped_actions: false,
    },
    StoreModule {
        name: "syncServer",
        scoped_actions: false,
    },
];

/// The store's plugins, in registration order.
pub const STORE_PLUGINS: &[&str] = &[
    "profileSettingsPlugin",
    "syncOnLocalChanges",
    "trackHistoryChanges",
    "confirmLocalSyncDeletions",
    "reloadRecommendationEvidenceAfterHistoryRemoval",
    "persistWatchQueue",
    "shareWellbeingAcrossWindows",
];

/// Strict mode stays off: it detects unsafe changes outside mutations,
/// but the app has so much data in the store that it causes a noticeable
/// slow-down.
pub const STORE_STRICT: bool = false;

/// The setting a `set…` mutation writes: `set` plus the setting name
/// with its first letter capitalized, derived back by lowercasing the
/// fourth character. `None` for mutations that do not start with `set`;
/// a bare `set` yields the empty name, as in the original.
pub fn setting_from_mutation(mutation_type: &str) -> Option<String> {
    let rest = mutation_type.strip_prefix("set")?;
    Some(lowercase_first(rest))
}

/// The setting an `update…` action writes, derived the same way from
/// the seventh character. Actions that do not start with `update` name
/// no setting (the original's empty string).
pub fn setting_from_action(action_type: &str) -> String {
    match action_type.strip_prefix("update") {
        Some(rest) => lowercase_first(rest),
        None => String::new(),
    }
}

fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Saves during playback change the history, but sync on their own
/// schedule: their revision is tracked under `history`.
pub fn revision_reason(reason: &str) -> &str {
    if reason == "playbackHistory" {
        "history"
    } else {
        reason
    }
}

/// Whether a mutation takes the profile-signature path in
/// `syncOnLocalChanges`.
pub fn is_profile_mutation(mutation_type: &str, reason: Option<&str>) -> bool {
    reason == Some("profiles")
        || reason == Some("profilesOrSubscriptions")
        || mutation_type == "setProfileList"
}

/// The `syncOnLocalChanges` bookkeeping: per-reason revisions, whether
/// value tracking has started, the last profile signature, and the last
/// shared value of each syncable setting. Tracking is lazy: serializing
/// all settings and subscriptions at startup is wasted work when sync is
/// off or before the first local edit runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncTracker {
    revisions: Vec<(String, u64)>,
    tracking_initialized: bool,
    profile_value: Option<String>,
    setting_values: Vec<(String, String)>,
}

impl SyncTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tracking_initialized(&self) -> bool {
        self.tracking_initialized
    }

    pub fn revision(&self, reason: &str) -> u64 {
        self.revisions
            .iter()
            .find(|(known, _)| known == reason)
            .map_or(0, |(_, revision)| *revision)
    }

    fn increment_revision(&mut self, reason: &str) {
        match self.revisions.iter_mut().find(|(known, _)| known == reason) {
            Some(entry) => entry.1 += 1,
            None => self.revisions.push((reason.to_string(), 1)),
        }
    }

    /// `ensureTracking`: record the current profile signature and every
    /// syncable setting's shared value (already JSON-serialized by the
    /// caller). Later calls do nothing.
    pub fn ensure_tracking(
        &mut self,
        profile_signature: String,
        syncable_setting_values: Vec<(String, String)>,
    ) {
        if self.tracking_initialized {
            return;
        }
        self.tracking_initialized = true;
        self.profile_value = Some(profile_signature);
        self.setting_values = syncable_setting_values;
    }

    /// One mutation of the subscribe handler. Returns false when sync is
    /// off and tracking has not started, so the caller skips the rest.
    /// `profile_signature` is the caller's fresh signature, read only on
    /// the profile path; `setting` is the mutation's setting with its
    /// syncability, fresh shared value, and sync reason, when the
    /// mutation names one.
    pub fn on_mutation(
        &mut self,
        can_sync: bool,
        mutation_type: &str,
        reason: Option<&str>,
        profile_signature: Option<String>,
        setting: Option<SettingChange<'_>>,
        start_tracking: impl FnOnce(&mut Self),
    ) -> bool {
        if !self.tracking_initialized {
            if !can_sync {
                return false;
            }
            start_tracking(self);
        }
        if is_profile_mutation(mutation_type, reason) {
            let value = profile_signature.unwrap_or_default();
            if let Some(reason) = reason {
                if self.profile_value.as_deref() != Some(value.as_str()) {
                    self.increment_revision(reason);
                }
            }
            self.profile_value = Some(value);
        } else if let Some(reason) = reason {
            self.increment_revision(reason);
        }

        if let Some(setting) = setting {
            if setting.syncable {
                // Sync uploads the shared values, also while a profile
                // shows its own.
                let previous = self
                    .setting_values
                    .iter()
                    .find(|(known, _)| known == setting.name)
                    .map(|(_, value)| value.as_str());
                if previous != Some(setting.shared_value_json) {
                    self.increment_revision(setting.sync_reason);
                }
                match self
                    .setting_values
                    .iter_mut()
                    .find(|(known, _)| known == setting.name)
                {
                    Some(entry) => entry.1 = setting.shared_value_json.to_string(),
                    None => self.setting_values.push((
                        setting.name.to_string(),
                        setting.shared_value_json.to_string(),
                    )),
                }
            }
        }
        true
    }

    /// The revision an action starts from (`actionRevisions`): recorded
    /// under the revision reason, so playback history actions watch the
    /// history revision. Recording the revision without tracking still
    /// schedules an edit that commits after sync is turned on; the
    /// caller starts tracking first when sync is on.
    pub fn action_start_revision(&self, reason: &str) -> u64 {
        self.revision(revision_reason(reason))
    }

    /// The subscribeAction `after` decision: schedule a sync when the
    /// action was local, tracked, has a reason, its revision moved, and
    /// the setting (when it is one) has sync enabled.
    pub fn should_schedule_sync(
        &self,
        reason: Option<&str>,
        start_revision: Option<u64>,
        is_remote: bool,
        syncable_setting: bool,
        setting_sync_enabled: bool,
    ) -> bool {
        if is_remote {
            return false;
        }
        let (Some(reason), Some(start_revision)) = (reason, start_revision) else {
            return false;
        };
        if self.revision(revision_reason(reason)) == start_revision {
            return false;
        }
        !syncable_setting || setting_sync_enabled
    }
}

/// A `set…` mutation's setting as the caller resolved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingChange<'a> {
    pub name: &'a str,
    pub syncable: bool,
    /// `JSON.stringify(sharedSettingValue(state.settings, name))`.
    pub shared_value_json: &'a str,
    /// `settingSyncReason(name)`.
    pub sync_reason: &'a str,
}

/// The sync reason of an action: a syncable setting's own reason wins,
/// otherwise the action table's (`SYNC_ACTION_REASONS`, supplied by the
/// caller).
pub fn action_sync_reason<'a>(
    syncable_setting: bool,
    setting_sync_reason: &'a str,
    table_reason: Option<&'a str>,
) -> Option<&'a str> {
    if syncable_setting {
        Some(setting_sync_reason)
    } else {
        table_reason
    }
}

/// `trackHistoryChanges`: whether a mutation belongs to the history
/// module (its mutation names are the caller's).
pub fn is_history_mutation(mutation_type: &str, history_mutation_types: &[&str]) -> bool {
    history_mutation_types.contains(&mutation_type)
}

/// Whether a mutation may remove recommendation evidence
/// (`reloadRecommendationEvidenceAfterHistoryRemoval`). Persistence can
/// remove evidence and change its epoch even when no cached history IDs
/// disappear, such as clearing empty history with saved feedback.
/// `payload_len` is the payload's length, or its deletions' length for
/// `applyHistorySyncChanges`; the caller also checks the recommendation
/// epoch before reloading.
pub fn may_remove_history(mutation_type: &str, payload_len: Option<usize>) -> bool {
    match mutation_type {
        "setHistoryCacheSorted" | "removeFromHistoryCacheById" => true,
        "removeMultipleFromHistoryCache" | "applyHistorySyncChanges" => {
            payload_len.is_some_and(|len| len > 0)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_shape() {
        assert_eq!(STORE_MODULES.len(), 19);
        assert_eq!(
            STORE_MODULES
                .iter()
                .filter(|module| module.scoped_actions)
                .map(|module| module.name)
                .collect::<Vec<_>>(),
            [
                "history",
                "recommendations",
                "playlists",
                "searchHistory",
                "watchStats"
            ]
        );
        assert_eq!(STORE_PLUGINS.len(), 7);
        assert!(!std::hint::black_box(STORE_STRICT));
    }

    #[test]
    fn setting_name_derivation() {
        assert_eq!(
            setting_from_mutation("setBackendPreference").as_deref(),
            Some("backendPreference")
        );
        assert_eq!(setting_from_mutation("set").as_deref(), Some(""));
        assert_eq!(setting_from_mutation("addProfile"), None);
        assert_eq!(
            setting_from_action("updateBackendPreference"),
            "backendPreference"
        );
        assert_eq!(setting_from_action("update"), "");
        assert_eq!(setting_from_action("fetchData"), "");
        assert_eq!(revision_reason("playbackHistory"), "history");
        assert_eq!(revision_reason("playlists"), "playlists");
    }

    #[test]
    fn mutations_wait_for_sync_then_track() {
        let mut tracker = SyncTracker::new();
        // Sync off and tracking not started: the mutation is skipped.
        assert!(
            !tracker.on_mutation(false, "setTheme", None, None, None, |_| {
                panic!("tracking must not start")
            })
        );
        assert!(!tracker.tracking_initialized());

        let setting = SettingChange {
            name: "theme",
            syncable: true,
            shared_value_json: "\"dark\"",
            sync_reason: "settings",
        };
        assert!(
            tracker.on_mutation(true, "setTheme", None, None, Some(setting), |tracker| {
                tracker.ensure_tracking(
                    "sig-1".to_string(),
                    vec![("theme".to_string(), "\"light\"".to_string())],
                )
            },)
        );
        assert!(tracker.tracking_initialized());
        assert_eq!(tracker.revision("settings"), 1);

        // The same value again does not move the revision.
        assert!(tracker.on_mutation(true, "setTheme", None, None, Some(setting), |_| {}));
        assert_eq!(tracker.revision("settings"), 1);

        // A non-syncable setting never counts.
        let local = SettingChange {
            syncable: false,
            shared_value_json: "1",
            ..setting
        };
        assert!(tracker.on_mutation(true, "setTheme", None, None, Some(local), |_| {}));
        assert_eq!(tracker.revision("settings"), 1);
    }

    #[test]
    fn profile_and_reason_revisions() {
        let mut tracker = SyncTracker::new();
        tracker.ensure_tracking("sig-1".to_string(), Vec::new());
        // Unchanged signature: no increment, but the value is recorded.
        tracker.on_mutation(
            true,
            "setProfileList",
            Some("profiles"),
            Some("sig-1".to_string()),
            None,
            |_| {},
        );
        assert_eq!(tracker.revision("profiles"), 0);
        tracker.on_mutation(
            true,
            "setProfileList",
            Some("profilesOrSubscriptions"),
            Some("sig-2".to_string()),
            None,
            |_| {},
        );
        assert_eq!(tracker.revision("profilesOrSubscriptions"), 1);
        // setProfileList without a reason still refreshes the signature.
        tracker.on_mutation(
            true,
            "setProfileList",
            None,
            Some("sig-3".to_string()),
            None,
            |_| {},
        );
        tracker.on_mutation(
            true,
            "setProfileList",
            Some("profiles"),
            Some("sig-3".to_string()),
            None,
            |_| {},
        );
        assert_eq!(tracker.revision("profiles"), 0);
        // Plain reasons always increment.
        tracker.on_mutation(true, "addPlaylist", Some("playlists"), None, None, |_| {});
        tracker.on_mutation(true, "addPlaylist", Some("playlists"), None, None, |_| {});
        assert_eq!(tracker.revision("playlists"), 2);
        assert!(is_profile_mutation("anything", Some("profiles")));
        assert!(!is_profile_mutation("anything", Some("playlists")));
    }

    #[test]
    fn action_scheduling_decision() {
        let mut tracker = SyncTracker::new();
        tracker.ensure_tracking("sig".to_string(), Vec::new());
        let start = tracker.action_start_revision("playbackHistory");
        assert_eq!(start, 0);
        // Nothing moved yet.
        assert!(!tracker.should_schedule_sync(
            Some("playbackHistory"),
            Some(start),
            false,
            false,
            false
        ));
        tracker.on_mutation(true, "updateHistory", Some("history"), None, None, |_| {});
        assert!(tracker.should_schedule_sync(
            Some("playbackHistory"),
            Some(start),
            false,
            false,
            false
        ));
        // Remote actions, untracked actions, and reasonless actions skip.
        assert!(!tracker.should_schedule_sync(
            Some("playbackHistory"),
            Some(start),
            true,
            false,
            false
        ));
        assert!(!tracker.should_schedule_sync(Some("playbackHistory"), None, false, false, false));
        assert!(!tracker.should_schedule_sync(None, Some(start), false, false, false));
        // A syncable setting with sync disabled for it skips.
        assert!(!tracker.should_schedule_sync(
            Some("playbackHistory"),
            Some(start),
            false,
            true,
            false
        ));
        assert!(tracker.should_schedule_sync(
            Some("playbackHistory"),
            Some(start),
            false,
            true,
            true
        ));
        assert_eq!(
            action_sync_reason(true, "settings", Some("playlists")),
            Some("settings")
        );
        assert_eq!(
            action_sync_reason(false, "settings", Some("playlists")),
            Some("playlists")
        );
        assert_eq!(action_sync_reason(false, "settings", None), None);
    }

    #[test]
    fn history_removal_detection() {
        assert!(may_remove_history("setHistoryCacheSorted", None));
        assert!(may_remove_history("removeFromHistoryCacheById", None));
        assert!(may_remove_history(
            "removeMultipleFromHistoryCache",
            Some(2)
        ));
        assert!(!may_remove_history(
            "removeMultipleFromHistoryCache",
            Some(0)
        ));
        assert!(may_remove_history("applyHistorySyncChanges", Some(1)));
        assert!(!may_remove_history("applyHistorySyncChanges", Some(0)));
        assert!(!may_remove_history("addToHistoryCache", Some(3)));
        assert!(is_history_mutation(
            "setHistoryCacheSorted",
            &["setHistoryCacheSorted"]
        ));
        assert!(!is_history_mutation("setTheme", &["setHistoryCacheSorted"]));
    }
}
