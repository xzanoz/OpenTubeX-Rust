//! Port of the decisions in `src/renderer/helpers/tutorialState.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source functions.
//!
//! Storage stays with the caller: it reads and writes `localStorage`
//! under the keys below (a failed read is `None`, a failed write is
//! logged and dropped, as in the source) and upserts the settings
//! database under the setting IDs. The functions here decide which value
//! wins and which writes a step needs.

pub const TUTORIAL_AUDIENCE_STORAGE_KEY: &str = "opentubex.tutorial.audience";
pub const TUTORIAL_AUDIENCE_SETTING_ID: &str = "tutorialAudience";
pub const LAST_USED_VERSION_SETTING_ID: &str = "lastUsedVersion";
/// The `localStorage` key the source reads and writes directly.
pub const LAST_USED_VERSION_STORAGE_KEY: &str = "opentubex.lastUsedVersion";

/// The tutorial audience: a completion remembered in either place wins,
/// otherwise the `localStorage` copy, otherwise the persisted setting,
/// otherwise none. An empty string is a value, as `??` in the source
/// only falls through on null or undefined.
pub fn tutorial_audience<'a>(
    local_audience: Option<&'a str>,
    persisted_audience: Option<&'a str>,
) -> Option<&'a str> {
    if local_audience == Some("completed") || persisted_audience == Some("completed") {
        return Some("completed");
    }
    local_audience.or(persisted_audience)
}

/// Whether `localStorage`'s copy of a completed tutorial needs bringing
/// up to date. Chromium commits `localStorage` writes lazily, so an app
/// stopped right after the tutorial can keep "new" there, while the
/// database kept the completion.
pub fn should_cache_completed_tutorial_audience(local_audience: Option<&str>) -> bool {
    local_audience != Some("completed")
}

/// What startup does about the tutorial, and the writes it needs first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TutorialInit {
    /// Show the tutorial.
    pub show: bool,
    /// Write "completed" to `localStorage` under
    /// [`TUTORIAL_AUDIENCE_STORAGE_KEY`] first.
    pub cache_completed: bool,
    /// Record the audience as "new" (both stores) before showing.
    pub persist_new: bool,
}

/// Whether startup shows the tutorial. It is for new installations,
/// which are remembered as such, so it shows again until completed once
/// they saved data. `has_existing_installation` is `None` when unknown.
/// A storage failure while persisting "new" does not stop the tutorial
/// in the source, so the caller still shows it; only an unexpected
/// error makes the source return `false`, which is the caller's catch.
pub fn initialize_tutorial(
    local_audience: Option<&str>,
    persisted_audience: Option<&str>,
    has_existing_installation: Option<bool>,
    last_used_version: Option<&str>,
) -> TutorialInit {
    let audience = tutorial_audience(local_audience, persisted_audience);
    if audience == Some("completed") {
        return TutorialInit {
            show: false,
            cache_completed: should_cache_completed_tutorial_audience(local_audience),
            persist_new: false,
        };
    }
    if audience == Some("existing") {
        return TutorialInit::default();
    }
    let Some(has_existing_installation) = has_existing_installation else {
        return TutorialInit::default();
    };
    if audience != Some("new") {
        if has_existing_installation || last_used_version.is_some() {
            return TutorialInit::default();
        }
        return TutorialInit {
            show: true,
            cache_completed: false,
            persist_new: true,
        };
    }
    TutorialInit {
        show: true,
        cache_completed: false,
        persist_new: false,
    }
}

/// The last used version: the `localStorage` copy wins over the
/// persisted setting.
pub fn last_used_version<'a>(
    local_version: Option<&'a str>,
    persisted_version: Option<&'a str>,
) -> Option<&'a str> {
    local_version.or(persisted_version)
}

/// Whether recording the last used version also upserts the settings
/// database. `localStorage` is always written; the database write is
/// skipped when the persisted version already matches.
pub fn should_persist_last_used_version(version: &str, persisted_version: Option<&str>) -> bool {
    persisted_version != Some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_completed_tutorial_in_either_store_wins() {
        assert_eq!(
            tutorial_audience(Some("completed"), Some("new")),
            Some("completed")
        );
        assert_eq!(
            tutorial_audience(Some("new"), Some("completed")),
            Some("completed")
        );
        assert_eq!(
            tutorial_audience(None, Some("completed")),
            Some("completed")
        );
    }

    #[test]
    fn otherwise_the_local_copy_wins_then_the_persisted_one() {
        assert_eq!(
            tutorial_audience(Some("existing"), Some("new")),
            Some("existing")
        );
        assert_eq!(tutorial_audience(None, Some("new")), Some("new"));
        assert_eq!(tutorial_audience(None, None), None);
        // An empty string is a value, not a miss.
        assert_eq!(tutorial_audience(Some(""), Some("new")), Some(""));
    }

    #[test]
    fn the_completed_cache_only_writes_when_stale() {
        assert!(!should_cache_completed_tutorial_audience(Some("completed")));
        assert!(should_cache_completed_tutorial_audience(Some("new")));
        assert!(should_cache_completed_tutorial_audience(None));
    }

    #[test]
    fn completed_and_existing_audiences_never_show_the_tutorial() {
        // Completed in the database but stale in localStorage: cache it.
        assert_eq!(
            initialize_tutorial(Some("new"), Some("completed"), Some(false), None),
            TutorialInit {
                show: false,
                cache_completed: true,
                persist_new: false,
            }
        );
        assert_eq!(
            initialize_tutorial(Some("completed"), None, None, None),
            TutorialInit::default()
        );
        assert_eq!(
            initialize_tutorial(Some("existing"), None, Some(false), None),
            TutorialInit::default()
        );
    }

    #[test]
    fn an_unknown_installation_never_shows_the_tutorial() {
        assert_eq!(
            initialize_tutorial(None, None, None, None),
            TutorialInit::default()
        );
        // Even a remembered new installation waits until it is known.
        assert_eq!(
            initialize_tutorial(Some("new"), None, None, None),
            TutorialInit::default()
        );
    }

    #[test]
    fn a_new_installation_is_remembered_and_shown() {
        assert_eq!(
            initialize_tutorial(None, None, Some(false), None),
            TutorialInit {
                show: true,
                cache_completed: false,
                persist_new: true,
            }
        );
        // Already remembered as new: shown again without rewriting.
        assert_eq!(
            initialize_tutorial(Some("new"), None, Some(true), Some("1.0")),
            TutorialInit {
                show: true,
                cache_completed: false,
                persist_new: false,
            }
        );
    }

    #[test]
    fn an_existing_installation_or_a_used_version_skips_the_tutorial() {
        assert_eq!(
            initialize_tutorial(None, None, Some(true), None),
            TutorialInit::default()
        );
        assert_eq!(
            initialize_tutorial(None, None, Some(false), Some("1.0")),
            TutorialInit::default()
        );
        // An unrecognized audience is treated like none.
        assert_eq!(
            initialize_tutorial(Some("other"), None, Some(true), None),
            TutorialInit::default()
        );
        assert!(initialize_tutorial(Some("other"), None, Some(false), None).persist_new);
    }

    #[test]
    fn the_last_used_version_prefers_the_local_copy() {
        assert_eq!(last_used_version(Some("2.0"), Some("1.0")), Some("2.0"));
        assert_eq!(last_used_version(None, Some("1.0")), Some("1.0"));
        assert_eq!(last_used_version(None, None), None);
    }

    #[test]
    fn the_version_database_write_is_skipped_when_unchanged() {
        assert!(!should_persist_last_used_version("1.0", Some("1.0")));
        assert!(should_persist_last_used_version("2.0", Some("1.0")));
        assert!(should_persist_last_used_version("1.0", None));
    }
}
