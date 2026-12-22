//! Port of the pure logic in `src/twitchChannelEmotes.js`:
//! `parseTwitchChannelEmotes`, its query, and the checks around the fetch.
//! `getTwitchEmoteImage` is not repeated here; it is already ported as
//! `get_twitch_emote` in `twitch_emotes.rs`.
//!
//! Caller boundary: the GraphQL request itself, with its fetcher, access
//! token, and abort signal, stays with the caller, which maps the JSON it
//! parsed onto the typed inputs below: a field the JSON lacks or mistypes
//! is `None`, a list that is not an array is `None`, a product tier is its
//! JavaScript `Number(...)` value, and an owner name is the truthy value
//! stringified, as the source's checks observe them. The tests below mirror
//! the channel-emote test in `tests/unit/twitch-chat-emotes.test.mjs`, plus
//! the branches it does not reach.

/// The fields every emote in the query carries.
pub const EMOTE_FIELDS: &str = "id token assetType type";

/// The channel emotes query, exactly as the source sends it.
pub const CHANNEL_EMOTES_QUERY: &str = "query($id: ID!) {\n  user(id: $id) {\n    subscriptionProducts { tier emotes { id token assetType type } }\n    channel {\n      localEmoteSets { emotes { id token assetType type } }\n      self { availableEmoteSets { id owner { id login displayName } emotes { id token assetType type } } }\n    }\n  }\n}";

/// One emote as the query returns it, before validation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawTwitchEmote {
    pub id: Option<String>,
    pub token: Option<String>,
    pub asset_type: Option<String>,
    pub emote_type: Option<String>,
}

/// A Twitch emote chat can send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchEmote {
    pub id: String,
    pub name: String,
    pub animated: bool,
}

/// Whether a channel emote comes from a subscription tier or from following.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchChannelEmoteKind {
    Subscription,
    Follower,
}

impl TwitchChannelEmoteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TwitchChannelEmoteKind::Subscription => "subscription",
            TwitchChannelEmoteKind::Follower => "follower",
        }
    }
}

/// One of the channel's own emotes. `usable` says whether the account can
/// send it, and is false when signed out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChannelEmote {
    pub id: String,
    pub name: String,
    pub animated: bool,
    pub kind: TwitchChannelEmoteKind,
    /// The subscription tier, 1 to 3; `None` for follower emotes.
    pub tier: Option<u8>,
    pub usable: bool,
}

/// The emotes of one channel, or Twitch's own with a null owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchEmoteGroup {
    pub owner_id: Option<String>,
    pub owner_name: String,
    pub emotes: Vec<TwitchEmote>,
}

/// A channel's emotes: `channel` is its subscriber emotes of every tier,
/// then its follower emotes; `available` is every emote the account can
/// send in the channel, `None` when signed out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChannelEmotes {
    pub channel: Vec<TwitchChannelEmote>,
    pub available: Option<Vec<TwitchEmoteGroup>>,
}

/// One subscription product as the query returns it. `tier` is the
/// JavaScript `Number(...)` of the raw value, so a missing or non-numeric
/// tier is NaN, as the source's sort and tier lookup observe it.
#[derive(Clone, Debug, PartialEq)]
pub struct RawSubscriptionProduct {
    pub tier: f64,
    pub emotes: Option<Vec<RawTwitchEmote>>,
}

/// The owner of an available emote set. A name is `Some` only when the raw
/// value is truthy, stringified as the source's `String(...)` does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawEmoteSetOwner {
    pub id: Option<String>,
    pub login: Option<String>,
    pub display_name: Option<String>,
}

/// One set of emotes the account can send, as the query returns it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawAvailableEmoteSet {
    pub owner: Option<RawEmoteSetOwner>,
    pub emotes: Option<Vec<RawTwitchEmote>>,
}

/// The response of the channel emotes query, mapped by the caller. A list
/// that is not an array in the JSON, a missing `self` included, is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawChannelEmotes {
    pub subscription_products: Option<Vec<RawSubscriptionProduct>>,
    pub local_emote_sets: Option<Vec<Option<Vec<RawTwitchEmote>>>>,
    pub available_emote_sets: Option<Vec<RawAvailableEmoteSet>>,
}

/// Parses the response of the channel emotes query.
pub fn parse_twitch_channel_emotes(data: &RawChannelEmotes) -> TwitchChannelEmotes {
    let mut groups: Vec<TwitchEmoteGroup> = Vec::new();
    if let Some(sets) = &data.available_emote_sets {
        for set in sets {
            let owner = set.owner.as_ref();
            let owner_id = owner
                .and_then(|owner| owner.id.as_deref())
                .filter(|id| is_digit_id(id))
                .map(str::to_owned);
            let group = match groups.iter_mut().find(|group| group.owner_id == owner_id) {
                Some(group) => group,
                None => {
                    groups.push(TwitchEmoteGroup {
                        owner_id,
                        owner_name: owner
                            .and_then(|owner| {
                                owner.display_name.clone().or_else(|| owner.login.clone())
                            })
                            .unwrap_or_default(),
                        emotes: Vec::new(),
                    });
                    groups.last_mut().expect("just pushed")
                }
            };
            for item in set.emotes.iter().flatten() {
                if let Some(emote) = parse_emote(item) {
                    if !group.emotes.iter().any(|existing| existing.id == emote.id) {
                        group.emotes.push(emote);
                    }
                }
            }
        }
    }
    let available = data.available_emote_sets.as_ref().map(|_| {
        groups
            .into_iter()
            .filter(|group| !group.emotes.is_empty())
            .collect::<Vec<_>>()
    });
    let usable: Vec<&str> = available
        .iter()
        .flatten()
        .flat_map(|group| group.emotes.iter().map(|emote| emote.id.as_str()))
        .collect();

    let mut channel: Vec<TwitchChannelEmote> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut products: Vec<&RawSubscriptionProduct> =
        data.subscription_products.iter().flatten().collect();
    // The source sorts by Number(tier); a NaN comparison counts as equal,
    // and the sort is stable, so such products keep their place.
    products.sort_by(|a, b| {
        a.tier
            .partial_cmp(&b.tier)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for product in products {
        let Some(tier) = subscription_tier(product.tier) else {
            continue;
        };
        for item in product.emotes.iter().flatten() {
            let Some(emote) = parse_emote(item) else {
                continue;
            };
            if seen.contains(&emote.id) {
                continue;
            }
            seen.push(emote.id.clone());
            channel.push(TwitchChannelEmote {
                usable: usable.contains(&emote.id.as_str()),
                id: emote.id,
                name: emote.name,
                animated: emote.animated,
                kind: TwitchChannelEmoteKind::Subscription,
                tier: Some(tier),
            });
        }
    }
    for item in data.local_emote_sets.iter().flatten().flatten().flatten() {
        let Some(emote) = parse_emote(item) else {
            continue;
        };
        if item.emote_type.as_deref() != Some("FOLLOWER") || seen.contains(&emote.id) {
            continue;
        }
        seen.push(emote.id.clone());
        channel.push(TwitchChannelEmote {
            usable: usable.contains(&emote.id.as_str()),
            id: emote.id,
            name: emote.name,
            animated: emote.animated,
            kind: TwitchChannelEmoteKind::Follower,
            tier: None,
        });
    }
    TwitchChannelEmotes { channel, available }
}

/// The tier a subscription product's raw tier value names: 1000, 2000, and
/// 3000 are tiers 1, 2, and 3; anything else is not a subscription tier.
fn subscription_tier(tier: f64) -> Option<u8> {
    if tier == 1000.0 {
        Some(1)
    } else if tier == 2000.0 {
        Some(2)
    } else if tier == 3000.0 {
        Some(3)
    } else {
        None
    }
}

/// One emote, or `None` when chat could not send it as written: Twitch's
/// oldest smileys have patterns instead of names.
fn parse_emote(emote: &RawTwitchEmote) -> Option<TwitchEmote> {
    let id = emote.id.as_deref()?;
    let name = emote.token.as_deref()?;
    // /^[\w-]{1,64}$/ for the ID, /^[^\s\\]{1,100}$/ for the name, whose
    // length the regex counts in UTF-16 code units.
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    let name_units = name.chars().map(|c| c.len_utf16()).sum::<usize>();
    if name_units == 0 || name_units > 100 || name.chars().any(|c| c == '\\' || is_js_whitespace(c))
    {
        return None;
    }
    Some(TwitchEmote {
        id: id.to_owned(),
        name: name.to_owned(),
        animated: emote.asset_type.as_deref() == Some("ANIMATED"),
    })
}

/// `/^\d{1,20}$/`, for channel and owner IDs.
fn is_digit_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

/// The JavaScript `\s` set.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// Why loading a channel's emotes fails before parsing, with the source's
/// messages. An ended sign-in is the caller's own error to raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchChannelEmotesError {
    InvalidChannelId,
    NoEmotesReturned,
}

impl TwitchChannelEmotesError {
    pub fn as_str(self) -> &'static str {
        match self {
            TwitchChannelEmotesError::InvalidChannelId => "Invalid Twitch channel ID",
            TwitchChannelEmotesError::NoEmotesReturned => {
                "Twitch returned no emotes for the channel"
            }
        }
    }
}

/// Whether a channel ID may be queried: the source throws before fetching
/// otherwise.
pub fn check_twitch_channel_id(channel_id: &str) -> Result<(), TwitchChannelEmotesError> {
    if is_digit_id(channel_id) {
        Ok(())
    } else {
        Err(TwitchChannelEmotesError::InvalidChannelId)
    }
}

/// Whether a GraphQL response body carries the channel's emotes: any errors,
/// or no user, fail the load.
pub fn check_twitch_channel_emotes_response(
    has_errors: bool,
    has_user: bool,
) -> Result<(), TwitchChannelEmotesError> {
    if has_errors || !has_user {
        Err(TwitchChannelEmotesError::NoEmotesReturned)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(id: &str, token: &str, extra: impl Fn(&mut RawTwitchEmote)) -> RawTwitchEmote {
        let mut emote = RawTwitchEmote {
            id: Some(id.to_owned()),
            token: Some(token.to_owned()),
            asset_type: Some("STATIC".to_owned()),
            emote_type: Some("SUBSCRIPTIONS".to_owned()),
        };
        extra(&mut emote);
        emote
    }

    fn channel_emote(
        id: &str,
        name: &str,
        animated: bool,
        kind: TwitchChannelEmoteKind,
        tier: Option<u8>,
        usable: bool,
    ) -> TwitchChannelEmote {
        TwitchChannelEmote {
            id: id.to_owned(),
            name: name.to_owned(),
            animated,
            kind,
            tier,
            usable,
        }
    }

    /// Mirrors "lists a channel's subscriber and follower emotes, and which
    /// ones the account can send" in tests/unit/twitch-chat-emotes.test.mjs,
    /// on the response its fetcher returns.
    #[test]
    fn lists_subscriber_and_follower_emotes_and_what_the_account_can_send() {
        let data = RawChannelEmotes {
            subscription_products: Some(vec![
                RawSubscriptionProduct {
                    tier: 2000.0,
                    emotes: Some(vec![raw("t2", "chanTwo", |_| {})]),
                },
                RawSubscriptionProduct {
                    tier: 1000.0,
                    emotes: Some(vec![
                        raw("t1", "chanOne", |e| {
                            e.asset_type = Some("ANIMATED".to_owned())
                        }),
                        raw("bad id", "Bad", |_| {}),
                    ]),
                },
            ]),
            local_emote_sets: Some(vec![Some(vec![raw("f1", "chanFollow", |e| {
                e.emote_type = Some("FOLLOWER".to_owned())
            })])]),
            available_emote_sets: Some(vec![
                RawAvailableEmoteSet {
                    owner: Some(RawEmoteSetOwner {
                        id: Some("42".to_owned()),
                        login: Some("example".to_owned()),
                        display_name: Some("Example".to_owned()),
                    }),
                    emotes: Some(vec![
                        raw("t1", "chanOne", |_| {}),
                        raw("b1", "chanBits", |e| {
                            e.emote_type = Some("BITS_BADGE_TIERS".to_owned())
                        }),
                    ]),
                },
                RawAvailableEmoteSet {
                    owner: Some(RawEmoteSetOwner {
                        id: Some("42".to_owned()),
                        login: Some("example".to_owned()),
                        display_name: Some("Example".to_owned()),
                    }),
                    emotes: Some(vec![raw("f1", "chanFollow", |e| {
                        e.emote_type = Some("FOLLOWER".to_owned())
                    })]),
                },
                // Twitch's smileys have patterns, which chat can't send as
                // written.
                RawAvailableEmoteSet {
                    owner: None,
                    emotes: Some(vec![
                        raw("25", "Kappa", |e| e.emote_type = Some("GLOBALS".to_owned())),
                        raw("1", "\\:-?\\)", |e| {
                            e.emote_type = Some("SMILIES".to_owned())
                        }),
                    ]),
                },
            ]),
        };
        let emotes = parse_twitch_channel_emotes(&data);
        assert_eq!(
            emotes.channel,
            [
                channel_emote(
                    "t1",
                    "chanOne",
                    true,
                    TwitchChannelEmoteKind::Subscription,
                    Some(1),
                    true
                ),
                channel_emote(
                    "t2",
                    "chanTwo",
                    false,
                    TwitchChannelEmoteKind::Subscription,
                    Some(2),
                    false
                ),
                channel_emote(
                    "f1",
                    "chanFollow",
                    false,
                    TwitchChannelEmoteKind::Follower,
                    None,
                    true
                ),
            ]
        );
        let available: Vec<(Option<&str>, &str, Vec<&str>)> = emotes
            .available
            .as_ref()
            .expect("signed in")
            .iter()
            .map(|group| {
                (
                    group.owner_id.as_deref(),
                    group.owner_name.as_str(),
                    group
                        .emotes
                        .iter()
                        .map(|emote| emote.name.as_str())
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            available,
            [
                (
                    Some("42"),
                    "Example",
                    vec!["chanOne", "chanBits", "chanFollow"]
                ),
                (None, "", vec!["Kappa"]),
            ]
        );
    }

    /// The signed-out half of the same JavaScript test: Twitch can't say
    /// which emotes the account can send.
    #[test]
    fn signed_out_available_is_none_and_nothing_is_usable() {
        let data = RawChannelEmotes {
            subscription_products: Some(vec![RawSubscriptionProduct {
                tier: 1000.0,
                emotes: Some(vec![raw("t1", "chanOne", |_| {})]),
            }]),
            local_emote_sets: Some(vec![]),
            available_emote_sets: None,
        };
        assert_eq!(
            parse_twitch_channel_emotes(&data),
            TwitchChannelEmotes {
                channel: vec![channel_emote(
                    "t1",
                    "chanOne",
                    false,
                    TwitchChannelEmoteKind::Subscription,
                    Some(1),
                    false
                )],
                available: None,
            }
        );
    }

    #[test]
    fn unknown_tiers_duplicates_and_non_follower_locals_are_skipped() {
        let data = RawChannelEmotes {
            subscription_products: Some(vec![
                RawSubscriptionProduct {
                    tier: f64::NAN,
                    emotes: Some(vec![raw("x1", "chanX", |_| {})]),
                },
                RawSubscriptionProduct {
                    tier: 3000.0,
                    emotes: Some(vec![
                        raw("t3", "chanThree", |_| {}),
                        raw("t3", "chanThreeAgain", |_| {}),
                    ]),
                },
            ]),
            local_emote_sets: Some(vec![
                Some(vec![
                    // Already a subscription emote, and not a follower one.
                    raw("t3", "chanThree", |e| {
                        e.emote_type = Some("FOLLOWER".to_owned())
                    }),
                    raw("l1", "chanLocal", |e| {
                        e.emote_type = Some("LOCAL".to_owned())
                    }),
                ]),
                None,
            ]),
            available_emote_sets: Some(vec![RawAvailableEmoteSet {
                // An owner ID that is not digits groups with Twitch's own,
                // and the login names the group without a display name.
                owner: Some(RawEmoteSetOwner {
                    id: Some("not-digits".to_owned()),
                    login: Some("example".to_owned()),
                    display_name: None,
                }),
                emotes: Some(vec![
                    raw("t3", "chanThree", |_| {}),
                    raw("t3", "chanThree", |_| {}),
                ]),
            }]),
        };
        let emotes = parse_twitch_channel_emotes(&data);
        assert_eq!(
            emotes.channel,
            [channel_emote(
                "t3",
                "chanThree",
                false,
                TwitchChannelEmoteKind::Subscription,
                Some(3),
                true
            )]
        );
        let available = emotes.available.expect("signed in");
        assert_eq!(available.len(), 1);
        assert_eq!(available[0].owner_id, None);
        assert_eq!(available[0].owner_name, "example");
        assert_eq!(available[0].emotes.len(), 1);
    }

    #[test]
    fn empty_available_groups_are_dropped() {
        let data = RawChannelEmotes {
            available_emote_sets: Some(vec![RawAvailableEmoteSet {
                owner: Some(RawEmoteSetOwner {
                    id: Some("42".to_owned()),
                    login: Some("example".to_owned()),
                    display_name: None,
                }),
                emotes: Some(vec![raw("bad id", "Bad", |_| {})]),
            }]),
            ..RawChannelEmotes::default()
        };
        let emotes = parse_twitch_channel_emotes(&data);
        assert_eq!(emotes.available, Some(vec![]));
        assert!(emotes.channel.is_empty());
    }

    #[test]
    fn emote_validation_follows_the_regexes() {
        let valid = |id: &str, token: &str| parse_emote(&raw(id, token, |_| {})).is_some();
        assert!(valid("emotesv2_abc-1", "Kappa"));
        assert!(!valid("", "Kappa"));
        assert!(!valid(&"a".repeat(65), "Kappa"));
        assert!(valid(&"a".repeat(64), "Kappa"));
        assert!(!valid("a/b", "Kappa"));
        assert!(!valid("1", ""));
        assert!(!valid("1", "two words"));
        assert!(!valid("1", "back\\slash"));
        assert!(!valid("1", &"a".repeat(101)));
        // The name length counts UTF-16 code units, so 51 emoji are 102.
        assert!(!valid("1", &"😀".repeat(51)));
        assert!(valid("1", &"😀".repeat(50)));
        assert_eq!(
            parse_emote(&RawTwitchEmote::default()),
            None,
            "missing fields are not emotes"
        );
    }

    #[test]
    fn fetch_checks_follow_the_source() {
        assert_eq!(check_twitch_channel_id("42"), Ok(()));
        assert_eq!(
            check_twitch_channel_id(""),
            Err(TwitchChannelEmotesError::InvalidChannelId)
        );
        assert_eq!(
            check_twitch_channel_id("42a"),
            Err(TwitchChannelEmotesError::InvalidChannelId)
        );
        assert_eq!(
            check_twitch_channel_id(&"1".repeat(21)),
            Err(TwitchChannelEmotesError::InvalidChannelId)
        );
        assert_eq!(check_twitch_channel_emotes_response(false, true), Ok(()));
        assert_eq!(
            check_twitch_channel_emotes_response(true, true),
            Err(TwitchChannelEmotesError::NoEmotesReturned)
        );
        assert_eq!(
            check_twitch_channel_emotes_response(false, false),
            Err(TwitchChannelEmotesError::NoEmotesReturned)
        );
        assert_eq!(
            TwitchChannelEmotesError::InvalidChannelId.as_str(),
            "Invalid Twitch channel ID"
        );
        assert_eq!(
            TwitchChannelEmotesError::NoEmotesReturned.as_str(),
            "Twitch returned no emotes for the channel"
        );
        assert!(CHANNEL_EMOTES_QUERY.contains(EMOTE_FIELDS));
    }
}
