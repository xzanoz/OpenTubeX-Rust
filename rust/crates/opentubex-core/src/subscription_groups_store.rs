//! Port of `src/renderer/store/modules/subscription-groups.js`
//! (pure logic).
//!
//! Caller boundary: the shared group module
//! (`createGroupModule`), the subscription filtering helpers, and
//! normalizing the custom order stay with the caller; this module
//! owns the wiring names and the active-group getter decisions.
//! There is no JavaScript unit test for this module itself; the
//! tests below follow the source branches.

/// `UNGROUPED_SUBSCRIPTION_GROUP_ID` from the subscription-groups
/// helper: the pseudo-group of subscriptions in no group.
pub const UNGROUPED_SUBSCRIPTION_GROUP_ID: &str = "ungrouped";

/// The `createGroupModule` wiring for subscription groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionGroupsWiring {
    pub setting_id: &'static str,
    pub update: &'static str,
    pub members_key: &'static str,
    pub member_key: &'static str,
    pub storage_key: &'static str,
    pub active_id: &'static str,
    pub list: &'static str,
    pub select: &'static str,
    pub create: &'static str,
    pub save: &'static str,
    pub delete: &'static str,
    pub set_member: &'static str,
    pub set_members: &'static str,
    pub set_active_id: &'static str,
}

pub const SUBSCRIPTION_GROUPS_WIRING: SubscriptionGroupsWiring = SubscriptionGroupsWiring {
    setting_id: "subscriptionGroups",
    update: "updateSubscriptionGroups",
    members_key: "channelIds",
    member_key: "channelId",
    storage_key: "Subscriptions/activeGroup",
    active_id: "activeSubscriptionGroupId",
    list: "getSubscriptionGroupList",
    select: "selectSubscriptionGroup",
    create: "createSubscriptionGroup",
    save: "saveSubscriptionGroup",
    delete: "deleteSubscriptionGroup",
    set_member: "setChannelInSubscriptionGroup",
    set_members: "setChannelsInSubscriptionGroup",
    set_active_id: "setActiveSubscriptionGroupId",
};

/// One subscription group; the caller keeps its other fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionGroup {
    pub id: String,
    pub channel_ids: Vec<String>,
}

/// `getActiveSubscriptionGroup`: the group the stored active id
/// names, or `None` when no group has that id (including the
/// ungrouped pseudo-group, which is not in the list).
pub fn active_group<'a>(
    groups: &'a [SubscriptionGroup],
    active_id: Option<&str>,
) -> Option<&'a SubscriptionGroup> {
    groups
        .iter()
        .find(|group| Some(group.id.as_str()) == active_id)
}

/// `getActiveSubscriptionGroupId`: the selected group's id,
/// [`UNGROUPED_SUBSCRIPTION_GROUP_ID`], or `None` for all
/// subscriptions. With no groups at all it is always `None`, and a
/// deleted group selects all subscriptions again.
pub fn active_group_id<'a>(
    groups: &'a [SubscriptionGroup],
    active_id: Option<&str>,
) -> Option<&'a str> {
    if groups.is_empty() {
        return None;
    }
    if active_id == Some(UNGROUPED_SUBSCRIPTION_GROUP_ID) {
        return Some(UNGROUPED_SUBSCRIPTION_GROUP_ID);
    }
    active_group(groups, active_id).map(|group| group.id.as_str())
}

/// Which helper limits the active profile's subscriptions for the
/// active group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionsSource {
    /// `filterUngroupedSubscriptions`.
    Ungrouped,
    /// `filterSubscriptionsByGroup` (`getActiveGroupSubscriptions`).
    ByActiveGroup,
    /// `filterSubscriptionsForFeed` (`getActiveFeedSubscriptions`).
    ForFeed,
}

/// The ungrouped pseudo-group takes the ungrouped filter for both
/// getters; otherwise the group getter filters by the group and
/// the feed getter applies the feed rules.
pub fn subscriptions_source(active_group_id: Option<&str>, for_feed: bool) -> SubscriptionsSource {
    if active_group_id == Some(UNGROUPED_SUBSCRIPTION_GROUP_ID) {
        SubscriptionsSource::Ungrouped
    } else if for_feed {
        SubscriptionsSource::ForFeed
    } else {
        SubscriptionsSource::ByActiveGroup
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str) -> SubscriptionGroup {
        SubscriptionGroup {
            id: id.to_string(),
            channel_ids: Vec::new(),
        }
    }

    #[test]
    fn wiring_names_match_the_source() {
        let wiring = SUBSCRIPTION_GROUPS_WIRING;
        assert_eq!(wiring.setting_id, "subscriptionGroups");
        assert_eq!(wiring.members_key, "channelIds");
        assert_eq!(wiring.member_key, "channelId");
        assert_eq!(wiring.storage_key, "Subscriptions/activeGroup");
        assert_eq!(wiring.set_members, "setChannelsInSubscriptionGroup");
    }

    #[test]
    fn no_groups_always_means_all_subscriptions() {
        assert_eq!(
            active_group_id(&[], Some(UNGROUPED_SUBSCRIPTION_GROUP_ID)),
            None
        );
        assert_eq!(active_group_id(&[], Some("group-a")), None);
        assert_eq!(active_group_id(&[], None), None);
    }

    #[test]
    fn ungrouped_and_existing_groups_keep_their_id() {
        let groups = [group("group-a"), group("group-b")];
        assert_eq!(
            active_group_id(&groups, Some(UNGROUPED_SUBSCRIPTION_GROUP_ID)),
            Some("ungrouped")
        );
        assert_eq!(active_group_id(&groups, Some("group-b")), Some("group-b"));
        assert_eq!(
            active_group(&groups, Some("group-a")).map(|found| found.id.as_str()),
            Some("group-a")
        );
    }

    #[test]
    fn a_deleted_or_unset_group_selects_all_again() {
        let groups = [group("group-a")];
        assert_eq!(active_group_id(&groups, Some("deleted")), None);
        assert_eq!(active_group_id(&groups, None), None);
        assert_eq!(
            active_group(&groups, Some(UNGROUPED_SUBSCRIPTION_GROUP_ID)),
            None
        );
    }

    #[test]
    fn source_picks_ungrouped_before_the_feed_rules() {
        assert_eq!(
            subscriptions_source(Some("ungrouped"), false),
            SubscriptionsSource::Ungrouped
        );
        assert_eq!(
            subscriptions_source(Some("ungrouped"), true),
            SubscriptionsSource::Ungrouped
        );
        assert_eq!(
            subscriptions_source(Some("group-a"), false),
            SubscriptionsSource::ByActiveGroup
        );
        assert_eq!(
            subscriptions_source(Some("group-a"), true),
            SubscriptionsSource::ForFeed
        );
        assert_eq!(
            subscriptions_source(None, true),
            SubscriptionsSource::ForFeed
        );
    }
}
