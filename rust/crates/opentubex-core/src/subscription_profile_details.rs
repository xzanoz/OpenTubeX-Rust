//! Port of `src/renderer/helpers/subscription-profile-details.js`.
//!
//! Caller boundary: profile and subscription fields beyond the ones
//! modeled here are not represented; the caller keeps them and applies the
//! returned subscription list to its profile copy. Object identity (the
//! original shares unchanged subscriptions with the source profile) is not
//! modeled: unchanged entries come back equal to the input. The handle
//! normalization is the `normalizeChannelHandle` of
//! `src/renderer/helpers/feed-metadata.js`, inlined so this file stands
//! alone. Tests mirror the three direct tests of
//! `tests/unit/subscription-profile-details.test.mjs` (the rest of that
//! file exercises the store and datastore around this helper).

/// One subscription as this helper reads it. `None` mirrors an
/// absent/`null`/`undefined` field.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileSubscription {
    pub id: String,
    pub name: Option<String>,
    pub thumbnail: Option<String>,
    pub handle: Option<String>,
}

/// Refreshed details for one channel. `None` mirrors a
/// `null`/`undefined`/absent field.
#[derive(Clone, Debug, PartialEq)]
pub struct SubscriptionDetailUpdate {
    pub channel_id: String,
    pub channel_name: Option<String>,
    pub channel_thumbnail_url: Option<String>,
    pub channel_handle: Option<String>,
}

/// Servers can send any text in their handle fields, so only handles are
/// kept: the trimmed value when it is `@` followed by non-space, non-`/`,
/// non-`?`, non-`#`, non-`@` characters.
fn normalize_channel_handle(value: Option<&str>) -> Option<String> {
    let handle = value?.trim();
    let rest = handle.strip_prefix('@')?;
    if rest.is_empty()
        || rest
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '@'))
    {
        None
    } else {
        Some(handle.to_string())
    }
}

/// The thumbnail rewrite: the first `=s<digits>` becomes `=s176`, then a
/// proxied `https?://<host>/ggpht` prefix becomes the Google user-content
/// origin.
fn rewrite_thumbnail(url: &str) -> String {
    let resized = match url.find("=s") {
        Some(index) => {
            let digits_end = url[index + 2..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(url.len(), |offset| index + 2 + offset);
            format!("{}=s176{}", &url[..index], &url[digits_end..])
        }
        None => url.to_string(),
    };
    for scheme in ["https://", "http://"] {
        if let Some(rest) = resized.strip_prefix(scheme) {
            if let Some(slash) = rest.find('/') {
                if rest[slash..].starts_with("/ggpht") {
                    return format!(
                        "https://yt3.googleusercontent.com{}",
                        &rest[slash + "/ggpht".len()..]
                    );
                }
            }
            break;
        }
    }
    resized
}

/// Applies refreshed channel names, thumbnails and handles to one profile's
/// subscriptions without repeatedly scanning its subscription list.
///
/// Returns the updated subscription list, or `None` when nothing changed,
/// where the original returns `null`. The input is not modified.
pub fn get_profile_with_updated_subscription_details(
    subscriptions: &[ProfileSubscription],
    channels: &[SubscriptionDetailUpdate],
) -> Option<Vec<ProfileSubscription>> {
    // Updates grouped by channel, in the order they arrived.
    let mut updates_by_channel_id: Vec<(&str, Vec<&SubscriptionDetailUpdate>)> = Vec::new();
    for update in channels {
        match updates_by_channel_id
            .iter_mut()
            .find(|(id, _)| *id == update.channel_id)
        {
            Some((_, updates)) => updates.push(update),
            None => updates_by_channel_id.push((&update.channel_id, vec![update])),
        }
    }

    let mut updated_subscriptions: Option<Vec<ProfileSubscription>> = None;

    for (index, subscription) in subscriptions.iter().enumerate() {
        let Some((_, updates)) = updates_by_channel_id
            .iter()
            .find(|(id, _)| *id == subscription.id)
        else {
            continue;
        };

        for update in updates {
            let channel = updated_subscriptions
                .as_ref()
                .map_or(subscription, |updated| &updated[index]);
            let thumbnail = update
                .channel_thumbnail_url
                .as_deref()
                .map(rewrite_thumbnail);
            let name_changed = update
                .channel_name
                .as_ref()
                .is_some_and(|name| channel.name.as_ref() != Some(name));
            let thumbnail_changed = update
                .channel_thumbnail_url
                .as_deref()
                .is_some_and(|url| !url.is_empty())
                && channel.thumbnail != thumbnail;
            // Responses without a handle keep the saved one.
            let handle = normalize_channel_handle(update.channel_handle.as_deref());
            let handle_changed = handle
                .as_ref()
                .is_some_and(|handle| channel.handle.as_ref() != Some(handle));

            if !name_changed && !thumbnail_changed && !handle_changed {
                continue;
            }

            // Copy on write: unchanged channels keep their identity in the
            // original, so large subscription lists are neither cloned nor
            // re-rendered for one rename.
            let updated = updated_subscriptions.get_or_insert_with(|| subscriptions.to_vec());
            let updated_channel = &mut updated[index];
            if name_changed {
                updated_channel.name = update.channel_name.clone();
            }
            if thumbnail_changed {
                updated_channel.thumbnail = thumbnail;
            }
            if handle_changed {
                updated_channel.handle = handle;
            }
        }
    }

    updated_subscriptions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscription(id: &str, name: &str, thumbnail: &str) -> ProfileSubscription {
        ProfileSubscription {
            id: id.to_string(),
            name: Some(name.to_string()),
            thumbnail: Some(thumbnail.to_string()),
            handle: None,
        }
    }

    fn update(channel_id: &str) -> SubscriptionDetailUpdate {
        SubscriptionDetailUpdate {
            channel_id: channel_id.to_string(),
            channel_name: None,
            channel_thumbnail_url: None,
            channel_handle: None,
        }
    }

    #[test]
    fn updates_channel_details_without_changing_the_source() {
        let subscriptions = vec![
            subscription("first", "Old name", "old-thumbnail"),
            subscription("second", "Unchanged", ""),
        ];
        let updated = get_profile_with_updated_subscription_details(
            &subscriptions,
            &[SubscriptionDetailUpdate {
                channel_name: Some("New name".to_string()),
                channel_thumbnail_url: Some(
                    "https://invidious.example/ggpht/avatar=s88".to_string(),
                ),
                channel_handle: Some("@newname".to_string()),
                ..update("first")
            }],
        )
        .expect("the first channel changed");
        assert_eq!(
            updated[0],
            ProfileSubscription {
                id: "first".to_string(),
                name: Some("New name".to_string()),
                thumbnail: Some("https://yt3.googleusercontent.com/avatar=s176".to_string()),
                handle: Some("@newname".to_string()),
            }
        );
        assert_eq!(updated[1], subscriptions[1]);
        assert_eq!(subscriptions[0].name.as_deref(), Some("Old name"));
        assert_eq!(subscriptions[0].thumbnail.as_deref(), Some("old-thumbnail"));
    }

    #[test]
    fn preserves_ordered_duplicate_updates_and_skips_an_unchanged_profile() {
        let mut channel = subscription("channel", "Original", "");
        channel.handle = Some("@channel".to_string());
        let subscriptions = vec![channel];
        let updated = get_profile_with_updated_subscription_details(
            &subscriptions,
            &[
                SubscriptionDetailUpdate {
                    channel_name: Some("First".to_string()),
                    ..update("channel")
                },
                // Server handle fields can hold other text
                SubscriptionDetailUpdate {
                    channel_thumbnail_url: Some(String::new()),
                    channel_handle: Some("12K subscribers".to_string()),
                    ..update("channel")
                },
                SubscriptionDetailUpdate {
                    channel_name: Some("Final".to_string()),
                    ..update("channel")
                },
            ],
        )
        .expect("the name changed");
        assert_eq!(updated[0].name.as_deref(), Some("Final"));
        assert_eq!(updated[0].thumbnail.as_deref(), Some(""));
        assert_eq!(updated[0].handle.as_deref(), Some("@channel"));
        assert_eq!(
            get_profile_with_updated_subscription_details(
                &updated,
                &[SubscriptionDetailUpdate {
                    channel_name: Some("Final".to_string()),
                    ..update("channel")
                }],
            ),
            None
        );
    }

    #[test]
    fn large_no_op_refresh_changes_nothing() {
        let channel_count = 933;
        let subscriptions: Vec<_> = (0..channel_count)
            .map(|index| subscription(&format!("channel-{index}"), &format!("Channel {index}"), ""))
            .collect();
        let channels: Vec<_> = (0..channel_count)
            .map(|index| SubscriptionDetailUpdate {
                channel_name: Some(format!("Channel {index}")),
                ..update(&format!("channel-{index}"))
            })
            .collect();
        assert_eq!(
            get_profile_with_updated_subscription_details(&subscriptions, &channels),
            None
        );
    }
}
