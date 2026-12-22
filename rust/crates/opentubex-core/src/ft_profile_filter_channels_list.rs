//! Port of the pure logic in
//! `src/renderer/components/FtProfileFilterChannelsList/FtProfileFilterChannelsList.vue`.
//!
//! Caller boundary: rendering, the store getters and dispatches, the
//! locale collator, search filtering (`filterBySearch`), profile-name
//! translation, thumbnail URL rewriting (`youtubeImageUrlToInvidious`),
//! list pagination and scrolling, deep copying, and toasts stay with
//! the caller. This module holds the profile filter list, the channel
//! loading order, the selection set, and the add-to-profile flow. There
//! is no JS unit test for this component; the tests below follow the
//! source branches.

use std::cmp::Ordering;

/// Default of the `query` prop.
pub const DEFAULT_QUERY: &str = "";
/// Page size handed to `useListPagination`.
pub const PAGE_SIZE: usize = 100;
/// Initial value of the `filteredProfileIndex` ref.
pub const DEFAULT_FILTERED_PROFILE_INDEX: i64 = 0;
/// Toast shown when adding with nothing selected.
pub const NO_SELECTION_TOAST_KEY: &str = "Profile.No channel(s) have been selected";
pub const NO_SELECTION_TOAST_ICON: [&str; 2] = ["fas", "circle-exclamation"];
/// Toast shown after adding.
pub const UPDATED_TOAST_KEY: &str = "Profile.Profile has been updated";
pub const UPDATED_TOAST_ICON: [&str; 2] = ["fas", "user-check"];
/// The translation key of the selected-count line; the caller feeds it
/// the selection size.
pub const SELECTED_TEXT_KEY: &str = "Profile.{number} selected";

/// One subscription as the component reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: Option<String>,
    pub thumbnail: Option<String>,
}

/// The profile facts the filter list reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    /// Only the exact `true` counts; anything else is not separate.
    pub separate: bool,
}

/// Whether the selection controls show: the negation of the
/// hide-unsubscribe-button setting.
pub fn show_unsubscribe_button(hide_unsubscribe_button: bool) -> bool {
    !hide_unsubscribe_button
}

/// Whether the initial channel load runs: only when the profile's
/// subscriptions are not `undefined`.
pub fn initial_load_runs(subscriptions_defined: bool) -> bool {
    subscriptions_defined
}

/// `fillProfileList`: every profile but the current one and the
/// separate ones, whose channels stay their own and can't be added to
/// the others. Returns the parallel id and translated-name lists the
/// select binds.
pub fn fill_profile_list(
    profiles: &[ProfileSummary],
    current_profile_id: &str,
    translate_name: impl Fn(&ProfileSummary) -> String,
) -> (Vec<String>, Vec<String>) {
    let offered: Vec<&ProfileSummary> = profiles
        .iter()
        .filter(|profile| profile.id != current_profile_id && !profile.separate)
        .collect();
    (
        offered.iter().map(|profile| profile.id.clone()).collect(),
        offered
            .iter()
            .map(|profile| translate_name(profile))
            .collect(),
    )
}

/// The select's value: the profile id at the filtered index, or none
/// when the index is out of range (JavaScript reads `undefined`).
pub fn selected_profile_id(profile_ids: &[String], filtered_index: i64) -> Option<&str> {
    usize::try_from(filtered_index)
        .ok()
        .and_then(|index| profile_ids.get(index))
        .map(String::as_str)
}

/// `handleProfileFilterChange`'s index half: `indexOf`, so an unknown
/// id yields -1 exactly as in JavaScript. The caller also clears the
/// selection, which `Selection::filter_changed` does.
pub fn profile_filter_index(profile_ids: &[String], profile_id: &str) -> i64 {
    profile_ids
        .iter()
        .position(|id| id == profile_id)
        .map_or(-1, |index| index as i64)
}

/// `loadChannels`: the filtered profile's channels minus the ones the
/// current profile already subscribes to, copied, sorted by name with
/// the caller's collator, thumbnails rewritten only on the Invidious
/// backend. The collator receives the name as JavaScript stringifies
/// it, so a missing name compares as `"undefined"`. The sort is
/// stable, as in JavaScript.
pub fn load_channels(
    source_channels: &[Channel],
    current_subscription_ids: &[String],
    backend_preference: &str,
    compare: impl Fn(&str, &str) -> Ordering,
    rewrite_thumbnail: impl Fn(Option<&str>) -> Option<String>,
) -> Vec<Channel> {
    let mut loaded: Vec<Channel> = source_channels
        .iter()
        .filter(|channel| !current_subscription_ids.contains(&channel.id))
        .cloned()
        .collect();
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
/// everything while channels exist.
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
    /// searches; already-selected ids keep their place. Unlike the
    /// subscription list, this component's buttons are never disabled.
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

    /// `handleProfileFilterChange`'s selection half: switching the
    /// filtered profile clears the selection before the index moves.
    pub fn filter_changed(&mut self) {
        self.select_none();
    }
}

/// What pressing the add button does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
    /// Nothing selected: toast, and the selection stays.
    ToastNoSelection,
    /// Push each listed channel to the current profile, toast, and
    /// clear the selection. The channels keep the filtered profile's
    /// subscription order, not the selection order, as the source
    /// filters the subscriptions by the selected set.
    Add {
        channels: Vec<Channel>,
        profile_ids: Vec<String>,
        toast_key: &'static str,
        toast_icon: [&'static str; 2],
    },
}

/// `addChannelsToProfile`. The caller deep-copies each channel before
/// dispatching, so channels changed elsewhere stay.
pub fn add_channels_to_profile(
    selection: &Selection,
    filtered_profile_subscriptions: &[Channel],
    current_profile_id: &str,
) -> AddOutcome {
    if selection.is_empty() {
        return AddOutcome::ToastNoSelection;
    }
    AddOutcome::Add {
        channels: filtered_profile_subscriptions
            .iter()
            .filter(|channel| selection.contains(&channel.id))
            .cloned()
            .collect(),
        profile_ids: vec![current_profile_id.to_string()],
        toast_key: UPDATED_TOAST_KEY,
        toast_icon: UPDATED_TOAST_ICON,
    }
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

    fn profile(id: &str, separate: bool) -> ProfileSummary {
        ProfileSummary {
            id: id.to_string(),
            name: format!("name-{id}"),
            separate,
        }
    }

    #[test]
    fn filter_list_skips_current_and_separate_profiles() {
        let profiles = vec![
            profile("main", false),
            profile("other", false),
            profile("separate", true),
            profile("third", false),
        ];
        let (ids, names) = fill_profile_list(&profiles, "main", |p| format!("t:{}", p.name));
        assert_eq!(ids, ["other", "third"]);
        assert_eq!(names, ["t:name-other", "t:name-third"]);
        // Filtering from a separate profile still offers the rest.
        let (ids, _) = fill_profile_list(&profiles, "separate", |p| p.name.clone());
        assert_eq!(ids, ["main", "other", "third"]);
    }

    #[test]
    fn filter_index_and_selected_id_follow_javascript() {
        let ids = vec!["a".to_string(), "b".to_string()];
        assert_eq!(profile_filter_index(&ids, "b"), 1);
        assert_eq!(profile_filter_index(&ids, "missing"), -1);
        assert_eq!(selected_profile_id(&ids, 0), Some("a"));
        assert_eq!(selected_profile_id(&ids, -1), None);
        assert_eq!(selected_profile_id(&ids, 2), None);
        assert_eq!(DEFAULT_FILTERED_PROFILE_INDEX, 0);
    }

    #[test]
    fn loading_drops_already_subscribed_and_sorts() {
        let source = vec![
            channel("b", Some("beta")),
            channel("a", Some("Alpha")),
            channel("c", None),
        ];
        let loaded = load_channels(
            &source,
            &["b".to_string()],
            "local",
            |a, b| a.to_lowercase().cmp(&b.to_lowercase()),
            |_| panic!("no rewrite on the local backend"),
        );
        let ids: Vec<&str> = loaded.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
        assert_eq!(loaded[0].thumbnail.as_deref(), Some("https://img/a"));
    }

    #[test]
    fn loading_rewrites_thumbnails_only_for_invidious() {
        let source = vec![channel("a", Some("Alpha"))];
        let loaded = load_channels(
            &source,
            &[],
            "invidious",
            |a, b| a.cmp(b),
            |url| url.map(|u| u.replace("https://img", "https://inv")),
        );
        assert_eq!(loaded[0].thumbnail.as_deref(), Some("https://inv/a"));
        let loaded = load_channels(&source, &[], "local", |a, b| a.cmp(b), |_| None);
        assert_eq!(loaded[0].thumbnail.as_deref(), Some("https://img/a"));
    }

    #[test]
    fn visibility_rules() {
        assert!(show_unsubscribe_button(false));
        assert!(!show_unsubscribe_button(true));
        assert!(initial_load_runs(true));
        assert!(!initial_load_runs(false));
        assert!(no_results_shown(0, 2));
        assert!(!no_results_shown(0, 0));
        assert!(!no_results_shown(2, 2));
        assert!(load_more_shown(true));
        assert!(!load_more_shown(false));
        assert_eq!(PAGE_SIZE, 100);
        assert_eq!(DEFAULT_QUERY, "");
        let visible = vec![channel("a", None), channel("b", None)];
        assert_eq!(displayed(&visible, 1).len(), 1);
        assert_eq!(displayed(&visible, 50).len(), 2);
    }

    #[test]
    fn toggle_and_select_all_keep_insertion_order() {
        let visible = vec![channel("b", None), channel("a", None)];
        let mut selection = Selection::new();
        selection.toggle("outside");
        selection.select_all(&visible);
        assert_eq!(selection.ids(), ["outside", "b", "a"]);
        selection.toggle("b");
        assert_eq!(selection.ids(), ["outside", "a"]);
        selection.select_none();
        assert!(selection.is_empty());
        assert_eq!(selection.len(), 0);
    }

    #[test]
    fn profile_watch_prunes_or_clears() {
        let channels = vec![channel("a", None)];
        let mut selection = Selection::new();
        selection.toggle("a");
        selection.toggle("gone");
        assert!(!selection.profile_changed("p1", "p1"));
        selection.prune_to(&channels);
        assert_eq!(selection.ids(), ["a"]);
        assert!(selection.profile_changed("p2", "p1"));
        assert!(selection.is_empty());
    }

    #[test]
    fn switching_the_filter_clears_the_selection() {
        let mut selection = Selection::new();
        selection.toggle("a");
        selection.filter_changed();
        assert!(selection.is_empty());
    }

    #[test]
    fn adding_with_nothing_selected_only_toasts() {
        let outcome = add_channels_to_profile(&Selection::new(), &[channel("a", None)], "main");
        assert_eq!(outcome, AddOutcome::ToastNoSelection);
    }

    #[test]
    fn adding_keeps_subscription_order_not_selection_order() {
        let subscriptions = vec![
            channel("a", Some("Alpha")),
            channel("b", Some("beta")),
            channel("c", Some("gamma")),
        ];
        let mut selection = Selection::new();
        selection.toggle("c");
        selection.toggle("a");
        let outcome = add_channels_to_profile(&selection, &subscriptions, "main");
        let AddOutcome::Add {
            channels,
            profile_ids,
            toast_key,
            ..
        } = outcome
        else {
            panic!("expected an add outcome");
        };
        let ids: Vec<&str> = channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
        assert_eq!(profile_ids, ["main"]);
        assert_eq!(toast_key, UPDATED_TOAST_KEY);
    }

    #[test]
    fn adding_a_channel_gone_from_the_source_adds_nothing() {
        let mut selection = Selection::new();
        selection.toggle("gone");
        let outcome = add_channels_to_profile(&selection, &[channel("a", None)], "main");
        let AddOutcome::Add { channels, .. } = outcome else {
            panic!("expected an add outcome");
        };
        assert!(channels.is_empty());
    }
}
