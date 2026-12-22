//! Port of
//! `src/renderer/components/FtSubscriptionGroupChips/FtSubscriptionGroupChips.vue`.
//!
//! Caller boundary: rendering the chips, i18n, the Vuex store (reading the
//! subscription group list and dispatching `setChannelsInSubscriptionGroup`),
//! `getGroupIconProp` from `helpers/groups`, toasts, and emitting
//! `new-group`/`changed` stay with the caller. This module keeps the pure
//! logic: each group's tri-state for the given channels, which icon a chip
//! shows, and what toggling a group requests. There is no JS unit test for
//! this component; the tests below follow the source branches.

/// Whether all, some, or none of the channels are in a group: the JS
/// `true | 'mixed' | false` behind `aria-checked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupState {
    All,
    Mixed,
    None,
}

impl GroupState {
    /// The `aria-checked` value as Vue renders it.
    pub fn aria_checked(self) -> &'static str {
        match self {
            Self::All => "true",
            Self::Mixed => "mixed",
            Self::None => "false",
        }
    }
}

/// The `groupStates` computed for one group: count how many of the given
/// channels are members. Duplicates in `channel_ids` count per occurrence,
/// matching the JS `filter(...).length`; an empty channel list is `None`
/// (count 0 wins before the all-included check).
pub fn group_state<T: PartialEq>(member_ids: &[T], channel_ids: &[T]) -> GroupState {
    let count = channel_ids
        .iter()
        .filter(|channel_id| member_ids.contains(channel_id))
        .count();
    if count == 0 {
        GroupState::None
    } else if count == channel_ids.len() {
        GroupState::All
    } else {
        GroupState::Mixed
    }
}

/// Which icon a chip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupChipIcon {
    /// All channels in: `['fas', 'check']`.
    Check,
    /// Some channels in: `['fas', 'minus']`.
    Minus,
    /// None in: the group's own icon via `getGroupIconProp` (caller).
    GroupIcon,
    /// None in and the group has no icon: no icon element at all.
    Hidden,
}

/// `stateIcon` plus the template's `v-if`: the icon renders when the state
/// is not `false` or the group has an icon.
pub fn group_chip_icon(state: GroupState, group_has_icon: bool) -> GroupChipIcon {
    match state {
        GroupState::All => GroupChipIcon::Check,
        GroupState::Mixed => GroupChipIcon::Minus,
        GroupState::None if group_has_icon => GroupChipIcon::GroupIcon,
        GroupState::None => GroupChipIcon::Hidden,
    }
}

impl GroupChipIcon {
    /// The fixed Font Awesome pair for the check/minus states; the group
    /// icon and the hidden state have none here.
    pub fn fixed_icon(self) -> Option<[&'static str; 2]> {
        match self {
            Self::Check => Some(["fas", "check"]),
            Self::Minus => Some(["fas", "minus"]),
            Self::GroupIcon | Self::Hidden => None,
        }
    }
}

/// `toggleGroup`: adds every channel to the group, or removes them when
/// all are already in it. Returns the `included` flag for the store
/// dispatch; the caller emits `changed` when the save succeeds and shows
/// the failure toast otherwise.
pub fn toggle_included(state: GroupState) -> bool {
    state != GroupState::All
}

/// The new-group chip's icon, as the template's `['fas', 'plus']`.
pub const NEW_GROUP_ICON: [&str; 2] = ["fas", "plus"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_counts_membership() {
        let members = ["a", "b", "c"];
        assert_eq!(group_state(&members, &["a", "c"]), GroupState::All);
        assert_eq!(group_state(&members, &["a", "x"]), GroupState::Mixed);
        assert_eq!(group_state(&members, &["x", "y"]), GroupState::None);
        assert_eq!(group_state::<&str>(&[], &["a"]), GroupState::None);
    }

    #[test]
    fn empty_channel_list_is_none_not_all() {
        assert_eq!(group_state(&["a"], &[]), GroupState::None);
        assert_eq!(group_state::<&str>(&[], &[]), GroupState::None);
    }

    #[test]
    fn duplicate_channels_count_per_occurrence() {
        // JS filters the prop list, so a repeated member still counts twice
        // and a repeated non-member keeps the state mixed.
        assert_eq!(group_state(&["a"], &["a", "a"]), GroupState::All);
        assert_eq!(group_state(&["a"], &["a", "x", "x"]), GroupState::Mixed);
    }

    #[test]
    fn aria_checked_values() {
        assert_eq!(GroupState::All.aria_checked(), "true");
        assert_eq!(GroupState::Mixed.aria_checked(), "mixed");
        assert_eq!(GroupState::None.aria_checked(), "false");
    }

    #[test]
    fn chip_icon_branches() {
        assert_eq!(
            group_chip_icon(GroupState::All, false),
            GroupChipIcon::Check
        );
        assert_eq!(
            group_chip_icon(GroupState::Mixed, false),
            GroupChipIcon::Minus
        );
        assert_eq!(
            group_chip_icon(GroupState::None, true),
            GroupChipIcon::GroupIcon
        );
        assert_eq!(
            group_chip_icon(GroupState::None, false),
            GroupChipIcon::Hidden
        );
        // A group icon never overrides the check/minus states.
        assert_eq!(group_chip_icon(GroupState::All, true), GroupChipIcon::Check);
    }

    #[test]
    fn fixed_icons_match_template() {
        assert_eq!(GroupChipIcon::Check.fixed_icon(), Some(["fas", "check"]));
        assert_eq!(GroupChipIcon::Minus.fixed_icon(), Some(["fas", "minus"]));
        assert_eq!(GroupChipIcon::GroupIcon.fixed_icon(), None);
        assert_eq!(GroupChipIcon::Hidden.fixed_icon(), None);
        assert_eq!(NEW_GROUP_ICON, ["fas", "plus"]);
    }

    #[test]
    fn toggle_adds_unless_all_included() {
        assert!(!toggle_included(GroupState::All));
        assert!(toggle_included(GroupState::Mixed));
        assert!(toggle_included(GroupState::None));
    }
}
