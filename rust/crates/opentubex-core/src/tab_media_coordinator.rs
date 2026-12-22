//! Pure rules of `src/renderer/tabs/TabMediaCoordinator.js`: which
//! tab owns the media session, when playback keeps the display
//! awake, the Android ended-playback handoff, and how metadata
//! and action handlers from several sources combine.
//!
//! Caller boundary: Vue reactivity, `navigator.mediaSession`, the
//! Android media session bridge, Electron power-save blocking,
//! tab residency, handler invocation, and timers stay with the
//! caller; this module decides ownership and state transitions
//! from the registered tabs. Preserved quirks: unattended tabs
//! (media playing without the user) neither take the media keys
//! nor keep the display awake, the last registered metadata or
//! handler source wins and clearing it restores the other, and
//! calls that only clear state never re-register a torn-down tab.

/// Media session actions, Android's plus picture-in-picture.
pub const MEDIA_SESSION_ACTIONS: &[&str] = &[
    "play",
    "pause",
    "stop",
    "seekbackward",
    "seekforward",
    "seekto",
    "previoustrack",
    "nexttrack",
    "mark",
    "enterpictureinpicture",
];

pub fn is_media_session_action(action: &str) -> bool {
    MEDIA_SESSION_ACTIONS.contains(&action)
}

/// Android keeps the playback service this long after a video
/// ends, covering the longest autoplay countdown (60 seconds)
/// and loading the next video, because Android 12+ refuses to
/// start a foreground service from the background.
pub const ENDED_HANDOFF_MS: u64 = 120_000;

pub const DEFAULT_SOURCE: &str = "default";

/// A registered tab's media state, as ownership decisions see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaEntry<'a> {
    pub tab_id: &'a str,
    pub playback_state: &'a str,
    /// Play sequence of the last start; 0 when never played.
    pub last_played_at: u64,
    pub has_metadata: bool,
    pub unattended: bool,
}

impl MediaEntry<'_> {
    pub fn is_playing(self) -> bool {
        self.playback_state == "playing"
    }
}

/// The coordinator's tab roles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaRoles<'a> {
    pub presented: Option<&'a str>,
    pub owner: Option<&'a str>,
    pub picture_in_picture: Option<&'a str>,
    pub mini_player: Option<&'a str>,
}

fn find<'a>(entries: &[MediaEntry<'a>], tab_id: Option<&str>) -> Option<MediaEntry<'a>> {
    tab_id.and_then(|id| entries.iter().copied().find(|entry| entry.tab_id == id))
}

/// Which tab owns the media session. On Capacitor a playing
/// presented tab newer than the mini player wins, then the mini
/// player; then picture-in-picture, a playing presented tab, the
/// most recently started attended playing tab, a presented tab
/// with metadata, and finally the previous owner while it stays
/// registered and attended.
pub fn choose_owner<'a>(
    entries: &[MediaEntry<'a>],
    roles: MediaRoles<'a>,
    is_capacitor: bool,
) -> Option<&'a str> {
    let presented = find(entries, roles.presented);
    let mini_player = find(entries, roles.mini_player);
    if is_capacitor
        && presented.is_some_and(MediaEntry::is_playing)
        && presented.unwrap().last_played_at > mini_player.map_or(0, |entry| entry.last_played_at)
    {
        return roles.presented;
    }
    if is_capacitor && mini_player.is_some() {
        return roles.mini_player;
    }
    if find(entries, roles.picture_in_picture).is_some() {
        return roles.picture_in_picture;
    }
    if presented.is_some_and(MediaEntry::is_playing) {
        return roles.presented;
    }
    let mut candidate: Option<MediaEntry> = None;
    for entry in entries {
        if entry.is_playing()
            && !entry.unattended
            && entry.last_played_at > candidate.map_or(0, |best| best.last_played_at)
            && (candidate.is_some() || entry.last_played_at > 0)
        {
            candidate = Some(*entry);
        }
    }
    if let Some(candidate) = candidate {
        return Some(candidate.tab_id);
    }
    if presented.is_some_and(|entry| entry.has_metadata) {
        return roles.presented;
    }
    match find(entries, roles.owner) {
        Some(entry) if !entry.unattended => roles.owner,
        _ => None,
    }
}

/// Whether the display stays awake: some attended tab is playing.
/// Only Electron blocks power saving.
pub fn power_save_blocked(entries: &[MediaEntry], is_electron: bool) -> bool {
    is_electron
        && entries
            .iter()
            .any(|entry| entry.is_playing() && !entry.unattended)
}

/// The power-save change to apply, if the wanted state differs.
pub fn power_save_change(wanted: bool, current: bool) -> Option<bool> {
    (wanted != current).then_some(wanted)
}

/// Tabs paused when another starts playing on Android: every
/// other playing tab. Off Capacitor nothing is paused.
pub fn tabs_to_pause<'a>(
    entries: &[MediaEntry<'a>],
    starting_tab: &str,
    is_capacitor: bool,
) -> Vec<&'a str> {
    if !is_capacitor {
        return Vec::new();
    }
    entries
        .iter()
        .filter(|entry| entry.tab_id != starting_tab && entry.is_playing())
        .map(|entry| entry.tab_id)
        .collect()
}

/// `pauseAll`: every playing tab, attended or not.
pub fn pause_all_tabs<'a>(entries: &[MediaEntry<'a>]) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|entry| entry.is_playing())
        .map(|entry| entry.tab_id)
        .collect()
}

/// Whether reporting a tab's playback state registers it: clearing
/// to `none` never creates an entry, so children unmounting after
/// teardown cannot re-register their tab. A missing tab id never
/// registers.
pub fn playback_state_registers(tab_id: Option<&str>, playback_state: &str) -> bool {
    tab_id.is_some_and(|id| !id.is_empty()) && playback_state != "none"
}

/// Whether setting metadata registers the tab, and whether it
/// becomes the presented tab when none is presented yet.
pub fn metadata_registers(tab_id: Option<&str>, has_metadata: bool) -> bool {
    tab_id.is_some_and(|id| !id.is_empty()) && has_metadata
}

pub fn metadata_becomes_presented(presented: Option<&str>, has_metadata: bool) -> bool {
    presented.is_none() && has_metadata
}

/// Whether setting a position state registers the tab.
pub fn position_state_registers(
    tab_id: Option<&str>,
    has_position: bool,
    playback_state: Option<&str>,
) -> bool {
    tab_id.is_some_and(|id| !id.is_empty())
        && (has_position || playback_state.is_some_and(|state| state != "none"))
}

/// Whether setting action handlers registers the tab: only a
/// non-empty handler set does, and the source must be a non-empty
/// string. A handlers object passed as the source means the
/// default source, which the caller normalizes first.
pub fn action_handlers_register(tab_id: Option<&str>, source: &str, handler_count: usize) -> bool {
    tab_id.is_some_and(|id| !id.is_empty()) && !source.is_empty() && handler_count > 0
}

pub fn action_source_valid(source: &str) -> bool {
    !source.is_empty()
}

/// The winning value among per-source values in registration
/// order: the page that registered last wins, and clearing it
/// restores the other. Re-registering a source keeps its place,
/// as a JavaScript `Map` set does; the caller maintains order.
pub fn winning_source<T>(sources: &[(String, T)]) -> Option<&T> {
    sources.last().map(|(_, value)| value)
}

/// Action names the owner offers: the merged handler keys whose
/// values are functions, in merge order without repeats.
pub fn offered_actions<'a>(handler_sources: &[&[(&'a str, bool)]]) -> Vec<&'a str> {
    let mut actions: Vec<&str> = Vec::new();
    for source in handler_sources {
        for (action, is_function) in *source {
            if *is_function && !actions.contains(action) {
                actions.push(action);
            }
        }
    }
    actions
}

/// What dispatching an action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    /// Not a media session action.
    Ignored,
    /// Call the owner's handler.
    CallHandler,
    /// No handler; a `stop` that ended a handoff reapplies the owner.
    ReapplyOwner,
    Nothing,
}

pub fn dispatch(action: &str, has_handler: bool, released_ended_handoff: bool) -> Dispatch {
    if !is_media_session_action(action) {
        Dispatch::Ignored
    } else if has_handler {
        Dispatch::CallHandler
    } else if action == "stop" && released_ended_handoff {
        // Dismissing the notification of an ended video also ends
        // its handoff.
        Dispatch::ReapplyOwner
    } else {
        Dispatch::Nothing
    }
}

/// Whether a video ending starts the Android handoff: only the
/// owner's, only with a state to hold, and repeated reports of
/// the same end keep the original deadline.
pub fn ended_handoff_starts(
    is_android: bool,
    registered: bool,
    is_owner: bool,
    playback_state: &str,
    handoff_tab: Option<&str>,
    tab_id: &str,
) -> bool {
    is_android && registered && is_owner && playback_state != "none" && handoff_tab != Some(tab_id)
}

/// The state the handoff holds: paused, with the ended tab's
/// metadata and position, and no action handlers.
pub const HANDOFF_PLAYBACK_STATE: &str = "paused";

/// Whether the Android session shows the handoff state instead of
/// the owner's: while a handoff runs and the owner is neither
/// playing nor paused.
pub fn android_shows_handoff(has_handoff: bool, owner_playback_state: Option<&str>) -> bool {
    has_handoff && !matches!(owner_playback_state, Some("playing" | "paused"))
}

/// Toggling a tab: pause its playing media, resume its paused
/// media (in the background, as the viewer asked), else nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    Pause,
    PlayInBackground,
    Nothing,
}

pub fn toggle_action(playback_state: Option<&str>) -> ToggleAction {
    match playback_state {
        Some("playing") => ToggleAction::Pause,
        Some("paused") => ToggleAction::PlayInBackground,
        _ => ToggleAction::Nothing,
    }
}

/// What a position-state update reapplies. A running video emits
/// frequent clock updates; position changes alone do not change
/// ownership, metadata, handlers, or the desktop media menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionApply {
    PositionOnly,
    Owner,
    Nothing,
}

pub fn position_apply(is_owner: bool, is_presented: bool, playback_changed: bool) -> PositionApply {
    if is_owner && !playback_changed {
        PositionApply::PositionOnly
    } else if is_owner || is_presented {
        PositionApply::Owner
    } else {
        PositionApply::Nothing
    }
}

/// Playback transitions inside a position-state update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackTransition {
    pub started: bool,
    pub changed: bool,
}

pub fn playback_transition(current: &str, next: Option<&str>) -> PlaybackTransition {
    PlaybackTransition {
        started: next == Some("playing") && current != "playing",
        changed: next.is_some_and(|state| state != current),
    }
}

/// Mini player and picture-in-picture activation: only a
/// registered tab can take the role; deactivating another tab
/// leaves the role alone.
pub fn role_activation(
    registered: bool,
    active: bool,
    current: Option<&str>,
    tab_id: &str,
) -> RoleChange {
    if active {
        if registered {
            RoleChange::Take
        } else {
            RoleChange::Refused
        }
    } else if current == Some(tab_id) {
        RoleChange::Release
    } else {
        RoleChange::Unchanged
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleChange {
    Take,
    Release,
    Refused,
    Unchanged,
}

/// Whether the tab stays loaded for a role after a change: only
/// while it holds the role.
pub fn role_keeps_loaded(active: bool, current_after: Option<&str>, tab_id: &str) -> bool {
    active && current_after == Some(tab_id)
}

/// What unregistering a tab clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnregisterCleanup {
    pub release_handoff: bool,
    pub clear_picture_in_picture: bool,
    pub clear_mini_player: bool,
    pub clear_owner: bool,
    pub clear_presented: bool,
}

pub fn unregister_cleanup(
    roles: MediaRoles,
    handoff_tab: Option<&str>,
    tab_id: &str,
) -> UnregisterCleanup {
    UnregisterCleanup {
        release_handoff: handoff_tab == Some(tab_id),
        clear_picture_in_picture: roles.picture_in_picture == Some(tab_id),
        clear_mini_player: roles.mini_player == Some(tab_id),
        clear_owner: roles.owner == Some(tab_id),
        clear_presented: roles.presented == Some(tab_id),
    }
}

/// The media session summary sent to the desktop: playback state
/// (`none` without an owner), whether playback just started in
/// the owner, and whether it has metadata.
pub fn media_session_summary<'a>(
    owner: Option<MediaEntry<'a>>,
    playback_started_tab: Option<&str>,
    owner_id: Option<&str>,
) -> (&'a str, bool, bool) {
    let state = owner.map_or("none", |entry| entry.playback_state);
    (
        state,
        owner_id.is_some() && owner_id == playback_started_tab && state == "playing",
        owner.is_some_and(|entry| entry.has_metadata),
    )
}

/// A tab's reported playback state; unknown tabs report `none`.
pub fn reported_playback_state<'a>(entries: &[MediaEntry<'a>], tab_id: &str) -> &'a str {
    find(entries, Some(tab_id)).map_or("none", |entry| entry.playback_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(id: &'a str, state: &'a str, played: u64) -> MediaEntry<'a> {
        MediaEntry {
            tab_id: id,
            playback_state: state,
            last_played_at: played,
            has_metadata: false,
            unattended: false,
        }
    }

    #[test]
    fn owner_priority() {
        let entries = [entry("a", "playing", 1), entry("b", "playing", 2)];
        let roles = MediaRoles {
            presented: Some("a"),
            ..Default::default()
        };
        assert_eq!(choose_owner(&entries, roles, false), Some("a"));
        assert_eq!(
            choose_owner(&entries, MediaRoles::default(), false),
            Some("b")
        );

        let pip = MediaRoles {
            picture_in_picture: Some("a"),
            ..roles
        };
        assert_eq!(choose_owner(&entries, pip, false), Some("a"));

        let mini = MediaRoles {
            mini_player: Some("b"),
            presented: Some("a"),
            ..Default::default()
        };
        // Presented started before the mini player, so the mini player wins on Capacitor.
        assert_eq!(choose_owner(&entries, mini, true), Some("b"));
        let newer = [entry("a", "playing", 5), entry("b", "playing", 2)];
        assert_eq!(choose_owner(&newer, mini, true), Some("a"));
    }

    #[test]
    fn unattended_tabs_do_not_own_or_block() {
        let mut unattended = entry("live", "playing", 9);
        unattended.unattended = true;
        let entries = [unattended];
        assert_eq!(choose_owner(&entries, MediaRoles::default(), false), None);
        assert!(!power_save_blocked(&entries, true));
        let owner = MediaRoles {
            owner: Some("live"),
            ..Default::default()
        };
        assert_eq!(choose_owner(&entries, owner, false), None);
        assert!(power_save_blocked(&[entry("a", "playing", 1)], true));
        assert!(!power_save_blocked(&[entry("a", "playing", 1)], false));
        assert_eq!(power_save_change(true, false), Some(true));
        assert_eq!(power_save_change(true, true), None);
    }

    #[test]
    fn presented_metadata_and_previous_owner() {
        let mut presented = entry("a", "paused", 0);
        presented.has_metadata = true;
        let entries = [presented, entry("b", "paused", 0)];
        let roles = MediaRoles {
            presented: Some("a"),
            owner: Some("b"),
            ..Default::default()
        };
        assert_eq!(choose_owner(&entries, roles, false), Some("a"));
        let roles = MediaRoles {
            owner: Some("b"),
            ..Default::default()
        };
        assert_eq!(choose_owner(&entries, roles, false), Some("b"));
        let roles = MediaRoles {
            owner: Some("gone"),
            ..Default::default()
        };
        assert_eq!(choose_owner(&entries, roles, false), None);
    }

    #[test]
    fn registration_and_sources() {
        assert!(playback_state_registers(Some("a"), "playing"));
        assert!(!playback_state_registers(Some("a"), "none"));
        assert!(!playback_state_registers(None, "playing"));
        assert!(!metadata_registers(Some("a"), false));
        assert!(metadata_becomes_presented(None, true));
        assert!(position_state_registers(Some("a"), false, Some("paused")));
        assert!(!position_state_registers(Some("a"), false, Some("none")));
        assert!(!action_handlers_register(Some("a"), "", 1));
        assert!(action_handlers_register(Some("a"), "default", 1));
        let sources = vec![("default".to_owned(), 1), ("mini".to_owned(), 2)];
        assert_eq!(winning_source(&sources), Some(&2));
        assert_eq!(
            offered_actions(&[
                &[("play", true), ("pause", false)],
                &[("play", true), ("stop", true)]
            ]),
            ["play", "stop"]
        );
    }

    #[test]
    fn handoff_and_dispatch() {
        assert!(ended_handoff_starts(true, true, true, "playing", None, "a"));
        assert!(!ended_handoff_starts(
            true,
            true,
            true,
            "playing",
            Some("a"),
            "a"
        ));
        assert!(!ended_handoff_starts(
            false, true, true, "playing", None, "a"
        ));
        assert!(android_shows_handoff(true, Some("none")));
        assert!(!android_shows_handoff(true, Some("paused")));
        assert_eq!(dispatch("bogus", true, false), Dispatch::Ignored);
        assert_eq!(dispatch("play", true, false), Dispatch::CallHandler);
        assert_eq!(dispatch("stop", false, true), Dispatch::ReapplyOwner);
        assert_eq!(dispatch("stop", false, false), Dispatch::Nothing);
        assert_eq!(
            toggle_action(Some("paused")),
            ToggleAction::PlayInBackground
        );
        assert_eq!(toggle_action(Some("none")), ToggleAction::Nothing);
    }

    #[test]
    fn roles_and_position_apply() {
        assert_eq!(role_activation(false, true, None, "a"), RoleChange::Refused);
        assert_eq!(role_activation(true, true, None, "a"), RoleChange::Take);
        assert_eq!(
            role_activation(true, false, Some("b"), "a"),
            RoleChange::Unchanged
        );
        assert!(role_keeps_loaded(true, Some("a"), "a"));
        assert_eq!(
            position_apply(true, false, false),
            PositionApply::PositionOnly
        );
        assert_eq!(position_apply(false, true, false), PositionApply::Owner);
        assert_eq!(position_apply(false, false, true), PositionApply::Nothing);
        assert_eq!(
            playback_transition("paused", Some("playing")),
            PlaybackTransition {
                started: true,
                changed: true
            }
        );
        let roles = MediaRoles {
            presented: Some("a"),
            owner: Some("a"),
            ..Default::default()
        };
        let cleanup = unregister_cleanup(roles, Some("a"), "a");
        assert!(cleanup.release_handoff && cleanup.clear_owner && cleanup.clear_presented);
        assert!(!cleanup.clear_mini_player);
    }
}
