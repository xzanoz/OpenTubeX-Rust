//! Port of `src/renderer/helpers/androidSubscriptionRefreshData.js`.
//!
//! Caller boundary: automatic-download rules arrive normalized (see
//! `automatic_download_rules`), and the background requests, relative
//! time patterns, and premiere badge arrive ready-made, since those
//! helpers are ported separately; the start controller is re-exported
//! from `androidSubscriptionRefreshStart.js` in the original and is
//! already ported as `android_subscription_refresh_start`. Importing
//! results stays with the caller, which runs each channel's group from
//! [`channel_result_groups`] in order under its concurrency bound.
//! Parity tests mirror `tests/unit/android-subscription-refresh.test.mjs`.

use std::collections::BTreeMap;

pub const FEED_TYPES: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// A stored payload that cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidSubscriptionRefreshPayloadError {
    pub cause: String,
}

impl AndroidSubscriptionRefreshPayloadError {
    pub fn message(&self) -> &'static str {
        "The stored Android subscription refresh payload is invalid"
    }
}

/// A stored feed that needs data the app could not load now, such as
/// Shorts dates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidSubscriptionRefreshIncompleteError {
    pub cause: String,
}

impl AndroidSubscriptionRefreshIncompleteError {
    pub fn message(&self) -> &'static str {
        "The stored Android subscription refresh payload could not be completed"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefreshError {
    Payload(AndroidSubscriptionRefreshPayloadError),
    Incomplete(AndroidSubscriptionRefreshIncompleteError),
    Other(String),
}

pub fn normalize_android_subscription_refresh_payload<T>(
    normalize: impl FnOnce() -> Result<T, String>,
) -> Result<T, AndroidSubscriptionRefreshPayloadError> {
    normalize().map_err(|cause| AndroidSubscriptionRefreshPayloadError { cause })
}

/// Reconciles one result and acknowledges it: malformed payloads are
/// acknowledged and dropped, incomplete ones are acknowledged with
/// `forget_fingerprint` so the next closed-app refresh queues the feed
/// again, and other failures propagate without acknowledging. Returns
/// the incomplete error of a skipped result, which the caller logs once
/// for all of them.
pub fn process_android_subscription_refresh_channel_result(
    result_id: &str,
    reconcile: impl FnOnce() -> Result<(), RefreshError>,
    mut acknowledge: impl FnMut(&str, bool),
) -> Result<Option<AndroidSubscriptionRefreshIncompleteError>, RefreshError> {
    match reconcile() {
        Ok(()) => {}
        Err(RefreshError::Incomplete(error)) => {
            // Waiting for the data would hold up every result queued
            // after this one.
            acknowledge(result_id, true);
            return Ok(Some(error));
        }
        Err(RefreshError::Payload(_)) => {}
        Err(error) => return Err(error),
    }
    acknowledge(result_id, false);
    Ok(None)
}

/// Groups results by channel, channels and their results in first-seen
/// order, so the caller can import each channel in order with bounded
/// concurrency across channels.
pub fn channel_result_groups<T: Clone>(results: &[(String, T)]) -> Vec<(String, Vec<T>)> {
    let mut groups: Vec<(String, Vec<T>)> = Vec::new();
    for (channel_id, result) in results {
        match groups.iter_mut().find(|(id, _)| id == channel_id) {
            Some((_, group)) => group.push(result.clone()),
            None => groups.push((channel_id.clone(), vec![result.clone()])),
        }
    }
    groups
}

/// Prevents an asynchronous refresh-start handler from restoring
/// progress after the matching refresh already finished.
#[derive(Debug, Default)]
pub struct SubscriptionRefreshStartGuard {
    generation: u64,
}

impl SubscriptionRefreshStartGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a refresh; the returned generation is current until the
    /// next begin or finish.
    pub fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    pub fn finish(&mut self) {
        self.generation += 1;
    }
}

/// A number as stored: intervals may hold strings, which the original
/// coerces with `Number(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum NumberLike {
    Num(f64),
    Str(String),
}

impl NumberLike {
    fn to_number(&self) -> f64 {
        match self {
            NumberLike::Num(value) => *value,
            NumberLike::Str(value) => {
                let value = value.trim();
                if value.is_empty() {
                    0.0
                } else {
                    value.parse().unwrap_or(f64::NAN)
                }
            }
        }
    }
}

/// An automatic-download rule after normalization.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefreshRule {
    pub include_videos: bool,
    pub include_shorts: bool,
    pub include_livestreams: bool,
    pub save_thumbnail: bool,
    /// When the thumbnail rule took effect, if it is enabled.
    pub thumbnail_enabled_at: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefreshChannel {
    pub id: Option<String>,
    pub name: Option<String>,
    pub feed_types: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefreshProfile {
    pub id: Option<String>,
    pub separate: bool,
    pub subscriptions: Option<Vec<RefreshChannel>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThumbnailSettings {
    pub folder: String,
    pub pattern: String,
    pub base_url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailChannel {
    pub name: String,
    pub rule_enabled_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailConfiguration {
    pub folder: String,
    pub pattern: String,
    pub base_url: String,
    pub channels: Vec<(String, ThumbnailChannel)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RefreshConfigurationInput {
    pub profiles: Vec<RefreshProfile>,
    pub automatic_download_rules: BTreeMap<String, RefreshRule>,
    pub thumbnails: Option<ThumbnailSettings>,
    pub closed_app_refresh_enabled: bool,
    pub language: Option<String>,
    /// Intervals by feed type; a missing one reads as `NaN`, as
    /// `Number(undefined)` does.
    pub intervals: BTreeMap<String, NumberLike>,
    pub hidden_feed_types: Vec<String>,
    pub instance_url: String,
    pub authorization: Option<String>,
    pub titles: Vec<(String, String)>,
    pub cancel_label: String,
    /// Background requests the caller built for this configuration.
    pub requests: String,
    /// Relative-time patterns for the content language, caller-built.
    pub relative_times: String,
    /// The premiere badge in the content language, caller-resolved.
    pub premiere_badge: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileChannels {
    pub id: String,
    /// Channel IDs by feed type, in `FEED_TYPES` order.
    pub channels: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RefreshConfiguration {
    pub thumbnails: Option<ThumbnailConfiguration>,
    pub requests: String,
    pub language: String,
    pub relative_times: String,
    pub premiere_badge: String,
    pub instance_url: String,
    pub authorization: Option<String>,
    pub intervals: Vec<(String, i64)>,
    pub profiles: Vec<ProfileChannels>,
    pub titles: Vec<(String, String)>,
    pub cancel_label: String,
}

fn automatic_channels_of(
    input: &RefreshConfigurationInput,
    root: Option<&RefreshProfile>,
) -> Vec<(String, Vec<String>)> {
    FEED_TYPES
        .iter()
        .map(|feed_type| {
            let channels = root
                .and_then(|profile| profile.subscriptions.as_ref())
                .map(|subscriptions| {
                    subscriptions
                        .iter()
                        .filter(|channel| {
                            let Some(id) = channel.id.as_deref() else {
                                return false;
                            };
                            let Some(rule) = input.automatic_download_rules.get(id) else {
                                return false;
                            };
                            match *feed_type {
                                "posts" => false,
                                "shorts" => rule.include_shorts,
                                "live" => rule.include_livestreams,
                                _ => rule.include_videos || rule.include_livestreams,
                            }
                        })
                        .filter_map(|channel| channel.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            (feed_type.to_string(), channels)
        })
        .collect()
}

/// Builds the renderer-to-native snapshot used by closed-app Android
/// workers and the desktop background refresh. The native side
/// receives channel IDs and the names thumbnail file names show, never
/// browser datastore files.
pub fn create_android_subscription_refresh_configuration(
    input: &RefreshConfigurationInput,
) -> RefreshConfiguration {
    // Channels whose automatic downloads need a feed type, from a
    // profile that holds every channel of its own.
    let automatic_channels = automatic_channels_of(input, input.profiles.first());
    let intervals = FEED_TYPES
        .iter()
        .map(|feed_type| {
            let interval = input
                .intervals
                .get(*feed_type)
                .map(NumberLike::to_number)
                .unwrap_or(f64::NAN);
            let value = if !input.closed_app_refresh_enabled
                || input
                    .hidden_feed_types
                    .iter()
                    .any(|hidden| hidden == feed_type)
                || !interval.is_finite()
                || interval <= 0.0
            {
                0
            } else {
                interval.floor() as i64
            };
            (feed_type.to_string(), value)
        })
        .collect();

    let profiles = input
        .profiles
        .iter()
        .filter_map(|profile| {
            let id = profile.id.as_ref()?;
            let subscriptions = profile.subscriptions.as_ref()?;
            // A separate profile holds its channels itself, the others
            // share the all channels profile's.
            let automatic = if profile.separate {
                automatic_channels_of(input, Some(profile))
            } else {
                automatic_channels.clone()
            };
            let channels = FEED_TYPES
                .iter()
                .map(|feed_type| {
                    let mut channel_ids: Vec<String> = Vec::new();
                    for channel in subscriptions {
                        let Some(channel_id) = channel.id.as_deref().filter(|id| !id.is_empty())
                        else {
                            continue;
                        };
                        if channel
                            .feed_types
                            .as_ref()
                            .is_none_or(|types| types.iter().any(|kind| kind == feed_type))
                            && !channel_ids.iter().any(|id| id == channel_id)
                        {
                            channel_ids.push(channel_id.to_string());
                        }
                    }
                    if let Some((_, extra)) = automatic.iter().find(|(kind, _)| kind == feed_type) {
                        for channel_id in extra {
                            if !channel_ids.contains(channel_id) {
                                channel_ids.push(channel_id.clone());
                            }
                        }
                    }
                    (feed_type.to_string(), channel_ids)
                })
                .collect();
            Some(ProfileChannels {
                id: id.clone(),
                channels,
            })
        })
        .collect();

    RefreshConfiguration {
        thumbnails: create_closed_app_thumbnail_configuration(input),
        requests: input.requests.clone(),
        // The YouTube language of the local API's responses, and how
        // Android reads their relative times.
        language: input.language.clone().unwrap_or_else(|| "en".to_string()),
        relative_times: input.relative_times.clone(),
        // Android marks live premieres by their badge, which it reads
        // in English otherwise.
        premiere_badge: input.premiere_badge.clone(),
        instance_url: input.instance_url.clone(),
        authorization: input.authorization.clone(),
        intervals,
        profiles,
        titles: input.titles.clone(),
        cancel_label: input.cancel_label.clone(),
    }
}

/// What closed-app refreshes need to save thumbnails like the app's
/// automatic saving: each subscribed channel's thumbnail rule and the
/// name its files show. Android saves into `folder`; the desktop main
/// process uses its saved folder.
fn create_closed_app_thumbnail_configuration(
    input: &RefreshConfigurationInput,
) -> Option<ThumbnailConfiguration> {
    let thumbnails = input.thumbnails.as_ref()?;
    let mut channels: Vec<(String, ThumbnailChannel)> = Vec::new();
    for profile in &input.profiles {
        let Some(subscriptions) = &profile.subscriptions else {
            continue;
        };
        for channel in subscriptions {
            let Some(id) = channel.id.as_deref() else {
                continue;
            };
            if channels.iter().any(|(known, _)| known == id) {
                continue;
            }
            let Some(rule) = input.automatic_download_rules.get(id) else {
                continue;
            };
            if !rule.save_thumbnail {
                continue;
            }
            if let Some(enabled_at) = rule.thumbnail_enabled_at {
                channels.push((
                    id.to_string(),
                    ThumbnailChannel {
                        name: channel.name.clone().unwrap_or_default(),
                        rule_enabled_at: enabled_at,
                    },
                ));
            }
        }
    }
    if channels.is_empty() {
        return None;
    }
    Some(ThumbnailConfiguration {
        folder: thumbnails.folder.clone(),
        pattern: thumbnails.pattern.clone(),
        base_url: thumbnails.base_url.clone(),
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, feed_types: Option<Vec<&str>>) -> RefreshChannel {
        RefreshChannel {
            id: Some(id.to_string()),
            feed_types: feed_types.map(|types| types.iter().map(|kind| kind.to_string()).collect()),
            ..RefreshChannel::default()
        }
    }

    fn profile(id: &str, subscriptions: Vec<RefreshChannel>) -> RefreshProfile {
        RefreshProfile {
            id: Some(id.to_string()),
            subscriptions: Some(subscriptions),
            ..RefreshProfile::default()
        }
    }

    fn input() -> RefreshConfigurationInput {
        RefreshConfigurationInput {
            closed_app_refresh_enabled: true,
            intervals: FEED_TYPES
                .iter()
                .map(|kind| (kind.to_string(), NumberLike::Num(1_800_000.0)))
                .collect(),
            ..RefreshConfigurationInput::default()
        }
    }

    #[test]
    fn a_completed_refresh_cannot_become_active_after_its_start_resumes() {
        let mut guard = SubscriptionRefreshStartGuard::new();
        let start = guard.begin();
        guard.finish();
        assert!(!guard.is_current(start));
        let next = guard.begin();
        assert!(guard.is_current(next));
    }

    #[test]
    fn one_schedule_input_per_profile_and_enabled_feed() {
        let mut input = input();
        input.profiles = vec![
            profile(
                "all",
                vec![
                    channel("UC-video", None),
                    channel("UC-short", Some(vec!["shorts"])),
                    channel("UC-video", None),
                ],
            ),
            profile("quiet", vec![channel("UC-post", Some(vec!["posts"]))]),
        ];
        input.intervals = [
            ("videos", "1800000"),
            ("shorts", "3600000"),
            ("live", "0"),
            ("posts", "7200000"),
        ]
        .iter()
        .map(|(kind, value)| (kind.to_string(), NumberLike::Str(value.to_string())))
        .collect();
        input.hidden_feed_types = vec!["posts".to_string()];
        let configuration = create_android_subscription_refresh_configuration(&input);
        assert_eq!(
            configuration.intervals,
            vec![
                ("videos".to_string(), 1_800_000),
                ("shorts".to_string(), 3_600_000),
                ("live".to_string(), 0),
                ("posts".to_string(), 0),
            ]
        );
        assert_eq!(configuration.profiles[0].channels[0].1, vec!["UC-video"]);
        assert_eq!(
            configuration.profiles[0].channels[1].1,
            vec!["UC-video", "UC-short"]
        );
        assert_eq!(configuration.profiles[1].channels[3].1, vec!["UC-post"]);
        assert!(configuration.profiles[1].channels[0].1.is_empty());
    }

    #[test]
    fn opt_out_zeroes_intervals_without_touching_the_selection() {
        let mut input = input();
        input.closed_app_refresh_enabled = false;
        let configuration = create_android_subscription_refresh_configuration(&input);
        assert!(configuration.intervals.iter().all(|(_, value)| *value == 0));
        assert_eq!(input.intervals["videos"], NumberLike::Num(1_800_000.0));
    }

    #[test]
    fn automatic_channels_and_thumbnails_follow_subscriptions() {
        let mut input = input();
        input.profiles = vec![
            profile("all", vec![channel("UC-auto", Some(vec!["posts"]))]),
            profile("filtered", Vec::new()),
            RefreshProfile {
                separate: true,
                ..profile(
                    "separate",
                    vec![RefreshChannel {
                        name: Some("Separate channel".to_string()),
                        ..channel("UC-separate", Some(Vec::new()))
                    }],
                )
            },
        ];
        input.automatic_download_rules = [
            (
                "UC-auto".to_string(),
                RefreshRule {
                    include_videos: true,
                    include_shorts: true,
                    ..RefreshRule::default()
                },
            ),
            (
                "UC-separate".to_string(),
                RefreshRule {
                    include_videos: true,
                    save_thumbnail: true,
                    thumbnail_enabled_at: Some(2000.0),
                    ..RefreshRule::default()
                },
            ),
            (
                "UC-unsubscribed".to_string(),
                RefreshRule {
                    include_videos: true,
                    save_thumbnail: true,
                    thumbnail_enabled_at: Some(1000.0),
                    ..RefreshRule::default()
                },
            ),
        ]
        .into_iter()
        .collect();
        input.thumbnails = Some(ThumbnailSettings {
            folder: "content://folder".to_string(),
            pattern: "%c - %v".to_string(),
            base_url: "https://i.ytimg.com".to_string(),
        });
        let configuration = create_android_subscription_refresh_configuration(&input);
        assert_eq!(configuration.profiles[1].channels[0].1, vec!["UC-auto"]);
        assert_eq!(configuration.profiles[1].channels[1].1, vec!["UC-auto"]);
        assert!(configuration.profiles[1].channels[2].1.is_empty());
        assert_eq!(configuration.profiles[2].channels[0].1, vec!["UC-separate"]);
        let thumbnails = configuration.thumbnails.expect("thumbnails");
        assert_eq!(thumbnails.channels.len(), 1);
        assert_eq!(thumbnails.channels[0].0, "UC-separate");
        assert_eq!(thumbnails.channels[0].1.name, "Separate channel");
        assert_eq!(thumbnails.channels[0].1.rule_enabled_at, 2000.0);
    }

    #[test]
    fn malformed_payloads_acknowledge_and_incomplete_ones_requeue() {
        let mut acknowledged = Vec::new();
        let result = process_android_subscription_refresh_channel_result(
            "result-1",
            || {
                normalize_android_subscription_refresh_payload::<()>(|| {
                    Err("missing post fields".to_string())
                })
                .map_err(RefreshError::Payload)
            },
            |id, forget| acknowledged.push((id.to_string(), forget)),
        );
        assert_eq!(result, Ok(None));
        assert_eq!(acknowledged, vec![("result-1".to_string(), false)]);

        let failed = process_android_subscription_refresh_channel_result(
            "result-1",
            || Err(RefreshError::Other("cache write failed".to_string())),
            |id, forget| acknowledged.push((id.to_string(), forget)),
        );
        assert!(failed.is_err());
        assert_eq!(acknowledged.len(), 1);

        let skipped = process_android_subscription_refresh_channel_result(
            "result-2",
            || {
                Err(RefreshError::Incomplete(
                    AndroidSubscriptionRefreshIncompleteError {
                        cause: "watch page unavailable".to_string(),
                    },
                ))
            },
            |id, forget| acknowledged.push((id.to_string(), forget)),
        )
        .expect("skipped");
        assert!(skipped.is_some());
        assert_eq!(acknowledged[1], ("result-2".to_string(), true));
    }

    #[test]
    fn channel_groups_keep_order() {
        let results: Vec<(String, &str)> =
            vec![("A".into(), "a1"), ("B".into(), "b1"), ("A".into(), "a2")];
        assert_eq!(
            channel_result_groups(&results),
            vec![
                ("A".to_string(), vec!["a1", "a2"]),
                ("B".to_string(), vec!["b1"]),
            ]
        );
    }
}
