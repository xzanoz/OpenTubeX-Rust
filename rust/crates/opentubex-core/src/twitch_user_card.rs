//! Port of the pure decisions in
//! `src/renderer/views/ExternalMedia/TwitchUserCard.vue`, the Twitch
//! user profile card shown over chat. The stylesheet geometry lives
//! in `twitch_user_card_style`.
//!
//! Caller boundary: Vue rendering, fetching the profile (signed in
//! or not), date and number formatting, translation, scrolling to
//! the latest messages, and emitting `close`, `mention`, and
//! `open-user` stay with the caller. This module holds the display
//! name fallback, which facts list, where the channel link goes,
//! and when a finished load may still land.

/// The name the card shows: the loaded profile's name, else the
/// name the chat knows, else the login.
pub fn display_name<'a>(
    profile_name: Option<&'a str>,
    chat_name: &'a str,
    login: &'a str,
) -> &'a str {
    match profile_name {
        Some(name) if !name.is_empty() => name,
        _ if !chat_name.is_empty() => chat_name,
        _ => login,
    }
}

/// Whether the login shows under the display name: only when it
/// differs from the name, case aside (logins are lowercase).
pub fn login_shown(display_name: &str, login: &str) -> bool {
    display_name.to_lowercase() != login
}

/// Whether the header shows the profile avatar image or the
/// fallback user icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avatar {
    Image,
    FallbackIcon,
}

pub fn avatar(profile_avatar: Option<&str>) -> Avatar {
    match profile_avatar {
        Some(url) if !url.is_empty() => Avatar::Image,
        _ => Avatar::FallbackIcon,
    }
}

/// One fact row of the card, in listing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    AccountCreated,
    FollowingSince,
    SubscribedMonths,
}

/// The facts that list: account creation and follow dates once the
/// profile loaded them, and the subscription length when the chat
/// knows a nonzero month count.
pub fn facts(created_at: bool, followed_at: bool, subscriber_months: Option<i64>) -> Vec<Fact> {
    let mut list = Vec::new();
    if created_at {
        list.push(Fact::AccountCreated);
    }
    if followed_at {
        list.push(Fact::FollowingSince);
    }
    if subscriber_months.is_some_and(|months| months != 0) {
        list.push(Fact::SubscribedMonths);
    }
    list
}

/// The icon each fact row carries.
pub fn fact_icon(fact: Fact) -> &'static str {
    match fact {
        Fact::AccountCreated => "calendar-days",
        Fact::FollowingSince => "heart",
        Fact::SubscribedMonths => "star",
    }
}

/// Where the Open Channel link goes: their channel in the app when
/// the profile id is known and Twitch channels show in the app,
/// otherwise their Twitch page in a new tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelLink {
    InApp,
    External,
}

pub fn channel_link(profile_id: Option<&str>, twitch_enabled: bool) -> ChannelLink {
    match profile_id {
        Some(id) if !id.is_empty() && twitch_enabled => ChannelLink::InApp,
        _ => ChannelLink::External,
    }
}

/// Whether the badge row, the facts list, and the message list show,
/// and whether the no-messages note shows instead of the list.
pub fn badges_shown(badge_count: usize) -> bool {
    badge_count > 0
}

pub fn facts_shown(fact_count: usize) -> bool {
    fact_count > 0
}

pub fn no_messages_note_shown(item_count: usize) -> bool {
    item_count == 0
}

/// Whether the Mention button shows.
pub fn mention_shown(can_mention: bool) -> bool {
    can_mention
}

/// Whether a finished profile load may land: only the latest
/// request (the login or channel id can change under the card).
pub fn load_lands(request_generation: u64, current_generation: u64) -> bool {
    request_generation == current_generation
}

/// Whether a failed load is worth a console warning: the latest
/// request, and not one the card itself aborted. The card still
/// shows what the chat knows either way.
pub fn load_failure_warned(
    request_generation: u64,
    current_generation: u64,
    aborted: bool,
) -> bool {
    load_lands(request_generation, current_generation) && !aborted
}

/// Whether a profile load reads through the signed-in account, which
/// is what lets Twitch say when they followed the channel.
pub fn load_signed_in(has_account: bool) -> bool {
    has_account
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_falls_back_to_login() {
        assert_eq!(
            display_name(Some("Real Name"), "Chat", "login"),
            "Real Name"
        );
        assert_eq!(display_name(Some(""), "Chat", "login"), "Chat");
        assert_eq!(display_name(None, "", "login"), "login");
        assert!(!login_shown("Login", "login"));
        assert!(login_shown("Real Name", "login"));
    }

    #[test]
    fn avatar_and_rows() {
        assert_eq!(avatar(Some("https://example.com/a.png")), Avatar::Image);
        assert_eq!(avatar(Some("")), Avatar::FallbackIcon);
        assert_eq!(avatar(None), Avatar::FallbackIcon);
        assert!(badges_shown(1));
        assert!(!badges_shown(0));
        assert!(facts_shown(2));
        assert!(!facts_shown(0));
        assert!(no_messages_note_shown(0));
        assert!(!no_messages_note_shown(3));
        assert!(mention_shown(true));
        assert!(!mention_shown(false));
    }

    #[test]
    fn facts_list_in_order() {
        assert_eq!(
            facts(true, true, Some(12)),
            [
                Fact::AccountCreated,
                Fact::FollowingSince,
                Fact::SubscribedMonths
            ]
        );
        assert_eq!(facts(false, true, Some(0)), [Fact::FollowingSince]);
        assert!(facts(false, false, None).is_empty());
        assert_eq!(fact_icon(Fact::AccountCreated), "calendar-days");
        assert_eq!(fact_icon(Fact::FollowingSince), "heart");
        assert_eq!(fact_icon(Fact::SubscribedMonths), "star");
    }

    #[test]
    fn channel_link_and_load_guards() {
        assert_eq!(channel_link(Some("42"), true), ChannelLink::InApp);
        assert_eq!(channel_link(Some("42"), false), ChannelLink::External);
        assert_eq!(channel_link(None, true), ChannelLink::External);
        assert!(load_lands(3, 3));
        assert!(!load_lands(2, 3));
        assert!(load_failure_warned(3, 3, false));
        assert!(!load_failure_warned(3, 3, true));
        assert!(!load_failure_warned(2, 3, false));
        assert!(load_signed_in(true));
        assert!(!load_signed_in(false));
    }
}
