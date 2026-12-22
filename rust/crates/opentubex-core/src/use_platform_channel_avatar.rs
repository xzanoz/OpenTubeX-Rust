//! Port of `src/renderer/composables/usePlatformChannelAvatar.js`.
//!
//! Caller boundary: Vue reactivity and watchers, platform metadata
//! lookup, the followed-channel lookup, the channel key, and
//! `fetchChannelInfo` stay with the caller. This module owns which
//! avatar is already known, whether an unknown one may load, and the
//! generation guard that drops stale fetch results.

/// The channel an item belongs to, as the caller resolved it from the
/// platform metadata: `platform` is the metadata's own ID, `heavy`
/// marks platforms with heavy channel pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarChannel<'a> {
    pub platform: &'a str,
    pub id: &'a str,
    pub heavy: bool,
}

/// Resolve the item's channel. Both the platform and the channel ID
/// must be present and non-empty (empty strings are falsy in the
/// source) and the platform must be known; `metadata` is the caller's
/// lookup result for the platform, as `(platform_id, heavy)`.
pub fn resolve_channel<'a>(
    platform: Option<&str>,
    channel_id: Option<&'a str>,
    metadata: Option<(&'a str, bool)>,
) -> Option<AvatarChannel<'a>> {
    platform.filter(|platform| !platform.is_empty())?;
    let channel_id = channel_id.filter(|id| !id.is_empty())?;
    let (platform_id, heavy) = metadata?;
    Some(AvatarChannel {
        platform: platform_id,
        id: channel_id,
        heavy,
    })
}

/// The avatar already known without loading: the one the item's list
/// came with, else the followed channel's. Empty strings are falsy
/// and fall through, as in the source's `||` chain.
pub fn known_avatar<'a>(
    item_avatar: Option<&'a str>,
    followed_avatar: Option<&'a str>,
) -> Option<&'a str> {
    item_avatar
        .filter(|avatar| !avatar.is_empty())
        .or_else(|| followed_avatar.filter(|avatar| !avatar.is_empty()))
}

/// Whether an unknown avatar may be loaded for this channel: list
/// items do not load avatars from platforms with heavy channel pages.
/// The caller turns a `true` here into the channel key it fetches by.
pub fn may_load(channel: Option<&AvatarChannel>, in_list: bool) -> bool {
    match channel {
        Some(channel) => !(in_list && channel.heavy),
        None => false,
    }
}

/// A fetch the caller should start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarFetch {
    /// Generation the result must still match to be applied.
    pub generation: u64,
    /// List items load theirs behind each other.
    pub throttle: bool,
}

/// One item's avatar state and its generation counter.
#[derive(Debug, Default)]
pub struct PlatformChannelAvatar {
    generation: u64,
    avatar: Option<String>,
}

impl PlatformChannelAvatar {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn avatar(&self) -> Option<&str> {
        self.avatar.as_deref()
    }

    /// The watcher ran: bump the generation, show the known avatar at
    /// once, and start a fetch only when none is known, loading is
    /// allowed for the channel, and the caller enabled it.
    pub fn watch(
        &mut self,
        known: Option<&str>,
        load_allowed: bool,
        enabled: bool,
        in_list: bool,
    ) -> Option<AvatarFetch> {
        self.generation += 1;
        self.avatar = known.map(str::to_owned);
        if known.is_some() || !load_allowed || !enabled {
            return None;
        }
        Some(AvatarFetch {
            generation: self.generation,
            throttle: in_list,
        })
    }

    /// Whether a fetch of this generation is still wanted, for the
    /// caller's `isWanted` check while it waits its turn.
    pub fn is_wanted(&self, generation: u64) -> bool {
        generation == self.generation
    }

    /// A fetch settled: apply its thumbnail (or clear the avatar when
    /// it has none) only while its generation is still current.
    /// Returns whether it was applied.
    pub fn complete(&mut self, generation: u64, thumbnail: Option<&str>) -> bool {
        if !self.is_wanted(generation) {
            return false;
        }
        self.avatar = thumbnail.map(str::to_owned);
        true
    }

    /// Unmounting invalidates any fetch still in flight.
    pub fn unmount(&mut self) {
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_needs_platform_id_and_known_metadata() {
        assert_eq!(
            resolve_channel(Some("twitch"), Some("chan"), Some(("twitch", true))),
            Some(AvatarChannel {
                platform: "twitch",
                id: "chan",
                heavy: true
            })
        );
        assert_eq!(
            resolve_channel(None, Some("chan"), Some(("twitch", false))),
            None
        );
        assert_eq!(
            resolve_channel(Some(""), Some("chan"), Some(("twitch", false))),
            None
        );
        assert_eq!(
            resolve_channel(Some("twitch"), Some(""), Some(("twitch", false))),
            None
        );
        assert_eq!(
            resolve_channel(Some("twitch"), None, Some(("twitch", false))),
            None
        );
        assert_eq!(resolve_channel(Some("unknown"), Some("chan"), None), None);
    }

    #[test]
    fn known_avatar_prefers_the_item_then_the_followed_channel() {
        assert_eq!(known_avatar(Some("item"), Some("followed")), Some("item"));
        assert_eq!(known_avatar(Some(""), Some("followed")), Some("followed"));
        assert_eq!(known_avatar(None, Some("")), None);
        assert_eq!(known_avatar(None, None), None);
    }

    #[test]
    fn heavy_platforms_do_not_load_in_lists() {
        let heavy = AvatarChannel {
            platform: "p",
            id: "c",
            heavy: true,
        };
        let light = AvatarChannel {
            platform: "p",
            id: "c",
            heavy: false,
        };
        assert!(!may_load(Some(&heavy), true));
        assert!(may_load(Some(&heavy), false));
        assert!(may_load(Some(&light), true));
        assert!(!may_load(None, false));
    }

    #[test]
    fn watch_shows_known_and_fetches_only_when_allowed() {
        let mut state = PlatformChannelAvatar::new();
        assert_eq!(state.watch(Some("known"), true, true, true), None);
        assert_eq!(state.avatar(), Some("known"));

        assert_eq!(state.watch(None, false, true, true), None);
        assert_eq!(state.avatar(), None);
        assert_eq!(state.watch(None, true, false, true), None);

        let fetch = state.watch(None, true, true, true).expect("fetch starts");
        assert!(fetch.throttle);
        let fetch = state.watch(None, true, true, false).expect("fetch starts");
        assert!(!fetch.throttle);
    }

    #[test]
    fn stale_and_unmounted_fetches_are_dropped() {
        let mut state = PlatformChannelAvatar::new();
        let first = state.watch(None, true, true, true).expect("fetch");
        let second = state.watch(None, true, true, true).expect("fetch");
        assert!(!state.is_wanted(first.generation));
        assert!(!state.complete(first.generation, Some("stale")));
        assert_eq!(state.avatar(), None);
        assert!(state.complete(second.generation, Some("fresh")));
        assert_eq!(state.avatar(), Some("fresh"));

        let third = state.watch(None, true, true, true).expect("fetch");
        state.unmount();
        assert!(!state.complete(third.generation, Some("late")));
        // A settled fetch without a thumbnail clears the avatar.
        let fourth = state.watch(Some("known"), true, true, true);
        assert_eq!(fourth, None);
        let fifth = state.watch(None, true, true, true).expect("fetch");
        assert!(state.complete(fifth.generation, None));
        assert_eq!(state.avatar(), None);
    }
}
