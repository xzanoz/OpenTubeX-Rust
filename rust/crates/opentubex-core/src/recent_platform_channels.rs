//! Recently shown channel pages of other platforms, ported from
//! `src/renderer/helpers/recentPlatformChannels.js`. The unit tests below
//! mirror `tests/unit/recent-platform-channels.test.mjs`.
//!
//! The JavaScript module keeps its cache in module state and reads
//! `Date.now()`; here the cache is an explicit value and the caller passes
//! the current time in milliseconds, so expiry stays testable.

use std::collections::BTreeMap;

const MAX_CHANNELS: usize = 10;
/// Long enough to go back from what the channel's page led to.
const MAX_AGE_MS: i64 = 5 * 60_000;

/// A load of a channel, in the order loads started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelLoad {
    pub order: u64,
    pub saved_at: i64,
}

/// One loaded tab page of a channel; only its result count matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformPage<T> {
    pub results: Vec<T>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentChannel<C, T> {
    pub channel: C,
    pub pages: BTreeMap<String, PlatformPage<T>>,
    pub order: u64,
    pub saved_at: i64,
}

#[derive(Debug, Clone)]
pub struct RecentPlatformChannels<C, T> {
    /// Oldest first.
    recent: Vec<(String, RecentChannel<C, T>)>,
    /// The last reload of each channel, which keeps the pages of loads that
    /// started before it from coming back, until those loads have expired.
    reloads: Vec<(String, ChannelLoad)>,
    last_order: u64,
}

impl<C: Clone, T: Clone> Default for RecentPlatformChannels<C, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Clone, T: Clone> RecentPlatformChannels<C, T> {
    pub fn new() -> Self {
        Self {
            recent: Vec::new(),
            reloads: Vec::new(),
            last_order: 0,
        }
    }

    pub fn start_channel_load(&mut self, now: i64) -> ChannelLoad {
        self.last_order += 1;
        ChannelLoad {
            order: self.last_order,
            saved_at: now,
        }
    }

    fn is_expired(saved_at: i64, now: i64) -> bool {
        now - saved_at > MAX_AGE_MS
    }

    fn position(entries: &[(String, impl Sized)], key: &str) -> Option<usize> {
        entries.iter().position(|(other, _)| other == key)
    }

    /// `id` is the ID the page was opened with.
    pub fn get_recent_channel(
        &self,
        platform: &str,
        id: &str,
        now: i64,
    ) -> Option<&RecentChannel<C, T>> {
        let key = format!("{platform}:{id}");
        self.recent
            .iter()
            .find(|(other, _)| *other == key)
            .map(|(_, entry)| entry)
            .filter(|entry| !Self::is_expired(entry.saved_at, now))
    }

    /// Keeps the loaded pages of a channel, unless they are too old or the
    /// channel was loaded again or reloaded since. `load` is the load that
    /// showed the channel.
    pub fn remember_channel(
        &mut self,
        platform: &str,
        id: &str,
        channel: C,
        pages: BTreeMap<String, PlatformPage<T>>,
        load: ChannelLoad,
        now: i64,
    ) {
        let key = format!("{platform}:{id}");
        let saved = Self::position(&self.recent, &key).map(|at| self.recent[at].1.clone());
        let reload_order = self
            .reloads
            .iter()
            .find(|(other, _)| *other == key)
            .map_or(0, |(_, reload)| reload.order);
        if Self::is_expired(load.saved_at, now)
            || saved
                .as_ref()
                .map_or(0, |entry| entry.order)
                .max(reload_order)
                > load.order
        {
            return;
        }
        // Views of the same load only add pages, so a view that is behind on
        // a tab keeps the other view's further pages.
        let mut merged = pages;
        if let Some(saved) = saved.filter(|entry| entry.order == load.order) {
            for (tab, page) in saved.pages {
                if page.results.len() > merged.get(&tab).map_or(0, |other| other.results.len()) {
                    merged.insert(tab, page);
                }
            }
        }
        // Moves it to the end, as the most recent.
        if let Some(at) = Self::position(&self.recent, &key) {
            self.recent.remove(at);
        }
        self.recent.push((
            key,
            RecentChannel {
                channel,
                pages: merged,
                order: load.order,
                saved_at: load.saved_at,
            },
        ));
        if self.recent.len() > MAX_CHANNELS {
            self.recent.remove(0);
        }
    }

    /// Forgets a channel that reloads, before it loads again.
    pub fn forget_channel(&mut self, platform: &str, id: &str, now: i64) {
        let key = format!("{platform}:{id}");
        if let Some(at) = Self::position(&self.recent, &key) {
            self.recent.remove(at);
        }
        self.reloads
            .retain(|(_, reload)| !Self::is_expired(reload.saved_at, now));
        let load = self.start_channel_load(now);
        if let Some(at) = Self::position(&self.reloads, &key) {
            self.reloads.remove(at);
        }
        self.reloads.push((key, load));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Cache = RecentPlatformChannels<&'static str, &'static str>;

    fn page(title: &'static str) -> PlatformPage<&'static str> {
        PlatformPage {
            results: vec![title],
            continuation: None,
        }
    }

    fn pages(titles: &[&'static str]) -> PlatformPage<&'static str> {
        PlatformPage {
            results: titles.to_vec(),
            continuation: Some("next".to_string()),
        }
    }

    fn videos(title: &'static str) -> BTreeMap<String, PlatformPage<&'static str>> {
        BTreeMap::from([("videos".to_string(), page(title))])
    }

    fn title(cache: &Cache, id: &str, now: i64) -> Option<&'static str> {
        cache
            .get_recent_channel("peertube", id, now)
            .and_then(|entry| entry.pages.get("videos"))
            .and_then(|page| page.results.first().copied())
    }

    #[test]
    fn keeps_pages_of_a_reloaded_channel_not_those_of_loads_that_started_before() {
        // In the same millisecond, and with more channels saved than the
        // cache keeps.
        let now = 1_000_000;
        let mut cache = Cache::new();
        let before = cache.start_channel_load(now);
        cache.remember_channel("peertube", "a", "channel", videos("old"), before, now);

        cache.forget_channel("peertube", "a", now);
        assert_eq!(title(&cache, "a", now), None);
        for index in 0..20 {
            let load = cache.start_channel_load(now);
            cache.remember_channel(
                "peertube",
                &format!("other-{index}"),
                "channel",
                BTreeMap::new(),
                load,
                now,
            );
        }
        // Another view's request that started before the reload.
        cache.remember_channel("peertube", "a", "channel", videos("old"), before, now);
        assert_eq!(title(&cache, "a", now), None);

        let reload = cache.start_channel_load(now);
        cache.remember_channel("peertube", "a", "channel", videos("new"), reload, now);
        cache.remember_channel("peertube", "a", "channel", videos("old"), before, now);
        assert_eq!(title(&cache, "a", now), Some("new"));
    }

    #[test]
    fn lets_channel_pages_expire_with_their_first_load() {
        let now = 1_000_000;
        let mut cache = Cache::new();
        let load = cache.start_channel_load(now);
        cache.remember_channel("peertube", "b", "channel", videos("first"), load, now);

        let later = now + 6 * 60_000;
        assert_eq!(title(&cache, "b", later), None);
        // A page the view loaded later doesn't make it new again.
        cache.remember_channel("peertube", "b", "channel", videos("later"), load, later);
        assert_eq!(title(&cache, "b", later), None);
    }

    #[test]
    fn keeps_the_further_pages_of_a_tab_when_another_view_of_the_same_load_saves() {
        let now = 1_000_000;
        let mut cache = Cache::new();
        let load = cache.start_channel_load(now);
        cache.remember_channel(
            "peertube",
            "c",
            "channel",
            BTreeMap::from([("videos".to_string(), pages(&["1"]))]),
            load,
            now,
        );
        // One view loads the next page of videos, and another, restored
        // before, then loads its clips.
        cache.remember_channel(
            "peertube",
            "c",
            "channel",
            BTreeMap::from([("videos".to_string(), pages(&["1", "2"]))]),
            load,
            now,
        );
        cache.remember_channel(
            "peertube",
            "c",
            "channel",
            BTreeMap::from([
                ("videos".to_string(), pages(&["1"])),
                ("clips".to_string(), pages(&["clip"])),
            ]),
            load,
            now,
        );
        let saved = cache.get_recent_channel("peertube", "c", now).unwrap();
        assert_eq!(saved.pages["videos"].results.len(), 2);
        assert_eq!(saved.pages["clips"].results.len(), 1);
    }
}
