//! Port of the pure logic in
//! `src/renderer/components/FtProfileChannelList/FtProfileChannelList.vue`.
//!
//! Caller boundary: rendering, the store getters and dispatches, the
//! locale collator, search filtering (`filterBySearch`), thumbnail URL
//! rewriting (`youtubeImageUrlToInvidious`), list pagination and
//! scrolling, toasts, translation, and mirroring to the YouTube account
//! stay with the caller. This module holds the subscription loading
//! order, the selection set, and the delete-prompt flow. There is no JS
//! unit test for this component; the tests below follow the source
//! branches.

use std::cmp::Ordering;

/// Default of the `query` prop.
pub const DEFAULT_QUERY: &str = "";
/// Page size handed to `useListPagination`; mounting every subscription
/// at once takes seconds on slower devices.
pub const PAGE_SIZE: usize = 100;
/// `DELTE_PROMPT_VALUES` in the source (sic): the prompt's option
/// values in order.
pub const DELETE_PROMPT_VALUES: [&str; 2] = ["delete", "cancel"];
/// Translation keys of the prompt's option names, in the same order.
pub const DELETE_PROMPT_NAME_KEYS: [&str; 2] = ["Yes, Delete", "Cancel"];
/// Icons of the prompt's options, in the same order.
pub const DELETE_PROMPT_ICONS: [[&str; 2]; 2] = [["fas", "trash"], ["fas", "xmark"]];
/// The first prompt option is destructive.
pub const DELETE_PROMPT_FIRST_DESTRUCTIVE: bool = true;
/// Toast shown when deleting with nothing selected.
pub const NO_SELECTION_TOAST_KEY: &str = "Profile.No channel(s) have been selected";
pub const NO_SELECTION_TOAST_ICON: [&str; 2] = ["fas", "circle-exclamation"];
/// Toast shown after a deletion.
pub const UPDATED_TOAST_KEY: &str = "Profile.Profile has been updated";
pub const UPDATED_TOAST_ICON: [&str; 2] = ["fas", "user-check"];

/// One subscription as the component reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: Option<String>,
    pub thumbnail: Option<String>,
}

/// The profile facts the delete flow reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSummary {
    pub id: String,
    /// Only the exact `true` counts; anything else is not separate.
    pub separate: bool,
    pub subscription_ids: Vec<String>,
}

/// Whether the selection controls show: the negation of the
/// hide-unsubscribe-button setting.
pub fn show_unsubscribe_button(hide_unsubscribe_button: bool) -> bool {
    !hide_unsubscribe_button
}

/// Whether the initial load runs: only when the profile's
/// subscriptions are not `undefined`.
pub fn initial_load_runs(subscriptions_defined: bool) -> bool {
    subscriptions_defined
}

/// `loadSubscriptions`: copy each channel, sort by name with the
/// caller's collator, and rewrite thumbnails only on the Invidious
/// backend. The collator receives the name as JavaScript stringifies
/// it, so a missing name compares as `"undefined"`. The sort is
/// stable, as in JavaScript.
pub fn load_subscriptions(
    channels: &[Channel],
    backend_preference: &str,
    compare: impl Fn(&str, &str) -> Ordering,
    rewrite_thumbnail: impl Fn(Option<&str>) -> Option<String>,
) -> Vec<Channel> {
    let mut loaded: Vec<Channel> = channels.to_vec();
    loaded.sort_by(|a, b| {
        compare(
            a.name.as_deref().unwrap_or("undefined"),
            b.name.as_deref().unwrap_or("undefined"),
        )
    });
    if backend_preference == "invidious" {
        for channel in &mut loaded {
            channel.thumbnail = rewrite_thumbnail(channel.thumbnail.as_deref());
        }
    }
    loaded
}

/// Whether the "no matching channels" line shows: the search hid
/// everything while subscriptions exist.
pub fn no_results_shown(visible_count: usize, total_count: usize) -> bool {
    visible_count == 0 && total_count > 0
}

/// Whether the load-more wrapper shows.
pub fn load_more_shown(has_more: bool) -> bool {
    has_more
}

/// The displayed slice of the visible channels: the first
/// `displayed_count` of them, clamped to what exists.
pub fn displayed(visible: &[Channel], displayed_count: usize) -> &[Channel] {
    &visible[..displayed_count.min(visible.len())]
}

/// The selection: a set of channel ids in insertion order, as the
/// source's reactive `Set` keeps them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    ids: Vec<String>,
}

impl Selection {
    pub fn new() -> Self {
        Self { ids: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn contains(&self, channel_id: &str) -> bool {
        self.ids.iter().any(|id| id == channel_id)
    }

    /// The selected ids in insertion order, as spreading the set gives.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// `handleChannelToggle`.
    pub fn toggle(&mut self, channel_id: &str) {
        if let Some(position) = self.ids.iter().position(|id| id == channel_id) {
            self.ids.remove(position);
        } else {
            self.ids.push(channel_id.to_string());
        }
    }

    /// `selectAll`: adds the visible channels. Selections outside the
    /// search results stay, so channels can be gathered across
    /// searches; already-selected ids keep their place.
    pub fn select_all(&mut self, visible: &[Channel]) {
        for channel in visible {
            if !self.contains(&channel.id) {
                self.ids.push(channel.id.clone());
            }
        }
    }

    /// `selectNone`.
    pub fn select_none(&mut self) {
        self.ids.clear();
    }

    /// `allVisibleSelected`: every visible channel is selected. True
    /// for an empty visible list, as `every` is.
    pub fn all_visible_selected(&self, visible: &[Channel]) -> bool {
        visible.iter().all(|channel| self.contains(&channel.id))
    }

    /// Whether the select-all button is disabled.
    pub fn select_all_disabled(&self, visible: &[Channel]) -> bool {
        self.all_visible_selected(visible)
    }

    /// Whether the select-none and delete buttons are disabled.
    pub fn selection_actions_disabled(&self) -> bool {
        self.is_empty()
    }

    /// The profile watcher after a reload of the same profile: feed
    /// refreshes update names and thumbnails, so only channels that
    /// are gone drop out of the selection.
    pub fn prune_to(&mut self, channels: &[Channel]) {
        self.ids
            .retain(|id| channels.iter().any(|channel| &channel.id == id));
    }

    /// The profile watcher when the profile itself changed: the whole
    /// selection clears. Returns whether it cleared.
    pub fn profile_changed(&mut self, new_profile_id: &str, old_profile_id: &str) -> bool {
        if new_profile_id != old_profile_id {
            self.select_none();
            true
        } else {
            false
        }
    }
}

/// The translation key of the selected-count line; the caller feeds it
/// the selection size.
pub const SELECTED_TEXT_KEY: &str = "Profile.{number} selected";

/// The delete prompt's message key: deleting from the primary profile
/// warns that the channels go from every profile they are found in.
pub fn delete_prompt_message_key(is_main_profile: bool) -> &'static str {
    if is_main_profile {
        "Profile[\"This is your primary profile.  Are you sure you want to delete the selected channels?  The same channels will be deleted in any profile they are found in.\"]"
    } else {
        "Profile[\"Are you sure you want to delete the selected channels?  This will not delete the channel from any other profile.\"]"
    }
}

/// What pressing the delete button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteRequest {
    /// Nothing selected: toast instead of prompting.
    ToastNoSelection,
    ShowPrompt,
}

/// `displayDeletePrompt`.
pub fn display_delete_prompt(selected_count: usize) -> DeleteRequest {
    if selected_count == 0 {
        DeleteRequest::ToastNoSelection
    } else {
        DeleteRequest::ShowPrompt
    }
}

/// What a delete-prompt answer does. The prompt closes either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteOutcome {
    pub close_prompt: bool,
    /// Present only when the answer was `delete`.
    pub plan: Option<DeletePlan>,
}

/// The deletion the caller dispatches: pull the selected channels from
/// the listed profiles, mirror to YouTube for the primary profile,
/// toast, and clear the selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletePlan {
    pub channel_ids: Vec<String>,
    pub profile_ids: Vec<String>,
    pub mirror_youtube: bool,
    pub toast_key: &'static str,
    pub toast_icon: [&'static str; 2],
}

/// `handleDeletePromptClick`. For the primary profile the channels are
/// pulled from every non-separate profile that contains any of them;
/// for another profile only from that profile, separate or not. Any
/// answer other than `delete` (including dismissal) only closes.
pub fn handle_delete_prompt_click(
    value: Option<&str>,
    is_main_profile: bool,
    current_profile_id: &str,
    selection: &Selection,
    profiles: &[ProfileSummary],
) -> DeleteOutcome {
    if value != Some("delete") {
        return DeleteOutcome {
            close_prompt: true,
            plan: None,
        };
    }
    let profile_ids = if is_main_profile {
        profiles
            .iter()
            .filter(|profile| {
                !profile.separate
                    && profile
                        .subscription_ids
                        .iter()
                        .any(|id| selection.contains(id))
            })
            .map(|profile| profile.id.clone())
            .collect()
    } else {
        vec![current_profile_id.to_string()]
    };
    DeleteOutcome {
        close_prompt: true,
        plan: Some(DeletePlan {
            channel_ids: selection.ids().to_vec(),
            profile_ids,
            mirror_youtube: is_main_profile,
            toast_key: UPDATED_TOAST_KEY,
            toast_icon: UPDATED_TOAST_ICON,
        }),
    }
}

/// The subscriptions left after a deletion: the selected channels are
/// filtered out of the local list at once.
pub fn subscriptions_after_delete(
    subscriptions: &[Channel],
    selection: &Selection,
) -> Vec<Channel> {
    subscriptions
        .iter()
        .filter(|channel| !selection.contains(&channel.id))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, name: Option<&str>) -> Channel {
        Channel {
            id: id.to_string(),
            name: name.map(str::to_string),
            thumbnail: Some(format!("https://img/{id}")),
        }
    }

    fn channels() -> Vec<Channel> {
        vec![
            channel("b", Some("beta")),
            channel("a", Some("Alpha")),
            channel("c", None),
        ]
    }

    #[test]
    fn loading_sorts_by_name_and_keeps_thumbnails_locally() {
        let loaded = load_subscriptions(
            &channels(),
            "local",
            |a, b| a.to_lowercase().cmp(&b.to_lowercase()),
            |_| panic!("no rewrite on the local backend"),
        );
        // "undefined" sorts after "beta" with this collator.
        let ids: Vec<&str> = loaded.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b", "c"]);
        assert_eq!(loaded[0].thumbnail.as_deref(), Some("https://img/a"));
    }

    #[test]
    fn loading_rewrites_thumbnails_only_for_invidious() {
        let loaded = load_subscriptions(
            &channels(),
            "invidious",
            |a, b| a.cmp(b),
            |url| url.map(|u| u.replace("https://img", "https://inv")),
        );
        assert!(loaded.iter().all(|c| c
            .thumbnail
            .as_deref()
            .is_some_and(|u| u.starts_with("https://inv"))));
        // Any other backend value leaves thumbnails alone.
        let loaded = load_subscriptions(&channels(), "", |a, b| a.cmp(b), |_| None);
        assert!(loaded.iter().all(|c| c.thumbnail.is_some()));
    }

    #[test]
    fn sort_is_stable_for_equal_names() {
        let input = vec![channel("1", Some("same")), channel("2", Some("same"))];
        let loaded = load_subscriptions(
            &input,
            "local",
            |a, b| a.cmp(b),
            |url| url.map(str::to_string),
        );
        assert_eq!(loaded[0].id, "1");
        assert_eq!(loaded[1].id, "2");
    }

    #[test]
    fn visibility_rules() {
        assert!(show_unsubscribe_button(false));
        assert!(!show_unsubscribe_button(true));
        assert!(initial_load_runs(true));
        assert!(!initial_load_runs(false));
        assert!(no_results_shown(0, 3));
        assert!(!no_results_shown(0, 0));
        assert!(!no_results_shown(1, 3));
        assert!(load_more_shown(true));
        assert!(!load_more_shown(false));
        assert_eq!(PAGE_SIZE, 100);
        assert_eq!(DEFAULT_QUERY, "");
    }

    #[test]
    fn displayed_slice_clamps() {
        let visible = channels();
        assert_eq!(displayed(&visible, 2).len(), 2);
        assert_eq!(displayed(&visible, 99).len(), 3);
        assert!(displayed(&visible, 0).is_empty());
    }

    #[test]
    fn toggle_adds_and_removes_in_insertion_order() {
        let mut selection = Selection::new();
        selection.toggle("b");
        selection.toggle("a");
        assert_eq!(selection.ids(), ["b", "a"]);
        assert!(selection.contains("a"));
        selection.toggle("b");
        assert_eq!(selection.ids(), ["a"]);
        selection.toggle("b");
        assert_eq!(selection.ids(), ["a", "b"]);
        assert_eq!(selection.len(), 2);
        assert!(!selection.is_empty());
    }

    #[test]
    fn select_all_keeps_selections_outside_the_search() {
        let mut selection = Selection::new();
        selection.toggle("outside");
        selection.select_all(&channels()[..2]);
        assert_eq!(selection.ids(), ["outside", "b", "a"]);
        // Selecting again adds nothing and keeps the order.
        selection.select_all(&channels()[..2]);
        assert_eq!(selection.ids(), ["outside", "b", "a"]);
        selection.select_none();
        assert!(selection.is_empty());
    }

    #[test]
    fn all_visible_selected_is_true_when_nothing_is_visible() {
        let selection = Selection::new();
        assert!(selection.all_visible_selected(&[]));
        assert!(selection.select_all_disabled(&[]));
        assert!(!selection.all_visible_selected(&channels()));
        let mut selection = Selection::new();
        selection.select_all(&channels());
        assert!(selection.all_visible_selected(&channels()));
        assert!(!selection.selection_actions_disabled());
        assert!(Selection::new().selection_actions_disabled());
    }

    #[test]
    fn profile_watch_prunes_or_clears() {
        let mut selection = Selection::new();
        selection.toggle("a");
        selection.toggle("gone");
        assert!(!selection.profile_changed("p1", "p1"));
        selection.prune_to(&channels());
        assert_eq!(selection.ids(), ["a"]);
        assert!(selection.profile_changed("p2", "p1"));
        assert!(selection.is_empty());
    }

    #[test]
    fn delete_button_toasts_when_nothing_is_selected() {
        assert_eq!(display_delete_prompt(0), DeleteRequest::ToastNoSelection);
        assert_eq!(display_delete_prompt(1), DeleteRequest::ShowPrompt);
        assert_eq!(DELETE_PROMPT_VALUES, ["delete", "cancel"]);
        assert_eq!(DELETE_PROMPT_NAME_KEYS, ["Yes, Delete", "Cancel"]);
    }

    #[test]
    fn delete_prompt_message_depends_on_the_profile() {
        assert!(delete_prompt_message_key(true).contains("primary profile"));
        assert!(delete_prompt_message_key(false).contains("any other profile"));
    }

    fn profiles() -> Vec<ProfileSummary> {
        vec![
            ProfileSummary {
                id: "main".to_string(),
                separate: false,
                subscription_ids: vec!["a".to_string(), "b".to_string()],
            },
            ProfileSummary {
                id: "other".to_string(),
                separate: false,
                subscription_ids: vec!["b".to_string()],
            },
            ProfileSummary {
                id: "separate".to_string(),
                separate: true,
                subscription_ids: vec!["a".to_string(), "b".to_string()],
            },
            ProfileSummary {
                id: "untouched".to_string(),
                separate: false,
                subscription_ids: vec!["z".to_string()],
            },
        ]
    }

    #[test]
    fn deleting_from_main_pulls_from_non_separate_profiles() {
        let mut selection = Selection::new();
        selection.toggle("b");
        selection.toggle("a");
        let outcome =
            handle_delete_prompt_click(Some("delete"), true, "main", &selection, &profiles());
        assert!(outcome.close_prompt);
        let plan = outcome.plan.expect("delete plan");
        assert_eq!(plan.channel_ids, ["b", "a"]);
        assert_eq!(plan.profile_ids, ["main", "other"]);
        assert!(plan.mirror_youtube);
        assert_eq!(plan.toast_key, UPDATED_TOAST_KEY);
    }

    #[test]
    fn deleting_from_another_profile_stays_local() {
        let mut selection = Selection::new();
        selection.toggle("a");
        let outcome =
            handle_delete_prompt_click(Some("delete"), false, "separate", &selection, &profiles());
        let plan = outcome.plan.expect("delete plan");
        assert_eq!(plan.profile_ids, ["separate"]);
        assert!(!plan.mirror_youtube);
    }

    #[test]
    fn cancel_and_dismissal_only_close_the_prompt() {
        let mut selection = Selection::new();
        selection.toggle("a");
        for value in [Some("cancel"), None, Some("")] {
            let outcome = handle_delete_prompt_click(value, true, "main", &selection, &profiles());
            assert!(outcome.close_prompt);
            assert!(outcome.plan.is_none());
        }
    }

    #[test]
    fn local_list_drops_deleted_channels_at_once() {
        let mut selection = Selection::new();
        selection.toggle("b");
        let left = subscriptions_after_delete(&channels(), &selection);
        let ids: Vec<&str> = left.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }
}
