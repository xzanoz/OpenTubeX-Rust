//! Port of `src/renderer/helpers/channel-subscriptions.js` (tested by
//! `tests/unit/channel-subscriptions.test.mjs`).
//!
//! The caller (Vuex store) owns persistence, toasts, the group prompt, and
//! YouTube mirroring: this module decides which profiles a subscribe or
//! unsubscribe touches, what channel record to save, and which follow-up
//! effects apply, returned as a plan. Handle and subscription-settings
//! normalization (`feed-metadata.js`, `subscription-channels.js`) stay with
//! the caller, which passes the normalized values in. Changes run one at a
//! time through [`ChangeQueue`], so each one is saved and queued for
//! YouTube before the next starts, and YouTube gets them in the same order;
//! a plan is therefore computed when its change runs, not when it is queued.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// `MAIN_PROFILE_ID` from `src/constants.js` (All Channels).
pub const MAIN_PROFILE_ID: &str = "allChannels";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub separate: bool,
    pub subscription_ids: Vec<String>,
}

impl Profile {
    pub fn is_subscribed(&self, channel_id: &str) -> bool {
        self.subscription_ids.iter().any(|id| id == channel_id)
    }
}

/// The profiles that share subscriptions with a profile: only itself when
/// it keeps its data separate, otherwise the shared ones, starting with
/// All Channels (the profile list order).
fn profiles_sharing_with<'a>(profiles: &'a [Profile], profile: &'a Profile) -> Vec<&'a Profile> {
    if profile.separate {
        vec![profile]
    } else {
        profiles.iter().filter(|prof| !prof.separate).collect()
    }
}

/// Normalized per-channel subscription settings
/// (`normalizeSubscriptionChannelSettings` in the caller).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubscriptionChannelSettings {
    pub feed_types: Vec<String>,
    pub notification_feed_types: Vec<String>,
    pub show_members_only: bool,
    pub show_refresh_errors: bool,
    pub track_removed_videos: bool,
    pub daily_video_limit: Option<i64>,
}

/// A channel as already saved in some profile, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedChannel {
    /// `None` when the saved record has no handle field at all, which the
    /// JS distinguishes from a saved `null` handle.
    pub handle: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelRecord {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub feed_types: Vec<String>,
    pub notification_feed_types: Vec<String>,
    pub show_members_only: bool,
    pub show_refresh_errors: bool,
    pub track_removed_videos: bool,
    pub daily_video_limit: Option<i64>,
    pub handle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubscriptionToast {
    SaveFailed,
    Added { offer_add_to_group: bool },
    Removed { count: usize },
    RemovedFromOtherProfiles { count: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscribePlan {
    pub channel: ChannelRecord,
    pub profile_ids: Vec<String>,
    /// Profiles that already had the channel saved it without a handle:
    /// dispatch `updateSubscriptionDetails` with this handle after saving.
    pub update_handle: Option<String>,
    pub toast: SubscriptionToast,
    /// Mirror the subscription to the YouTube account: only the first
    /// profile to subscribe adds the channel to All Channels.
    pub mirror_to_youtube: bool,
}

pub struct SubscribeRequest<'a> {
    /// The profile as it was when the change was queued.
    pub queued_profile: &'a Profile,
    pub channel_id: &'a str,
    pub channel_name: &'a str,
    pub thumbnail: Option<&'a str>,
    /// Already normalized by the caller (`normalizeChannelHandle`).
    pub normalized_handle: Option<&'a str>,
    pub saved: Option<&'a SavedChannel>,
    /// Explicit settings, or the normalized settings of the saved channel.
    pub settings: SubscriptionChannelSettings,
    /// Whether the confirmation offers to add the channel to a group, for
    /// callers that don't show the groups themselves.
    pub offer_groups: bool,
    pub subscription_group_count: usize,
}

/// Plans subscribing a profile, and All Channels when it lacks the
/// channel. A separate profile is its own root, and only All Channels
/// mirrors YouTube. `Err` is the save-failed toast: earlier changes, or
/// another window, can delete the profile while this one waits, and an
/// imported profile can reuse its ID but not whether it shares its
/// subscriptions.
pub fn plan_subscribe(
    profiles: &[Profile],
    request: SubscribeRequest<'_>,
) -> Result<SubscribePlan, SubscriptionToast> {
    let Some(profile) = profiles
        .iter()
        .find(|prof| prof.id == request.queued_profile.id)
    else {
        return Err(SubscriptionToast::SaveFailed);
    };
    if profile.separate != request.queued_profile.separate {
        return Err(SubscriptionToast::SaveFailed);
    }
    let root = profiles_sharing_with(profiles, profile)[0];
    let mut profile_ids = vec![profile.id.clone()];
    if profile.id != root.id && !root.is_subscribed(request.channel_id) {
        profile_ids.push(root.id.clone());
    }

    let settings = request.settings;
    // A saved handle can be newer than the one from a cached result.
    let channel_handle = match request.saved.and_then(|saved| saved.handle.clone()) {
        Some(saved_handle) => saved_handle,
        None => request.normalized_handle.map(str::to_string),
    };
    let channel = ChannelRecord {
        id: request.channel_id.to_string(),
        name: request.channel_name.to_string(),
        thumbnail: request.thumbnail.map(str::to_string),
        feed_types: settings.feed_types,
        notification_feed_types: settings.notification_feed_types,
        show_members_only: settings.show_members_only,
        show_refresh_errors: settings.show_refresh_errors,
        track_removed_videos: settings.track_removed_videos,
        daily_video_limit: settings.daily_video_limit,
        handle: channel_handle.clone(),
    };

    let saved_without_handle = request.saved.is_some_and(|saved| saved.handle.is_none());
    let update_handle = if channel_handle.is_some()
        && saved_without_handle
        && !profile_ids.iter().any(|id| id == &root.id)
    {
        channel_handle
    } else {
        None
    };

    // Without groups the button would only lead to creating one, which the
    // subscription settings offer.
    let offer_add_to_group = request.offer_groups && request.subscription_group_count > 0;
    let mirror_to_youtube = profile_ids.iter().any(|id| id == MAIN_PROFILE_ID);

    Ok(SubscribePlan {
        channel,
        profile_ids,
        update_handle,
        toast: SubscriptionToast::Added { offer_add_to_group },
        mirror_to_youtube,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsubscribePlan {
    pub channel_ids: Vec<String>,
    pub profile_ids: Vec<String>,
    /// Mirror the removal to the YouTube account (All Channels only).
    pub mirror_to_youtube: bool,
    pub toasts: Vec<SubscriptionToast>,
}

/// Plans unsubscribing a profile from several channels in one save, with
/// one confirmation for all of them. Unsubscribing the root profile, All
/// Channels or a separate profile, unsubscribes every profile that shares
/// its data. `None` for an empty channel list: nothing to save, success.
pub fn plan_unsubscribe(
    profiles: &[Profile],
    profile: &Profile,
    channel_ids: &[&str],
) -> Option<UnsubscribePlan> {
    if channel_ids.is_empty() {
        return None;
    }
    let sharing = profiles_sharing_with(profiles, profile);
    let root_id = &sharing[0].id;
    let profile_ids: Vec<String> = if &profile.id == root_id {
        sharing
            .iter()
            .filter(|prof| {
                &prof.id == root_id || channel_ids.iter().any(|id| prof.is_subscribed(id))
            })
            .map(|prof| prof.id.clone())
            .collect()
    } else {
        vec![profile.id.clone()]
    };

    let mut toasts = vec![SubscriptionToast::Removed {
        count: channel_ids.len(),
    }];
    if profile_ids.len() > 1 {
        toasts.push(SubscriptionToast::RemovedFromOtherProfiles {
            count: profile_ids.len() - 1,
        });
    }

    Some(UnsubscribePlan {
        channel_ids: channel_ids.iter().map(|id| id.to_string()).collect(),
        mirror_to_youtube: profile.id == MAIN_PROFILE_ID,
        profile_ids,
        toasts,
    })
}

/// Runs subscription changes one at a time. A change that fails (or
/// panics, the JS rejected promise) reports `false` and does not stop the
/// changes queued after it.
#[derive(Default)]
pub struct ChangeQueue {
    pending: VecDeque<Box<dyn FnOnce() -> bool>>,
}

impl ChangeQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn queue_change(&mut self, change: impl FnOnce() -> bool + 'static) {
        self.pending.push_back(Box::new(change));
    }

    /// Runs every queued change in order, returning each one's result.
    pub fn drain(&mut self) -> Vec<bool> {
        let mut results = Vec::new();
        while let Some(change) = self.pending.pop_front() {
            results.push(catch_unwind(AssertUnwindSafe(change)).unwrap_or(false));
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    fn profile(id: &str, separate: bool, subscriptions: &[&str]) -> Profile {
        Profile {
            id: id.to_string(),
            separate,
            subscription_ids: subscriptions.iter().map(|id| id.to_string()).collect(),
        }
    }

    fn subscribe_request<'a>(
        queued_profile: &'a Profile,
        channel_id: &'a str,
    ) -> SubscribeRequest<'a> {
        SubscribeRequest {
            queued_profile,
            channel_id,
            channel_name: "Channel",
            thumbnail: None,
            normalized_handle: None,
            saved: None,
            settings: SubscriptionChannelSettings::default(),
            offer_groups: false,
            subscription_group_count: 0,
        }
    }

    #[test]
    fn a_separate_profile_subscribes_and_unsubscribes_only_itself_without_youtube() {
        let profiles = vec![
            profile(MAIN_PROFILE_ID, false, &[]),
            profile("shared", false, &[CHANNEL]),
            profile("separate", true, &[]),
        ];

        let plan = plan_subscribe(&profiles, subscribe_request(&profiles[2], CHANNEL)).unwrap();
        assert_eq!(plan.profile_ids, ["separate"]);
        assert!(!plan.mirror_to_youtube);

        let plan = plan_unsubscribe(&profiles, &profiles[2], &[CHANNEL]).unwrap();
        assert_eq!(plan.profile_ids, ["separate"]);
        assert!(!plan.mirror_to_youtube);

        // Unsubscribing All Channels still unsubscribes the shared profiles
        // and the account.
        let plan = plan_unsubscribe(&profiles, &profiles[0], &[CHANNEL]).unwrap();
        assert_eq!(plan.profile_ids, [MAIN_PROFILE_ID, "shared"]);
        assert!(plan.mirror_to_youtube);
        assert_eq!(
            plan.toasts,
            [
                SubscriptionToast::Removed { count: 1 },
                SubscriptionToast::RemovedFromOtherProfiles { count: 1 },
            ]
        );
    }

    #[test]
    fn a_queued_subscription_is_dropped_when_its_profile_is_replaced_by_a_shared_one() {
        // Mirrors the JS test: the first change runs while the second waits,
        // an import recreates the deleted profile's ID as a shared profile,
        // and the queued change then refuses to save.
        let profiles = Rc::new(RefCell::new(vec![
            profile(MAIN_PROFILE_ID, false, &[]),
            profile("separate", true, &[]),
        ]));
        let queued_profile = profiles.borrow()[1].clone();
        #[allow(clippy::type_complexity)]
        let dispatched: Rc<RefCell<Vec<(Vec<String>, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let toasts: Rc<RefCell<Vec<SubscriptionToast>>> = Rc::new(RefCell::new(Vec::new()));

        let mut queue = ChangeQueue::new();
        for channel_id in [CHANNEL, "UCbbbbbbbbbbbbbbbbbbbbbb"] {
            let profiles = Rc::clone(&profiles);
            let dispatched = Rc::clone(&dispatched);
            let toasts = Rc::clone(&toasts);
            let queued_profile = queued_profile.clone();
            queue.queue_change(move || {
                let current_profiles = profiles.borrow().clone();
                match plan_subscribe(
                    &current_profiles,
                    subscribe_request(&queued_profile, channel_id),
                ) {
                    Ok(plan) => {
                        dispatched
                            .borrow_mut()
                            .push((plan.profile_ids, plan.channel.id));
                        toasts.borrow_mut().push(plan.toast);
                        // The import lands while the first change saves.
                        profiles.borrow_mut()[1] = profile("separate", false, &[]);
                        true
                    }
                    Err(toast) => {
                        toasts.borrow_mut().push(toast);
                        false
                    }
                }
            });
        }

        assert_eq!(queue.drain(), [true, false]);
        assert_eq!(
            *dispatched.borrow(),
            [(vec!["separate".to_string()], CHANNEL.to_string())]
        );
        assert_eq!(
            *toasts.borrow(),
            [
                SubscriptionToast::Added {
                    offer_add_to_group: false
                },
                SubscriptionToast::SaveFailed,
            ]
        );
    }

    #[test]
    fn subscribing_a_shared_profile_also_adds_all_channels_once() {
        let profiles = vec![
            profile(MAIN_PROFILE_ID, false, &[]),
            profile("shared", false, &[]),
        ];
        let plan = plan_subscribe(&profiles, subscribe_request(&profiles[1], CHANNEL)).unwrap();
        assert_eq!(plan.profile_ids, ["shared", MAIN_PROFILE_ID]);
        assert!(plan.mirror_to_youtube);

        // All Channels already has it: no second add, no mirror.
        let profiles = vec![
            profile(MAIN_PROFILE_ID, false, &[CHANNEL]),
            profile("shared", false, &[]),
        ];
        let plan = plan_subscribe(&profiles, subscribe_request(&profiles[1], CHANNEL)).unwrap();
        assert_eq!(plan.profile_ids, ["shared"]);
        assert!(!plan.mirror_to_youtube);
    }

    #[test]
    fn saved_handle_wins_and_backfills_profiles_that_saved_without_one() {
        let profiles = vec![
            profile(MAIN_PROFILE_ID, false, &[CHANNEL]),
            profile("shared", false, &[]),
        ];
        let saved = SavedChannel { handle: None };
        let mut request = subscribe_request(&profiles[1], CHANNEL);
        request.normalized_handle = Some("@channel");
        request.saved = Some(&saved);
        let plan = plan_subscribe(&profiles, request).unwrap();
        assert_eq!(plan.channel.handle.as_deref(), Some("@channel"));
        assert_eq!(plan.update_handle.as_deref(), Some("@channel"));

        // A saved handle is newer than the cached result's.
        let saved = SavedChannel {
            handle: Some(Some("@newer".to_string())),
        };
        let mut request = subscribe_request(&profiles[1], CHANNEL);
        request.normalized_handle = Some("@older");
        request.saved = Some(&saved);
        let plan = plan_subscribe(&profiles, request).unwrap();
        assert_eq!(plan.channel.handle.as_deref(), Some("@newer"));
        assert_eq!(plan.update_handle, None);
    }

    #[test]
    fn group_offer_needs_groups_to_exist() {
        let profiles = vec![profile(MAIN_PROFILE_ID, false, &[])];
        let mut request = subscribe_request(&profiles[0], CHANNEL);
        request.offer_groups = true;
        let plan = plan_subscribe(&profiles, request).unwrap();
        assert_eq!(
            plan.toast,
            SubscriptionToast::Added {
                offer_add_to_group: false
            }
        );

        let mut request = subscribe_request(&profiles[0], CHANNEL);
        request.offer_groups = true;
        request.subscription_group_count = 2;
        let plan = plan_subscribe(&profiles, request).unwrap();
        assert_eq!(
            plan.toast,
            SubscriptionToast::Added {
                offer_add_to_group: true
            }
        );
    }

    #[test]
    fn unsubscribing_nothing_is_a_successful_no_op() {
        let profiles = vec![profile(MAIN_PROFILE_ID, false, &[])];
        assert_eq!(plan_unsubscribe(&profiles, &profiles[0], &[]), None);
    }

    #[test]
    fn a_failed_change_does_not_stop_the_queue() {
        let mut queue = ChangeQueue::new();
        queue.queue_change(|| panic!("save exploded"));
        queue.queue_change(|| true);
        assert_eq!(queue.drain(), [false, true]);
    }
}
