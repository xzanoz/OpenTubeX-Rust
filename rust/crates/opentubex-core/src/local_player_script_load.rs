//! Loading YouTube's player script, ported from `loadPlayerScript`
//! and `prepareLocalPlayerScript` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: creating the background player, parsing an
//! uncached script in a worker, the caches themselves, fetching, and
//! `localStorage` stay with the caller, which reports the platform
//! and the stored flag and performs the plan. There is no JavaScript
//! unit test for these helpers, so the tests follow the source
//! branches.

/// Set once a video loaded YouTube's player script, which the idle
/// refresh then keeps current.
pub const PLAYER_SCRIPT_LOADED_KEY: &str = "playerScriptLoaded";
/// The only stored value that counts as loaded; the comparison is
/// strict, so `"true"` or a missing key do not.
pub const PLAYER_SCRIPT_LOADED_VALUE: &str = "1";

/// Which cache the background player is created with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerCacheKind {
    /// Electron's persistent `PlayerCache`.
    Persistent,
    /// youtubei.js `UniversalCache(false)`: no caching elsewhere.
    UniversalNoCache,
}

/// Which fetch the load goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerScriptFetch {
    /// The plain local API fetch, the default.
    Default,
    /// Outside the network-recovery queue, so the optional idle
    /// refresh does not wait behind other YouTube requests.
    WithoutNetworkRecovery,
}

/// One player-script load, as `loadPlayerScript` sets it up. The
/// player ID is passed through untouched: `None` loads the current
/// script, and even an empty ID is a specific one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerScriptLoadPlan<'a> {
    pub cache: PlayerCacheKind,
    pub fetch: PlayerScriptFetch,
    pub player_id: Option<&'a str>,
    /// Parsing an uncached script runs as a background job.
    pub parse_in_background_job: bool,
}

/// The plan for loading a specific video's player script.
pub fn load_plan(is_electron: bool, player_id: Option<&str>) -> PlayerScriptLoadPlan<'_> {
    PlayerScriptLoadPlan {
        cache: if is_electron {
            PlayerCacheKind::Persistent
        } else {
            PlayerCacheKind::UniversalNoCache
        },
        fetch: PlayerScriptFetch::Default,
        player_id,
        parse_in_background_job: true,
    }
}

/// The idle refresh of `prepareLocalPlayerScript`: only an install
/// that already loaded a script once refreshes it, so a fresh
/// install loads its first script with its first video instead. The
/// refresh always loads the current script, never a specific one.
pub fn prepare_plan(
    stored_flag: Option<&str>,
    is_electron: bool,
) -> Option<PlayerScriptLoadPlan<'static>> {
    if stored_flag != Some(PLAYER_SCRIPT_LOADED_VALUE) {
        return None;
    }
    let mut plan = load_plan(is_electron, None);
    plan.fetch = PlayerScriptFetch::WithoutNetworkRecovery;
    Some(plan)
}

/// What a finished load records. A resolved load marks the script
/// loaded, best effort: storage may throw and is ignored. A rejected
/// load records nothing, leaving any earlier flag as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadOutcomeEffect {
    MarkLoadedBestEffort,
    Nothing,
}

pub fn load_outcome_effect(resolved: bool) -> LoadOutcomeEffect {
    if resolved {
        LoadOutcomeEffect::MarkLoadedBestEffort
    } else {
        LoadOutcomeEffect::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_electron_gets_the_persistent_cache() {
        assert_eq!(
            load_plan(true, Some("abc")).cache,
            PlayerCacheKind::Persistent
        );
        assert_eq!(
            load_plan(false, Some("abc")).cache,
            PlayerCacheKind::UniversalNoCache
        );
    }

    #[test]
    fn the_player_id_passes_through_untouched() {
        assert_eq!(load_plan(false, None).player_id, None);
        assert_eq!(load_plan(false, Some("")).player_id, Some(""));
        assert_eq!(load_plan(false, Some(" abc ")).player_id, Some(" abc "));
        assert_eq!(load_plan(true, None).fetch, PlayerScriptFetch::Default);
        assert!(load_plan(true, None).parse_in_background_job);
    }

    #[test]
    fn the_idle_refresh_needs_the_exact_loaded_flag() {
        assert_eq!(prepare_plan(None, true), None);
        assert_eq!(prepare_plan(Some(""), true), None);
        assert_eq!(prepare_plan(Some("true"), true), None);
        assert_eq!(prepare_plan(Some(" 1"), true), None);
        let plan = prepare_plan(Some("1"), false).expect("loaded flag refreshes");
        assert_eq!(plan.player_id, None);
        assert_eq!(plan.fetch, PlayerScriptFetch::WithoutNetworkRecovery);
        assert_eq!(plan.cache, PlayerCacheKind::UniversalNoCache);
    }

    #[test]
    fn only_a_resolved_load_marks_the_script_loaded() {
        assert_eq!(
            load_outcome_effect(true),
            LoadOutcomeEffect::MarkLoadedBestEffort
        );
        assert_eq!(load_outcome_effect(false), LoadOutcomeEffect::Nothing);
    }
}
