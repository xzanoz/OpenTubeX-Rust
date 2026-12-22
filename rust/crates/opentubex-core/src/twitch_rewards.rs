//! Pure reward-panel rules of
//! `src/renderer/views/ExternalMedia/TwitchRewards.vue`: titles,
//! emote choices, availability, focus order, and error wording.
//!
//! Caller boundary: Vue rendering and reactivity, fetching and
//! redeeming rewards, emote images, focus and scrolling in the DOM,
//! and translation lookup stay with the caller. This module returns
//! translation keys and decisions from values the caller read.

/// Twitch's longest text for a reward.
pub const MAX_TEXT_LENGTH: usize = 500;
pub const DEFAULT_POINTS_NAME_KEY: &str = "Twitch Account.Channel Points";
pub const COINS_ICON: [&str; 2] = ["fas", "coins"];
pub const EMOTE_SECTION_ID: &str = "emotes";
pub const EMOTE_SECTION_TITLE_KEY: &str = "Emote Picker.Emotes";

/// The channel's own name for its points, or the generic label when
/// the channel has none.
pub fn points_name_key(points_name: Option<&str>) -> &str {
    match points_name {
        Some(name) if !name.is_empty() => name,
        _ => DEFAULT_POINTS_NAME_KEY,
    }
}

/// Whether the points icon is the channel's picture rather than a
/// coin.
pub fn uses_points_picture(image: Option<&str>) -> bool {
    image.is_some_and(|image| !image.is_empty())
}

/// Built-in rewards get translated titles; custom rewards keep the
/// channel's own title.
pub fn reward_title_key<'a>(reward_type: &str, custom_title: &'a str) -> &'a str {
    match reward_type {
        "SEND_HIGHLIGHTED_MESSAGE" => "Twitch Account.Highlight My Message",
        "SINGLE_MESSAGE_BYPASS_SUB_MODE" => "Twitch Account.Send a Message in Sub-Only Mode",
        "RANDOM_SUB_EMOTE_UNLOCK" => "Twitch Account.Unlock a Random Sub Emote",
        "CHOSEN_SUB_EMOTE_UNLOCK" => "Twitch Account.Choose an Emote to Unlock",
        "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK" => "Twitch Account.Modify a Single Emote",
        _ => custom_title,
    }
}

/// The label of an emote modification, empty for unknown modifiers.
pub fn modifier_name_key(modifier: &str) -> &'static str {
    match modifier {
        "MOD_BW" => "Twitch Account.Emote Modifiers.Black and White",
        "MOD_HF" => "Twitch Account.Emote Modifiers.Horizontal Flip",
        "MOD_SG" => "Twitch Account.Emote Modifiers.Sunglasses",
        "MOD_SQ" => "Twitch Account.Emote Modifiers.Squished",
        "MOD_TK" => "Twitch Account.Emote Modifiers.Thinking",
        _ => "",
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EmoteModification<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub modifier: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct RewardEmote<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub modifications: &'a [EmoteModification<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmoteChoice<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Translation key naming the modification, empty for plain
    /// emotes and unknown modifiers.
    pub label_key: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmoteSection<'a> {
    pub id: &'a str,
    /// A translation key for the plain section, the emote's own
    /// name for a modification section.
    pub title: &'a str,
    pub emotes: Vec<EmoteChoice<'a>>,
}

/// What the viewer can choose for an emote reward, without the
/// emotes the account already has. Until the account's emotes load
/// (`owned_ids` is `None`) there are no choices, since they could
/// include emotes it has. Empty sections are dropped.
pub fn emote_choices<'a>(
    reward_type: &str,
    emotes: &'a [RewardEmote<'a>],
    owned_ids: Option<&[&str]>,
) -> Vec<EmoteSection<'a>> {
    let Some(owned) = owned_ids else {
        return Vec::new();
    };
    match reward_type {
        "CHOSEN_SUB_EMOTE_UNLOCK" => {
            let choices: Vec<EmoteChoice<'a>> = emotes
                .iter()
                .filter(|emote| !owned.contains(&emote.id))
                .map(|emote| EmoteChoice {
                    id: emote.id,
                    name: emote.name,
                    label_key: "",
                })
                .collect();
            if choices.is_empty() {
                Vec::new()
            } else {
                vec![EmoteSection {
                    id: EMOTE_SECTION_ID,
                    title: EMOTE_SECTION_TITLE_KEY,
                    emotes: choices,
                }]
            }
        }
        "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK" => emotes
            .iter()
            .filter_map(|emote| {
                let choices: Vec<EmoteChoice<'a>> = emote
                    .modifications
                    .iter()
                    .filter(|modification| !owned.contains(&modification.id))
                    .map(|modification| EmoteChoice {
                        id: modification.id,
                        name: modification.name,
                        label_key: modifier_name_key(modification.modifier),
                    })
                    .collect();
                (!choices.is_empty()).then_some(EmoteSection {
                    id: emote.id,
                    title: emote.name,
                    emotes: choices,
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RewardAvailability {
    pub paused: bool,
    pub sold_out: bool,
    pub cooldown_until_ms: Option<i64>,
    pub sub_only: bool,
    pub needs_emote: bool,
    /// The account's emotes have loaded.
    pub owned_emotes_loaded: bool,
    /// Loading the account's emotes failed.
    pub owned_emotes_failed: bool,
    /// The reward offers at least one emote choice.
    pub has_emote_choices: bool,
}

/// Why a reward cannot be redeemed, as a translation key, in the
/// source's priority order; empty when it can.
pub fn unavailable_reason_key(reward: &RewardAvailability, now_ms: i64) -> &'static str {
    if reward.paused {
        "Twitch Account.Reward Paused"
    } else if reward.sold_out {
        "Twitch Account.Reward Sold Out"
    } else if reward.cooldown_until_ms.is_some_and(|until| until > now_ms) {
        "Twitch Account.Reward Cooldown"
    } else if reward.sub_only {
        "Twitch Account.Reward Subscribers Only"
    } else if reward.needs_emote && !reward.owned_emotes_loaded {
        if reward.owned_emotes_failed {
            "Twitch Account.Reward Emotes Failed"
        } else {
            "Twitch Account.Reward Loading"
        }
    } else if reward.needs_emote && !reward.has_emote_choices {
        "Twitch Account.Reward No Emotes"
    } else {
        ""
    }
}

/// A reward redeems when the balance covers it and nothing makes it
/// unavailable.
pub fn can_redeem(balance: Option<i64>, cost: i64, unavailable_reason_key: &str) -> bool {
    balance.is_some_and(|balance| cost <= balance) && unavailable_reason_key.is_empty()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailFocus {
    TextInput,
    EmotePicker,
    RedeemButton,
    BackButton,
}

/// What focus lands on in the reward detail: the text field, then
/// the emote picker until an emote is chosen, then an enabled
/// redeem button, then back.
pub fn detail_focus(
    needs_text: bool,
    needs_emote: bool,
    emote_chosen: bool,
    redeem_button_enabled: bool,
) -> DetailFocus {
    if needs_text {
        DetailFocus::TextInput
    } else if needs_emote && !emote_chosen {
        DetailFocus::EmotePicker
    } else if redeem_button_enabled {
        DetailFocus::RedeemButton
    } else {
        DetailFocus::BackButton
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackAction {
    /// From a chosen emote back to the emote choices.
    ToEmoteChoices,
    /// From a reward back to the list.
    ToList,
}

pub fn back_action(emote_chosen: bool) -> BackAction {
    if emote_chosen {
        BackAction::ToEmoteChoices
    } else {
        BackAction::ToList
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    /// An input method is composing; Escape cancels its text.
    Ignore,
    GoBack,
    Close,
}

/// Escape goes back one step before it closes the panel. The caller
/// always stops the event from propagating further.
pub fn escape_action(is_composing_key: bool, reward_selected: bool) -> EscapeAction {
    if is_composing_key {
        EscapeAction::Ignore
    } else if reward_selected {
        EscapeAction::GoBack
    } else {
        EscapeAction::Close
    }
}

/// How a redeem failure is worded. `error_code` is set for Twitch
/// reward errors; other errors show their message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeemErrorWording<'a> {
    NotEnoughPoints,
    RewardChanged,
    /// `Twitch Account.Redeem Failed` with this interpolation.
    FailedWith(&'a str),
}

pub fn redeem_error_wording<'a>(
    error_code: Option<&'a str>,
    error_message: &'a str,
) -> RedeemErrorWording<'a> {
    match error_code {
        // Emote unlocks name the points error differently.
        Some("NOT_ENOUGH_POINTS" | "INSUFFICIENT_POINTS") => RedeemErrorWording::NotEnoughPoints,
        // The channel changed the reward, so its new version loads.
        Some("PROPERTIES_MISMATCH") => RedeemErrorWording::RewardChanged,
        Some(code) => RedeemErrorWording::FailedWith(code),
        None => RedeemErrorWording::FailedWith(error_message),
    }
}

/// A Twitch reward error also reloads the rewards, since the
/// channel's version may have moved on.
pub fn reloads_after_redeem_error(is_reward_error: bool) -> bool {
    is_reward_error
}

/// Redeeming starts only with a selected reward, a channel, and no
/// redeem already running.
pub fn can_start_redeem(reward_selected: bool, channel_id: Option<&str>, redeeming: bool) -> bool {
    reward_selected && channel_id.is_some_and(|id| !id.is_empty()) && !redeeming
}

/// The emote a redeem unlocked: the one Twitch reports, else the
/// chosen one.
pub fn unlocked_emote<'a>(
    reported_emote: Option<&'a str>,
    chosen_emote_name: Option<&'a str>,
) -> Option<&'a str> {
    reported_emote.or(chosen_emote_name)
}

/// The redeemed notice names the unlocked emote when there is one,
/// otherwise the reward.
pub fn redeemed_notice_key(unlocked_emote: Option<&str>) -> &'static str {
    if unlocked_emote.is_some() {
        "Twitch Account.Emote Unlocked"
    } else {
        "Twitch Account.Reward Redeemed"
    }
}

/// After a reload, the selected reward is its current version,
/// matched by type and id; `None` returns to the list.
pub fn refreshed_selection_index(
    rewards: &[(&str, &str)],
    selected_type: &str,
    selected_id: &str,
) -> Option<usize> {
    rewards
        .iter()
        .position(|&(reward_type, id)| reward_type == selected_type && id == selected_id)
}

/// A chosen emote survives a reload only while some section still
/// offers it.
pub fn chosen_emote_still_offered(sections: &[EmoteSection<'_>], chosen_id: &str) -> bool {
    sections
        .iter()
        .any(|section| section.emotes.iter().any(|emote| emote.id == chosen_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn availability() -> RewardAvailability {
        RewardAvailability {
            paused: false,
            sold_out: false,
            cooldown_until_ms: None,
            sub_only: false,
            needs_emote: false,
            owned_emotes_loaded: true,
            owned_emotes_failed: false,
            has_emote_choices: true,
        }
    }

    #[test]
    fn points_name_and_picture() {
        assert_eq!(points_name_key(Some("Beans")), "Beans");
        assert_eq!(points_name_key(Some("")), DEFAULT_POINTS_NAME_KEY);
        assert_eq!(points_name_key(None), DEFAULT_POINTS_NAME_KEY);
        assert!(uses_points_picture(Some("https://example.com/p.png")));
        assert!(!uses_points_picture(Some("")));
        assert!(!uses_points_picture(None));
    }

    #[test]
    fn titles_and_modifiers() {
        assert_eq!(
            reward_title_key("SEND_HIGHLIGHTED_MESSAGE", "Custom"),
            "Twitch Account.Highlight My Message"
        );
        assert_eq!(
            reward_title_key("CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK", "Custom"),
            "Twitch Account.Modify a Single Emote"
        );
        assert_eq!(reward_title_key("CUSTOM", "Hydrate"), "Hydrate");
        assert_eq!(
            modifier_name_key("MOD_SG"),
            "Twitch Account.Emote Modifiers.Sunglasses"
        );
        assert_eq!(modifier_name_key("MOD_XX"), "");
    }

    #[test]
    fn plain_emote_choices_skip_owned() {
        let emotes = [
            RewardEmote {
                id: "1",
                name: "Wave",
                modifications: &[],
            },
            RewardEmote {
                id: "2",
                name: "Dance",
                modifications: &[],
            },
        ];
        assert!(emote_choices("CHOSEN_SUB_EMOTE_UNLOCK", &emotes, None).is_empty());
        let sections = emote_choices("CHOSEN_SUB_EMOTE_UNLOCK", &emotes, Some(&["1"]));
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].id, EMOTE_SECTION_ID);
        assert_eq!(sections[0].emotes[0].id, "2");
        assert!(emote_choices("CHOSEN_SUB_EMOTE_UNLOCK", &emotes, Some(&["1", "2"])).is_empty());
        assert!(emote_choices("CUSTOM", &emotes, Some(&[])).is_empty());
    }

    #[test]
    fn modified_emote_choices_group_by_emote() {
        let emotes = [
            RewardEmote {
                id: "1",
                name: "Wave",
                modifications: &[
                    EmoteModification {
                        id: "1bw",
                        name: "WaveBW",
                        modifier: "MOD_BW",
                    },
                    EmoteModification {
                        id: "1hf",
                        name: "WaveHF",
                        modifier: "MOD_HF",
                    },
                ],
            },
            RewardEmote {
                id: "2",
                name: "Dance",
                modifications: &[EmoteModification {
                    id: "2bw",
                    name: "DanceBW",
                    modifier: "MOD_BW",
                }],
            },
        ];
        let sections = emote_choices(
            "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK",
            &emotes,
            Some(&["1bw", "2bw"]),
        );
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].title, "Wave");
        assert_eq!(sections[0].emotes[0].id, "1hf");
        assert_eq!(
            sections[0].emotes[0].label_key,
            "Twitch Account.Emote Modifiers.Horizontal Flip"
        );
        assert!(chosen_emote_still_offered(&sections, "1hf"));
        assert!(!chosen_emote_still_offered(&sections, "2bw"));
    }

    #[test]
    fn unavailable_reason_priority() {
        let mut reward = availability();
        assert_eq!(unavailable_reason_key(&reward, 1000), "");
        reward.paused = true;
        reward.sold_out = true;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Paused"
        );
        reward.paused = false;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Sold Out"
        );
        reward.sold_out = false;
        reward.cooldown_until_ms = Some(2000);
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Cooldown"
        );
        assert_eq!(unavailable_reason_key(&reward, 2000), "");
        reward.cooldown_until_ms = None;
        reward.sub_only = true;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Subscribers Only"
        );
        reward.sub_only = false;
        reward.needs_emote = true;
        reward.owned_emotes_loaded = false;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Loading"
        );
        reward.owned_emotes_failed = true;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward Emotes Failed"
        );
        reward.owned_emotes_loaded = true;
        reward.has_emote_choices = false;
        assert_eq!(
            unavailable_reason_key(&reward, 1000),
            "Twitch Account.Reward No Emotes"
        );
    }

    #[test]
    fn can_redeem_needs_balance_and_availability() {
        assert!(can_redeem(Some(100), 100, ""));
        assert!(!can_redeem(Some(99), 100, ""));
        assert!(!can_redeem(None, 0, ""));
        assert!(!can_redeem(Some(100), 1, "Twitch Account.Reward Paused"));
    }

    #[test]
    fn focus_back_and_escape() {
        assert_eq!(
            detail_focus(true, true, false, true),
            DetailFocus::TextInput
        );
        assert_eq!(
            detail_focus(false, true, false, true),
            DetailFocus::EmotePicker
        );
        assert_eq!(
            detail_focus(false, true, true, true),
            DetailFocus::RedeemButton
        );
        assert_eq!(
            detail_focus(false, false, false, false),
            DetailFocus::BackButton
        );
        assert_eq!(back_action(true), BackAction::ToEmoteChoices);
        assert_eq!(back_action(false), BackAction::ToList);
        assert_eq!(escape_action(true, true), EscapeAction::Ignore);
        assert_eq!(escape_action(false, true), EscapeAction::GoBack);
        assert_eq!(escape_action(false, false), EscapeAction::Close);
    }

    #[test]
    fn redeem_errors_and_notice() {
        assert_eq!(
            redeem_error_wording(Some("INSUFFICIENT_POINTS"), "x"),
            RedeemErrorWording::NotEnoughPoints
        );
        assert_eq!(
            redeem_error_wording(Some("PROPERTIES_MISMATCH"), "x"),
            RedeemErrorWording::RewardChanged
        );
        assert_eq!(
            redeem_error_wording(Some("OTHER"), "x"),
            RedeemErrorWording::FailedWith("OTHER")
        );
        assert_eq!(
            redeem_error_wording(None, "boom"),
            RedeemErrorWording::FailedWith("boom")
        );
        assert!(reloads_after_redeem_error(true));
        assert!(can_start_redeem(true, Some("chan"), false));
        assert!(!can_start_redeem(true, Some(""), false));
        assert!(!can_start_redeem(true, Some("chan"), true));
        assert_eq!(unlocked_emote(Some("Wave"), Some("Dance")), Some("Wave"));
        assert_eq!(unlocked_emote(None, Some("Dance")), Some("Dance"));
        assert_eq!(
            redeemed_notice_key(Some("Wave")),
            "Twitch Account.Emote Unlocked"
        );
        assert_eq!(redeemed_notice_key(None), "Twitch Account.Reward Redeemed");
    }

    #[test]
    fn refreshed_selection_matches_type_and_id() {
        let rewards = [("CUSTOM", "1"), ("CUSTOM", "2"), ("OTHER", "1")];
        assert_eq!(refreshed_selection_index(&rewards, "CUSTOM", "2"), Some(1));
        assert_eq!(refreshed_selection_index(&rewards, "OTHER", "2"), None);
    }
}
