//! Port of `src/renderer/composables/useHomeRecommendations.js`
//! (pure logic).
//!
//! Caller boundary: the store, candidate requests and ranking,
//! profile building, cache storage, watchers, and timers stay with
//! the caller, which passes the getter and helper results in. The
//! JS unit test drives the composable with fakes; the tests below
//! follow the same branches on plain values.

/// How long a cached feed's candidates stay reusable.
pub const CACHE_LIFETIME_MS: f64 = 15.0 * 60.0 * 1000.0;
/// Cards per feed page; loading more adds another page.
pub const PAGE_LIMIT: u64 = 24;
/// Learning entries taken from favorites and from saved playlists.
pub const SAVED_LEARNING_LIMIT: usize = 500;
/// Candidates kept after merging every source.
pub const CANDIDATE_CAP: usize = 1600;
/// Subscribed channels whose cached uploads seed candidates, and
/// uploads taken from each.
pub const SUBSCRIPTION_CHANNEL_CAP: usize = 12;
pub const SUBSCRIPTION_VIDEO_CAP: usize = 30;
/// Subscribed channels used as profile channels when the profile
/// has none of its own.
pub const FALLBACK_CHANNEL_CAP: usize = 3;
/// Live-music ranking passes; the last leaves live music slots empty.
pub const LIVE_MUSIC_PASSES: u32 = 3;

/// The exploration value, clamped to 0..=0.5. A missing or
/// non-numeric stored value (`Number(...) || 0`) counts as 0.
pub fn exploration(stored: Option<f64>) -> f64 {
    let value = match stored {
        Some(value) if value != 0.0 && !value.is_nan() => value,
        _ => 0.0,
    };
    value.clamp(0.0, 0.5)
}

/// Music is hidden when any source marks the video as music: the
/// video itself, the live-music set, its history entry, its
/// learning record, or a saved copy.
pub fn is_hidden_music(hide_music: bool, music_marks: [bool; 5]) -> bool {
    hide_music && music_marks.iter().any(|mark| *mark)
}

/// A video is visible unless hidden: it must be an object, not
/// hidden music, and not hidden by the view preferences.
pub fn is_visible_unless_hidden(
    is_object: bool,
    hidden_music: bool,
    hidden_by_preferences: bool,
) -> bool {
    is_object && !hidden_music && !hidden_by_preferences
}

pub fn is_visible(
    is_object: bool,
    hidden_music: bool,
    hidden_by_preferences: bool,
    hidden_from_menu: bool,
) -> bool {
    is_visible_unless_hidden(is_object, hidden_music, hidden_by_preferences) && !hidden_from_menu
}

/// A video hidden from its menu; an absent hidden set hides nothing.
pub fn is_hidden_video(hidden_set_has: Option<bool>) -> bool {
    hidden_set_has == Some(true)
}

/// Saved videos stay learning inputs; this only keeps their cards
/// off Home, by the hide-saved scope.
pub fn is_saved_hidden(
    scope: &str,
    in_favorites_or_watch_later: bool,
    in_any_playlist: bool,
) -> bool {
    match scope {
        "favoritesAndWatchLater" => in_favorites_or_watch_later,
        "allPlaylists" => in_any_playlist,
        _ => false,
    }
}

/// Subscribed channels stay learning inputs; this only keeps their
/// videos off Home. A collaborator match counts like the author.
pub fn is_subscribed_hidden(
    hide_subscribed: bool,
    author_subscribed: bool,
    collaborator_subscribed: Option<bool>,
) -> bool {
    hide_subscribed && (author_subscribed || collaborator_subscribed == Some(true))
}

/// How a learning record feeds the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordUse {
    /// Kept whole.
    Full,
    /// Hidden music with a dismissal or channel block: only the
    /// suppression fields stay, so its text teaches nothing.
    SuppressionOnly,
    /// Dropped.
    Dropped,
}

pub fn record_use(visible: bool, feedback: Option<&str>, hidden_music: bool) -> RecordUse {
    if visible {
        RecordUse::Full
    } else if !matches!(feedback, Some("dismiss") | Some("blockChannel")) {
        RecordUse::Dropped
    } else if hidden_music {
        RecordUse::SuppressionOnly
    } else {
        RecordUse::Full
    }
}

/// The subscription ID set keeps its identity while the IDs are
/// unchanged, so profile edits don't refill the feed.
pub fn reuse_subscription_set(
    previous_size: Option<usize>,
    ids: &[&str],
    previous_has: &[bool],
) -> bool {
    match previous_size {
        Some(size) => size == ids.len() && previous_has.iter().all(|has| *has),
        None => false,
    }
}

/// Whether there is anything to learn from.
pub fn has_seeds(
    remember_history: bool,
    any_visible_history: bool,
    favorites: usize,
    saved: usize,
    any_positive_record: bool,
    subscriptions: usize,
) -> bool {
    remember_history
        && (any_visible_history
            || favorites > 0
            || saved > 0
            || any_positive_record
            || subscriptions > 0)
}

/// Keep an existing feed usable when feedback removes its last
/// positive seed.
pub fn has_history(remember_history: bool, has_seeds: bool, visible_ranked: usize) -> bool {
    remember_history && (has_seeds || visible_ranked > 0)
}

/// The shown recommendations: nothing while disabled or seedless.
pub fn recommendations_shown(enabled: bool, has_history: bool) -> bool {
    enabled && has_history
}

/// A ranked card shows unless saved-hidden, menu-hidden, blocked,
/// or subscribed-hidden. Dismissals affect the next ranking;
/// channel blocks hide cards immediately.
pub fn is_shown_unless_saved(
    visible_unless_hidden: bool,
    record_feedback: Option<&str>,
    author_blocked: bool,
    subscribed_hidden: bool,
) -> bool {
    visible_unless_hidden
        && record_feedback != Some("blockChannel")
        && !author_blocked
        && !subscribed_hidden
}

pub fn is_shown(
    visible_unless_hidden: bool,
    record_feedback: Option<&str>,
    author_blocked: bool,
    subscribed_hidden: bool,
    saved_hidden: bool,
    hidden_from_menu: bool,
) -> bool {
    is_shown_unless_saved(
        visible_unless_hidden,
        record_feedback,
        author_blocked,
        subscribed_hidden,
    ) && !saved_hidden
        && !hidden_from_menu
}

/// The visible ranked list keeps its identity while the same cards
/// show in the same order, so impression updates cannot rerender
/// every card.
pub fn retain_visible_ranked(previous_len: Option<usize>, same_cards_in_order: &[bool]) -> bool {
    match previous_len {
        Some(len) => {
            len == same_cards_in_order.len() && same_cards_in_order.iter().all(|same| *same)
        }
        None => false,
    }
}

/// The next time a candidate's visibility changes as an upcoming
/// premiere starts; infinity when none is pending or premieres
/// are not hidden.
pub fn next_visibility_change(
    hide_upcoming_premieres: bool,
    now: f64,
    premiere_timestamps: &[Option<f64>],
) -> f64 {
    if !hide_upcoming_premieres {
        return f64::INFINITY;
    }
    premiere_timestamps
        .iter()
        .flatten()
        .copied()
        .filter(|timestamp| *timestamp > now)
        .fold(f64::INFINITY, f64::min)
}

/// A cached feed is restored only for a cache-using, non-appending
/// refresh within its lifetime and in the same context.
pub fn cache_usable(
    use_cache: bool,
    append: bool,
    cache_age_ms: Option<f64>,
    context_matches: bool,
) -> bool {
    use_cache
        && !append
        && cache_age_ms.is_some_and(|age| age < CACHE_LIFETIME_MS)
        && context_matches
}

/// The cached ranking itself is reused only in the same ranking
/// context and before the next visibility change.
pub fn cached_ranking_reusable(
    ranking_context_matches: bool,
    now: f64,
    next_visibility_change: f64,
) -> bool {
    ranking_context_matches && now < next_visibility_change
}

/// The feed limit after a refresh: a fresh feed starts at one page,
/// loading more adds a page.
pub fn next_limit(limit: u64, append: bool) -> u64 {
    if append {
        limit + PAGE_LIMIT
    } else {
        PAGE_LIMIT
    }
}

/// The feed round advances except when restoring from cache.
pub fn next_round(round: u64, use_cache: bool) -> u64 {
    if use_cache {
        round
    } else {
        round + 1
    }
}

/// A refresh runs only while Home is visible and enabled, history
/// is remembered, and the tab is presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshGate {
    /// Clear the feed and stop.
    ClearAndStop,
    /// Stop without clearing (tab not presented, or no seeds on an
    /// appending refresh).
    Stop,
    Run,
}

pub fn refresh_gate(
    visible: bool,
    enabled: bool,
    remember_history: bool,
    presented: bool,
) -> RefreshGate {
    if !visible || !enabled || !remember_history {
        RefreshGate::ClearAndStop
    } else if !presented {
        RefreshGate::Stop
    } else {
        RefreshGate::Run
    }
}

/// With no seeds, a fresh refresh clears the feed; appending stops.
pub fn seedless_gate(append: bool) -> RefreshGate {
    if append {
        RefreshGate::Stop
    } else {
        RefreshGate::ClearAndStop
    }
}

/// Profile channels after the subscribed-channel adjustment: hidden
/// subscribed channels are removed; with none left and subscribed
/// videos shown, the first subscribed channels seed the profile.
pub fn profile_channels<'a>(
    channels: &[&'a str],
    hide_subscribed: bool,
    subscription_ids: &[&str],
    subscriptions: &[&'a str],
) -> Vec<&'a str> {
    if hide_subscribed {
        channels
            .iter()
            .copied()
            .filter(|id| !subscription_ids.contains(id))
            .collect()
    } else if channels.is_empty() {
        subscriptions
            .iter()
            .copied()
            .take(FALLBACK_CHANNEL_CAP)
            .collect()
    } else {
        channels.to_vec()
    }
}

/// What a live-music ranking pass does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveMusicPass {
    /// Publish the ranking.
    Publish,
    /// Rank again to fill the live music slots.
    RankAgain,
    /// Last pass: drop the live music and publish, leaving slots
    /// empty instead of ranking unchecked cards.
    DropAndPublish,
}

pub fn live_music_pass(hide_music: bool, found: usize, pass: u32) -> LiveMusicPass {
    if !hide_music || found == 0 {
        LiveMusicPass::Publish
    } else if pass == LIVE_MUSIC_PASSES - 1 {
        LiveMusicPass::DropAndPublish
    } else {
        LiveMusicPass::RankAgain
    }
}

/// Keep a feed that some sources failed to add to; without results
/// the next visit retries instead of caching the failure.
pub fn keep_cached_feed(has_error: bool, ranked: usize) -> bool {
    !has_error || ranked > 0
}

/// Clicks are recorded automatically, unlike chosen feedback, and
/// are skipped in an incognito tab.
pub fn record_feedback(feedback_type: &str, incognito_tab: bool) -> bool {
    !(feedback_type == "click" && incognito_tab)
}

/// Impressions record only for a visible card in a presented,
/// enabled, non-incognito tab, outside an aria-hidden subtree.
pub fn record_impression(
    card_visible: bool,
    presented: bool,
    enabled: bool,
    incognito_tab: bool,
    inside_aria_hidden: bool,
) -> bool {
    card_visible && presented && enabled && !incognito_tab && !inside_aria_hidden
}

/// The feed is available while visible, enabled, and remembering
/// history, with seeds or with feedback not yet loaded.
pub fn available(
    visible: bool,
    enabled: bool,
    remember_history: bool,
    has_history: bool,
    epoch_loaded: bool,
) -> bool {
    visible && enabled && remember_history && (has_history || !epoch_loaded)
}

/// What the availability watcher does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvailabilityAction {
    CancelAndClear,
    Cancel,
    RefreshFromCache,
    Nothing,
}

pub fn availability_action(
    available: bool,
    presented: bool,
    initialized: bool,
) -> AvailabilityAction {
    if !available {
        AvailabilityAction::CancelAndClear
    } else if !presented {
        AvailabilityAction::Cancel
    } else if !initialized {
        AvailabilityAction::RefreshFromCache
    } else {
        AvailabilityAction::Nothing
    }
}

/// Clearing history discards the shown suggestions, unless the
/// history was already empty in the same epoch.
pub fn history_cleared(
    empty: bool,
    was_empty: bool,
    epoch: Option<u64>,
    previous_epoch: Option<u64>,
) -> bool {
    empty && !(was_empty && (previous_epoch.is_none() || epoch == previous_epoch))
}

/// Saving or hiding a shown video backfills its slot; changing the
/// hide-saved scope reranks instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HideSavedChange {
    Backfill,
    UpdateRanking,
}

pub fn hide_saved_change(scope_changed: bool) -> HideSavedChange {
    if scope_changed {
        HideSavedChange::UpdateRanking
    } else {
        HideSavedChange::Backfill
    }
}

/// Backfill runs only on an initialized, idle feed.
pub fn can_backfill(initialized: bool, is_loading: bool) -> bool {
    initialized && !is_loading
}

/// The search settings candidate searches use.
pub const SEARCH_SETTINGS: [(&str, &str); 5] = [
    ("type", "video"),
    ("time", ""),
    ("duration", ""),
    ("features", ""),
    ("prioritize", "relevance"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exploration_clamps_and_defaults() {
        assert_eq!(exploration(Some(0.2)), 0.2);
        assert_eq!(exploration(Some(0.9)), 0.5);
        assert_eq!(exploration(Some(-1.0)), 0.0);
        assert_eq!(exploration(Some(0.0)), 0.0);
        assert_eq!(exploration(Some(f64::NAN)), 0.0);
        assert_eq!(exploration(None), 0.0);
        assert_eq!(exploration(Some(f64::INFINITY)), 0.5);
    }

    #[test]
    fn visibility_branches() {
        assert!(is_hidden_music(true, [false, false, true, false, false]));
        assert!(!is_hidden_music(true, [false; 5]));
        assert!(!is_hidden_music(false, [true; 5]));
        assert!(is_visible(true, false, false, false));
        assert!(!is_visible(false, false, false, false));
        assert!(!is_visible(true, true, false, false));
        assert!(!is_visible(true, false, true, false));
        assert!(!is_visible(true, false, false, true));
        assert!(is_hidden_video(Some(true)));
        assert!(!is_hidden_video(Some(false)));
        assert!(!is_hidden_video(None));
    }

    #[test]
    fn saved_and_subscribed_hiding() {
        assert!(is_saved_hidden("favoritesAndWatchLater", true, false));
        assert!(!is_saved_hidden("favoritesAndWatchLater", false, true));
        assert!(is_saved_hidden("allPlaylists", false, true));
        assert!(!is_saved_hidden("off", true, true));
        assert!(is_subscribed_hidden(true, true, None));
        assert!(is_subscribed_hidden(true, false, Some(true)));
        assert!(!is_subscribed_hidden(true, false, Some(false)));
        assert!(!is_subscribed_hidden(false, true, Some(true)));
    }

    #[test]
    fn record_use_branches() {
        assert_eq!(record_use(true, None, true), RecordUse::Full);
        assert_eq!(
            record_use(false, Some("dismiss"), true),
            RecordUse::SuppressionOnly
        );
        assert_eq!(
            record_use(false, Some("blockChannel"), true),
            RecordUse::SuppressionOnly
        );
        assert_eq!(record_use(false, Some("dismiss"), false), RecordUse::Full);
        assert_eq!(
            record_use(false, Some("positive"), false),
            RecordUse::Dropped
        );
        assert_eq!(record_use(false, None, false), RecordUse::Dropped);
    }

    #[test]
    fn seeds_and_shown_gate() {
        assert!(has_seeds(true, true, 0, 0, false, 0));
        assert!(has_seeds(true, false, 0, 0, false, 3));
        assert!(!has_seeds(true, false, 0, 0, false, 0));
        assert!(!has_seeds(false, true, 1, 1, true, 1));
        assert!(has_history(true, false, 2));
        assert!(!has_history(true, false, 0));
        assert!(recommendations_shown(true, true));
        assert!(!recommendations_shown(false, true));
        assert!(is_shown(true, Some("dismiss"), false, false, false, false));
        assert!(!is_shown(
            true,
            Some("blockChannel"),
            false,
            false,
            false,
            false
        ));
        assert!(!is_shown(true, None, true, false, false, false));
        assert!(!is_shown(true, None, false, false, true, false));
        assert!(reuse_subscription_set(Some(2), &["a", "b"], &[true, true]));
        assert!(!reuse_subscription_set(Some(2), &["a"], &[true]));
        assert!(!reuse_subscription_set(None, &[], &[]));
        assert!(retain_visible_ranked(Some(2), &[true, true]));
        assert!(!retain_visible_ranked(Some(2), &[true, false]));
        assert!(!retain_visible_ranked(None, &[]));
    }

    #[test]
    fn cache_and_paging() {
        assert!(cache_usable(true, false, Some(1000.0), true));
        assert!(!cache_usable(true, false, Some(CACHE_LIFETIME_MS), true));
        assert!(!cache_usable(true, true, Some(0.0), true));
        assert!(!cache_usable(false, false, Some(0.0), true));
        assert!(!cache_usable(true, false, None, true));
        assert!(!cache_usable(true, false, Some(0.0), false));
        assert!(cached_ranking_reusable(true, 10.0, 20.0));
        assert!(!cached_ranking_reusable(true, 20.0, 20.0));
        assert!(!cached_ranking_reusable(false, 10.0, 20.0));
        assert_eq!(next_limit(24, false), 24);
        assert_eq!(next_limit(24, true), 48);
        assert_eq!(next_round(7, false), 8);
        assert_eq!(next_round(7, true), 7);
        assert!(keep_cached_feed(false, 0));
        assert!(keep_cached_feed(true, 3));
        assert!(!keep_cached_feed(true, 0));
    }

    #[test]
    fn refresh_and_availability_gates() {
        assert_eq!(refresh_gate(true, true, true, true), RefreshGate::Run);
        assert_eq!(
            refresh_gate(false, true, true, true),
            RefreshGate::ClearAndStop
        );
        assert_eq!(refresh_gate(true, true, true, false), RefreshGate::Stop);
        assert_eq!(seedless_gate(false), RefreshGate::ClearAndStop);
        assert_eq!(seedless_gate(true), RefreshGate::Stop);
        assert!(available(true, true, true, false, false));
        assert!(!available(true, true, true, false, true));
        assert_eq!(
            availability_action(false, true, true),
            AvailabilityAction::CancelAndClear
        );
        assert_eq!(
            availability_action(true, false, false),
            AvailabilityAction::Cancel
        );
        assert_eq!(
            availability_action(true, true, false),
            AvailabilityAction::RefreshFromCache
        );
        assert_eq!(
            availability_action(true, true, true),
            AvailabilityAction::Nothing
        );
        assert!(history_cleared(true, false, Some(1), Some(1)));
        assert!(!history_cleared(true, true, Some(1), Some(1)));
        assert!(!history_cleared(true, true, Some(1), None));
        assert!(history_cleared(true, true, Some(2), Some(1)));
        assert!(!history_cleared(false, true, Some(2), Some(1)));
    }

    #[test]
    fn profile_channels_and_live_music() {
        assert_eq!(
            profile_channels(&["a", "b", "c"], true, &["b"], &[]),
            ["a", "c"]
        );
        assert_eq!(
            profile_channels(&[], false, &[], &["s1", "s2", "s3", "s4"]),
            ["s1", "s2", "s3"]
        );
        assert_eq!(profile_channels(&["a"], false, &[], &["s1"]), ["a"]);
        assert_eq!(live_music_pass(false, 3, 0), LiveMusicPass::Publish);
        assert_eq!(live_music_pass(true, 0, 0), LiveMusicPass::Publish);
        assert_eq!(live_music_pass(true, 2, 0), LiveMusicPass::RankAgain);
        assert_eq!(live_music_pass(true, 2, 1), LiveMusicPass::RankAgain);
        assert_eq!(live_music_pass(true, 2, 2), LiveMusicPass::DropAndPublish);
    }

    #[test]
    fn feedback_impressions_and_premieres() {
        assert!(!record_feedback("click", true));
        assert!(record_feedback("click", false));
        assert!(record_feedback("positive", true));
        assert!(record_impression(true, true, true, false, false));
        assert!(!record_impression(true, true, true, true, false));
        assert!(!record_impression(true, true, true, false, true));
        assert!(!record_impression(false, true, true, false, false));
        assert_eq!(
            next_visibility_change(true, 100.0, &[Some(50.0), None, Some(300.0), Some(200.0)]),
            200.0
        );
        assert_eq!(
            next_visibility_change(true, 100.0, &[Some(50.0)]),
            f64::INFINITY
        );
        assert_eq!(
            next_visibility_change(false, 100.0, &[Some(200.0)]),
            f64::INFINITY
        );
        assert_eq!(hide_saved_change(false), HideSavedChange::Backfill);
        assert_eq!(hide_saved_change(true), HideSavedChange::UpdateRanking);
        assert!(can_backfill(true, false));
        assert!(!can_backfill(true, true));
    }
}
