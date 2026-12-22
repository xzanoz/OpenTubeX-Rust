//! Port of the pure decisions in
//! `src/renderer/components/FtListVideoLazy.vue`.
//!
//! Caller boundary: rendering, the store getters, the
//! `isVideoHiddenByPreferences` check itself, and the
//! first-visible observer stay with the caller; this module decides
//! which preference sets each of its two calls receives and how the
//! lazy visibility state moves. There is no JavaScript unit test for
//! this component; the tests below follow the source branches.

/// Which version of a preference set a hidden-check call receives:
/// the real set, or an empty one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetChoice {
    Real,
    Empty,
}

/// The sets one `isVideoHiddenByPreferences` call receives. Fields
/// the original call omits are `None`: the blurred check passes no
/// AI-slop set and no members-only set at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenCheckSets {
    pub hidden_channel_names: SetChoice,
    pub hidden_video_ids: SetChoice,
    pub ai_slop_channels: Option<SetChoice>,
    pub forbidden_titles: SetChoice,
    /// Both calls pass `hideChannelsBasedOnText: false`.
    pub hide_channels_based_on_text: bool,
    pub members_only_channel_ids: Option<SetChoice>,
}

/// The inputs the set choices read. Hidden channels, hidden videos,
/// and AI-slop channels apply only where the caller enables the
/// channels-hidden preference; forbidden titles only where the
/// caller keeps them on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreferenceInputs {
    pub use_channels_hidden_preference: bool,
    pub hide_forbidden_titles: bool,
    pub blur_blocked_items: bool,
}

fn gated(enabled: bool) -> SetChoice {
    if enabled {
        SetChoice::Real
    } else {
        SetChoice::Empty
    }
}

/// The sets for deciding whether the item should be visible at all.
/// When blocked items are blurred instead of removed, the channel,
/// video, and title sets are emptied so matches stay in the list;
/// the AI-slop set is not emptied, so AI-slop channels still remove
/// the item, and the members-only set always applies.
pub fn visibility_check_sets(inputs: PreferenceInputs) -> HiddenCheckSets {
    let blur = inputs.blur_blocked_items;
    HiddenCheckSets {
        hidden_channel_names: gated(inputs.use_channels_hidden_preference && !blur),
        hidden_video_ids: gated(inputs.use_channels_hidden_preference && !blur),
        ai_slop_channels: Some(gated(inputs.use_channels_hidden_preference)),
        forbidden_titles: gated(inputs.hide_forbidden_titles && !blur),
        hide_channels_based_on_text: false,
        members_only_channel_ids: Some(SetChoice::Real),
    }
}

/// The sets for deciding whether a kept item is blurred as blocked:
/// the real gated sets, but no AI-slop or members-only set, so
/// those matches are never merely blurred. The caller only asks
/// while blurring is on.
pub fn blocked_check_sets(inputs: PreferenceInputs) -> HiddenCheckSets {
    HiddenCheckSets {
        hidden_channel_names: gated(inputs.use_channels_hidden_preference),
        hidden_video_ids: gated(inputs.use_channels_hidden_preference),
        ai_slop_channels: None,
        forbidden_titles: gated(inputs.hide_forbidden_titles),
        hide_channels_based_on_text: false,
        members_only_channel_ids: None,
    }
}

/// Whether the item is marked blocked for blurring: only while
/// blurring is on and the blocked check matched.
pub fn is_blocked(blur_blocked_items: bool, blocked_check_matched: bool) -> bool {
    blur_blocked_items && blocked_check_matched
}

/// The item may offer hiding its channel exactly where the
/// channels-hidden preference applies.
pub fn can_hide_video(use_channels_hidden_preference: bool) -> bool {
    use_channels_hidden_preference
}

/// The lazy visibility state: whether the item is mounted, its
/// display style, and whether the observer has loaded it once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LazyVisibility {
    pub visible: bool,
    pub display: &'static str,
    pub loaded_by_observer: bool,
}

/// The starting state: mounted only when it starts visible and is
/// allowed to be, displayed whenever it is allowed.
pub fn initial_visibility(initial_visible_state: bool, should_be_visible: bool) -> LazyVisibility {
    LazyVisibility {
        visible: initial_visible_state && should_be_visible,
        display: if should_be_visible { "block" } else { "none" },
        loaded_by_observer: false,
    }
}

/// Reacting to the initial state or the allowance changing: a
/// disallowed item unmounts and hides; an allowed one displays and
/// mounts when it starts visible or the observer already loaded it.
pub fn watched_visibility(
    state: LazyVisibility,
    initial_visible_state: bool,
    should_be_visible: bool,
) -> LazyVisibility {
    if !should_be_visible {
        return LazyVisibility {
            visible: false,
            display: "none",
            ..state
        };
    }
    LazyVisibility {
        visible: initial_visible_state || state.loaded_by_observer,
        display: "block",
        ..state
    }
}

/// The observer reporting the item first visible: an allowed item
/// loads and mounts (its display is left as it was); a disallowed
/// one only hides, without mounting or marking itself loaded.
pub fn first_visible(state: LazyVisibility, should_be_visible: bool) -> LazyVisibility {
    if should_be_visible {
        LazyVisibility {
            visible: true,
            loaded_by_observer: true,
            ..state
        }
    } else {
        LazyVisibility {
            display: "none",
            ..state
        }
    }
}

/// The first-visible directive's binding: disabled once the item is
/// mounted, the handler until then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstVisibleBinding {
    Disabled,
    Handler,
}

pub fn first_visible_binding(visible: bool) -> FirstVisibleBinding {
    if visible {
        FirstVisibleBinding::Disabled
    } else {
        FirstVisibleBinding::Handler
    }
}

/// The playlist moves the item forwards, carrying the video and
/// playlist-item IDs through unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistMove {
    ToTop,
    ToBottom,
    Up,
    Down,
    Remove,
}

pub fn move_event<'a>(
    movement: PlaylistMove,
    video_id: &'a str,
    playlist_item_id: &'a str,
) -> (&'static str, &'a str, &'a str) {
    let name = match movement {
        PlaylistMove::ToTop => "move-video-to-the-top",
        PlaylistMove::ToBottom => "move-video-to-the-bottom",
        PlaylistMove::Up => "move-video-up",
        PlaylistMove::Down => "move-video-down",
        PlaylistMove::Remove => "remove-from-playlist",
    };
    (name, video_id, playlist_item_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(use_preference: bool, hide_titles: bool, blur: bool) -> PreferenceInputs {
        PreferenceInputs {
            use_channels_hidden_preference: use_preference,
            hide_forbidden_titles: hide_titles,
            blur_blocked_items: blur,
        }
    }

    #[test]
    fn visibility_sets_gate_on_the_preferences() {
        let sets = visibility_check_sets(inputs(true, true, false));
        assert_eq!(sets.hidden_channel_names, SetChoice::Real);
        assert_eq!(sets.hidden_video_ids, SetChoice::Real);
        assert_eq!(sets.ai_slop_channels, Some(SetChoice::Real));
        assert_eq!(sets.forbidden_titles, SetChoice::Real);
        assert_eq!(sets.members_only_channel_ids, Some(SetChoice::Real));
        assert!(!sets.hide_channels_based_on_text);

        let sets = visibility_check_sets(inputs(false, false, false));
        assert_eq!(sets.hidden_channel_names, SetChoice::Empty);
        assert_eq!(sets.hidden_video_ids, SetChoice::Empty);
        assert_eq!(sets.ai_slop_channels, Some(SetChoice::Empty));
        assert_eq!(sets.forbidden_titles, SetChoice::Empty);
        // Members-only applies even where the preference is off.
        assert_eq!(sets.members_only_channel_ids, Some(SetChoice::Real));
    }

    #[test]
    fn blurring_empties_visibility_sets_but_not_ai_slop() {
        let sets = visibility_check_sets(inputs(true, true, true));
        assert_eq!(sets.hidden_channel_names, SetChoice::Empty);
        assert_eq!(sets.hidden_video_ids, SetChoice::Empty);
        assert_eq!(sets.forbidden_titles, SetChoice::Empty);
        assert_eq!(sets.ai_slop_channels, Some(SetChoice::Real));
        assert_eq!(sets.members_only_channel_ids, Some(SetChoice::Real));
    }

    #[test]
    fn blocked_sets_omit_ai_slop_and_members_only() {
        let sets = blocked_check_sets(inputs(true, true, true));
        assert_eq!(sets.hidden_channel_names, SetChoice::Real);
        assert_eq!(sets.hidden_video_ids, SetChoice::Real);
        assert_eq!(sets.forbidden_titles, SetChoice::Real);
        assert_eq!(sets.ai_slop_channels, None);
        assert_eq!(sets.members_only_channel_ids, None);

        let sets = blocked_check_sets(inputs(false, false, true));
        assert_eq!(sets.hidden_channel_names, SetChoice::Empty);
        assert_eq!(sets.forbidden_titles, SetChoice::Empty);
    }

    #[test]
    fn blocked_marking_and_hiding_follow_the_flags() {
        assert!(is_blocked(true, true));
        assert!(!is_blocked(true, false));
        assert!(!is_blocked(false, true));
        assert!(can_hide_video(true));
        assert!(!can_hide_video(false));
    }

    #[test]
    fn initial_visibility_needs_both_flags_to_mount() {
        assert_eq!(
            initial_visibility(true, true),
            LazyVisibility {
                visible: true,
                display: "block",
                loaded_by_observer: false,
            }
        );
        assert_eq!(initial_visibility(false, true).display, "block");
        assert!(!initial_visibility(false, true).visible);
        assert_eq!(initial_visibility(true, false).display, "none");
        assert!(!initial_visibility(true, false).visible);
    }

    #[test]
    fn watching_unmounts_disallowed_and_restores_loaded() {
        let loaded = first_visible(initial_visibility(false, true), true);
        assert!(loaded.visible);
        assert!(loaded.loaded_by_observer);

        let hidden = watched_visibility(loaded, false, false);
        assert!(!hidden.visible);
        assert_eq!(hidden.display, "none");
        // Loaded once, it remounts when allowed again even though it
        // does not start visible.
        let restored = watched_visibility(hidden, false, true);
        assert!(restored.visible);
        assert_eq!(restored.display, "block");

        let unloaded = watched_visibility(initial_visibility(false, true), false, true);
        assert!(!unloaded.visible);
        assert_eq!(unloaded.display, "block");
        assert!(watched_visibility(unloaded, true, true).visible);
    }

    #[test]
    fn first_visible_on_a_disallowed_item_only_hides_it() {
        let state = first_visible(initial_visibility(true, false), false);
        assert_eq!(state.display, "none");
        assert!(!state.visible);
        assert!(!state.loaded_by_observer);
    }

    #[test]
    fn directive_binding_and_move_events() {
        assert_eq!(first_visible_binding(true), FirstVisibleBinding::Disabled);
        assert_eq!(first_visible_binding(false), FirstVisibleBinding::Handler);
        assert_eq!(
            move_event(PlaylistMove::ToTop, "video", "item"),
            ("move-video-to-the-top", "video", "item")
        );
        assert_eq!(
            move_event(PlaylistMove::Remove, "video", "item").0,
            "remove-from-playlist"
        );
        assert_eq!(move_event(PlaylistMove::Up, "v", "i").0, "move-video-up");
        assert_eq!(
            move_event(PlaylistMove::Down, "v", "i").0,
            "move-video-down"
        );
        assert_eq!(
            move_event(PlaylistMove::ToBottom, "v", "i").0,
            "move-video-to-the-bottom"
        );
    }
}
