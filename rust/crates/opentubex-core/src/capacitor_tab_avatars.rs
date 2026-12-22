//! Port of the pure cache logic in `src/renderer/tabs/capacitorTabAvatars.js`:
//! which tabs have avatars, when they download, refresh, restore, or are
//! released, and how small the stored copy is.
//!
//! Caller boundary: Vue reactivity and the store watch, fetching the avatar
//! (`fetchCapacitorAvatarDataUrl` through the Invidious instance when the
//! backend asks for it), image decoding and canvas shrinking, the stored
//! image files (`capacitorTabImageStorage`), known-avatar lookup
//! (`getKnownTabAvatarUrl`), and connection events all stay with the
//! caller. It supplies each tab's route path, incognito flag, and known
//! remote URL, executes the downloads and storage removals a [`SyncPlan`]
//! asks for, and reports each download's outcome back with its token.
//!
//! The unit tests mirror the decision-level cases of
//! `tests/unit/capacitor-tab-avatars.test.mjs` (store small and restore,
//! replace and release, clear during startup, clear during a download,
//! damaged stored entries); the filesystem and canvas parts of those cases
//! stay with the caller.

/// Stored-image name prefix for avatars.
pub const AVATAR_PREFIX: &str = "avatar-";
/// Large enough for the avatar in a phone tab card on a high-density
/// screen.
pub const AVATAR_SIZE: u32 = 176;

/// The avatar key of a tab path: channel tabs share their channel's
/// avatar, watch tabs use their creator's. Mirrors
/// `/^\/(channel|watch)\/([\w-]+)/`, so a trailing path segment is fine and
/// the ID stops at the first character outside `[\w-]`.
pub fn avatar_key(path: Option<&str>) -> Option<String> {
    let path = path?;
    let (kind, rest) = if let Some(rest) = path.strip_prefix("/channel/") {
        ("channel", rest)
    } else if let Some(rest) = path.strip_prefix("/watch/") {
        ("video", rest)
    } else {
        return None;
    };
    let id: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if id.is_empty() {
        return None;
    }
    Some(format!("{kind}-{id}"))
}

/// The route path the known-avatar lookup is asked about for a key: the
/// inverse of [`avatar_key`], with video keys mapping back to watch paths.
pub fn remote_lookup_path(key: &str) -> String {
    let separator = key.find('-').unwrap_or(key.len());
    let (kind, id) = key.split_at(separator);
    let id = id.strip_prefix('-').unwrap_or(id);
    let route = if kind == "channel" {
        "channel"
    } else {
        "watch"
    };
    format!("/{route}/{id}")
}

/// Protocol-relative avatar URLs become HTTPS; anything else passes
/// through unchanged.
pub fn normalize_remote_url(url: Option<&str>) -> Option<String> {
    url.map(|url| match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    })
}

/// The canvas size for the stored copy: scaled down to fit
/// [`AVATAR_SIZE`] on the longer side, never up, each side at least 1.
/// Rounding is the source's `Math.round` (half up) on positive values.
pub fn shrink_dimensions(natural_width: u32, natural_height: u32) -> (u32, u32) {
    let longest = natural_width.max(natural_height).max(1) as f64;
    let scale = (AVATAR_SIZE as f64 / longest).min(1.0);
    let side = |natural: u32| ((natural as f64 * scale).round() as u32).max(1);
    (side(natural_width), side(natural_height))
}

/// JPEG keeps the usual photo avatars small; other formats may be
/// transparent and stay PNG. Returns the canvas type and quality.
pub fn shrink_format(data_url: &str) -> (&'static str, Option<f64>) {
    if data_url.starts_with("data:image/jpeg") {
        ("image/jpeg", Some(0.85))
    } else {
        ("image/png", None)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvatarEntry {
    pub source: String,
    pub image: String,
}

/// One open tab, reduced to what syncing decides on. `remote_url` is the
/// known avatar URL for the tab's key, already normalized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    pub path: Option<String>,
    pub incognito: bool,
    pub remote_url: Option<String>,
}

/// What one sync asks the caller to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncPlan {
    /// Stored-image names to remove: avatars no open tab uses anymore.
    pub remove_stored: Vec<String>,
    /// Avatars to download now, as (key, source) pairs.
    pub downloads: Vec<(String, String)>,
}

/// A download in flight. The revision is the discard revision it started
/// under; a clear (or a newer source for the key) makes its result
/// obsolete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadToken {
    pub key: String,
    pub source: String,
    pub revision: u64,
}

/// What a finished download asks the caller to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletePlan {
    /// The result was current and accepted into the cache.
    pub accepted: bool,
    /// Persist this entry under this stored-image name. Avatars only
    /// incognito tabs show stay in memory, so this is `None` for them.
    pub store: Option<(String, AvatarEntry)>,
    /// The download failed or produced nothing and waits for the
    /// connection to come back.
    pub failed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AvatarCache {
    avatars: Vec<(String, AvatarEntry)>,
    attempted: Vec<(String, String)>,
    failed: Vec<String>,
    discard_revision: u64,
    restored: bool,
    disposed: bool,
}

impl AvatarCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The stored avatar of a channel or watch tab, available offline and
    /// after restarts.
    pub fn avatar_for_path(&self, path: Option<&str>) -> Option<&str> {
        let key = avatar_key(path)?;
        self.avatars
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, entry)| entry.image.as_str())
    }

    /// Pending downloads are discarded; open tabs refill the cache as they
    /// are used. Bumping the revision keeps a slow disk read or download
    /// from bringing cleared avatars back.
    pub fn clear(&mut self) {
        self.discard_revision += 1;
        self.avatars.clear();
        self.attempted.clear();
    }

    pub fn revision(&self) -> u64 {
        self.discard_revision
    }

    pub fn mark_restored(&mut self) {
        self.restored = true;
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    /// Restores stored avatars after a restart. Entries whose source is
    /// not a string are damaged and removed instead of being skipped
    /// forever; entries already in memory win. A restore that started
    /// before a clear (or after disposal) applies nothing. Returns the
    /// stored-image names to remove.
    pub fn restore(
        &mut self,
        started_revision: u64,
        stored: Vec<(String, Option<String>, String)>,
    ) -> Vec<String> {
        if self.disposed || started_revision != self.discard_revision {
            return Vec::new();
        }
        let mut remove = Vec::new();
        for (name, source, image) in stored {
            let key = name
                .strip_prefix(AVATAR_PREFIX)
                .unwrap_or(&name)
                .to_string();
            match source {
                None => remove.push(name),
                Some(source) => {
                    if !self.avatars.iter().any(|(k, _)| *k == key) {
                        self.avatars.push((key, AvatarEntry { source, image }));
                    }
                }
            }
        }
        remove
    }

    /// Keeps a small copy of every open tab's avatar and drops the ones no
    /// open tab uses. Does nothing until the restore finished. Each source
    /// is tried once; a page reporting a new picture refreshes it, and a
    /// non-HTTPS source is never downloaded.
    pub fn sync(&mut self, tabs: &[Tab]) -> SyncPlan {
        let mut plan = SyncPlan::default();
        if !self.restored || self.disposed {
            return plan;
        }
        let mut keys: Vec<String> = Vec::new();
        for tab in tabs {
            if let Some(key) = avatar_key(tab.path.as_deref()) {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        self.attempted.retain(|(key, _)| keys.contains(key));
        let mut kept = Vec::new();
        for (key, entry) in self.avatars.drain(..) {
            if keys.contains(&key) {
                kept.push((key, entry));
            } else {
                plan.remove_stored.push(format!("{AVATAR_PREFIX}{key}"));
            }
        }
        self.avatars = kept;
        for key in &keys {
            let source = tabs
                .iter()
                .find(|tab| avatar_key(tab.path.as_deref()).as_deref() == Some(key.as_str()))
                .and_then(|tab| tab.remote_url.clone());
            let Some(source) = source else { continue };
            if !source.starts_with("https:")
                || self
                    .avatars
                    .iter()
                    .any(|(k, entry)| k == key && entry.source == source)
                || self
                    .attempted
                    .iter()
                    .any(|(k, tried)| k == key && *tried == source)
            {
                continue;
            }
            match self.attempted.iter_mut().find(|(k, _)| k == key) {
                Some((_, tried)) => *tried = source.clone(),
                None => self.attempted.push((key.clone(), source.clone())),
            }
            plan.downloads.push((key.clone(), source));
        }
        plan
    }

    /// The token for a download a [`SyncPlan`] asked for.
    pub fn download_token(&self, key: &str, source: &str) -> DownloadToken {
        DownloadToken {
            key: key.to_string(),
            source: source.to_string(),
            revision: self.discard_revision,
        }
    }

    fn is_current(&self, token: &DownloadToken) -> bool {
        !self.disposed
            && token.revision == self.discard_revision
            && self
                .attempted
                .iter()
                .any(|(k, source)| k == &token.key && source == &token.source)
    }

    /// A download produced a shrunk image (`Some`) or nothing (`None`).
    /// Obsolete results are dropped; a current empty result waits for the
    /// connection. An accepted avatar persists only when a non-incognito
    /// tab shows it.
    pub fn complete_download(
        &mut self,
        token: &DownloadToken,
        image: Option<String>,
        tabs: &[Tab],
    ) -> CompletePlan {
        if !self.is_current(token) {
            return CompletePlan::default();
        }
        let Some(image) = image else {
            if !self.failed.contains(&token.key) {
                self.failed.push(token.key.clone());
            }
            return CompletePlan {
                failed: true,
                ..CompletePlan::default()
            };
        };
        let entry = AvatarEntry {
            source: token.source.clone(),
            image,
        };
        match self.avatars.iter_mut().find(|(k, _)| k == &token.key) {
            Some((_, existing)) => *existing = entry.clone(),
            None => self.avatars.push((token.key.clone(), entry.clone())),
        }
        let shown_openly = tabs.iter().any(|tab| {
            !tab.incognito && avatar_key(tab.path.as_deref()).as_deref() == Some(&token.key)
        });
        CompletePlan {
            accepted: true,
            store: shown_openly.then(|| (format!("{AVATAR_PREFIX}{}", token.key), entry)),
            failed: false,
        }
    }

    /// A download threw: a current one waits for the connection, an
    /// obsolete one is forgotten. The caller logs either way.
    pub fn fail_download(&mut self, token: &DownloadToken) -> bool {
        if self.is_current(token) && !self.failed.contains(&token.key) {
            self.failed.push(token.key.clone());
            true
        } else {
            false
        }
    }

    /// The connection came back: failed downloads may be tried again, so
    /// their attempted marks go and the caller syncs. Going offline, or
    /// having nothing failed, changes nothing.
    pub fn retry_failed(&mut self, online: bool) -> bool {
        if !online || self.failed.is_empty() {
            return false;
        }
        let failed = std::mem::take(&mut self.failed);
        self.attempted.retain(|(key, _)| !failed.contains(key));
        true
    }
}

/// Whether initializing does anything: only on Capacitor.
pub fn should_initialize(is_capacitor: bool) -> bool {
    is_capacitor
}

/// The store-watch key: the presented tab plus each tab's avatar key and
/// remote URL, so switching tabs counts as use and avatars cleared from
/// Storage settings return. Tabs without a key contribute an empty part,
/// as the source's `null` entries do in the join.
pub fn watch_key(presented_tab_id: &str, tabs: &[Tab]) -> String {
    let mut parts = vec![presented_tab_id.to_string()];
    for tab in tabs {
        parts.push(match avatar_key(tab.path.as_deref()) {
            Some(key) => format!("{key}:{}", tab.remote_url.as_deref().unwrap_or("null")),
            None => String::new(),
        });
    }
    parts.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";
    const REMOTE: &str = "https://yt3.ggpht.com/avatar=s900";

    fn channel_tab(remote: Option<&str>) -> Tab {
        Tab {
            path: Some(format!("/channel/{CHANNEL}/videos")),
            incognito: false,
            remote_url: remote.map(str::to_string),
        }
    }

    fn ready_cache() -> AvatarCache {
        let mut cache = AvatarCache::new();
        cache.mark_restored();
        cache
    }

    #[test]
    fn avatar_keys_follow_the_route_shape() {
        assert_eq!(
            avatar_key(Some(&format!("/channel/{CHANNEL}/videos"))).as_deref(),
            Some(&*format!("channel-{CHANNEL}"))
        );
        assert_eq!(
            avatar_key(Some("/watch/abc-DEF_123?t=1")).as_deref(),
            Some("video-abc-DEF_123")
        );
        assert_eq!(avatar_key(Some("/channel/")), None);
        assert_eq!(avatar_key(Some("/subscriptions")), None);
        assert_eq!(avatar_key(None), None);
        assert_eq!(remote_lookup_path("video-abc"), "/watch/abc");
        assert_eq!(remote_lookup_path("channel-UCx"), "/channel/UCx");
        assert_eq!(
            normalize_remote_url(Some("//yt3.ggpht.com/a")).as_deref(),
            Some("https://yt3.ggpht.com/a")
        );
        assert_eq!(
            normalize_remote_url(Some("https://x")),
            Some("https://x".into())
        );
        assert_eq!(normalize_remote_url(None), None);
    }

    #[test]
    fn shrink_keeps_the_longer_side_at_the_cap() {
        assert_eq!(shrink_dimensions(900, 900), (176, 176));
        assert_eq!(shrink_dimensions(352, 176), (176, 88));
        assert_eq!(shrink_dimensions(100, 50), (100, 50), "never scaled up");
        assert_eq!(shrink_dimensions(10_000, 1), (176, 1), "at least one pixel");
        assert_eq!(
            shrink_format("data:image/jpeg;base64,x"),
            ("image/jpeg", Some(0.85))
        );
        assert_eq!(
            shrink_format("data:image/png;base64,x"),
            ("image/png", None)
        );
    }

    #[test]
    fn download_store_restore_without_redownloading() {
        let mut cache = ready_cache();
        let tabs = vec![channel_tab(Some(REMOTE))];
        let plan = cache.sync(&tabs);
        assert_eq!(
            plan.downloads,
            vec![(format!("channel-{CHANNEL}"), REMOTE.into())]
        );
        // The same source is not tried twice.
        assert!(cache.sync(&tabs).downloads.is_empty());
        let token = cache.download_token(&format!("channel-{CHANNEL}"), REMOTE);
        let done =
            cache.complete_download(&token, Some("data:image/jpeg;base64,176x176".into()), &tabs);
        assert!(done.accepted);
        assert_eq!(
            done.store.as_ref().map(|(name, _)| name.as_str()),
            Some(&*format!("avatar-channel-{CHANNEL}"))
        );
        assert_eq!(
            cache.avatar_for_path(Some(&format!("/channel/{CHANNEL}"))),
            Some("data:image/jpeg;base64,176x176")
        );
        // After a restart the stored copy restores and nothing downloads.
        let stored = vec![(
            format!("avatar-channel-{CHANNEL}"),
            Some(REMOTE.to_string()),
            "data:image/jpeg;base64,176x176".to_string(),
        )];
        let mut restarted = AvatarCache::new();
        let revision = restarted.revision();
        assert!(restarted.restore(revision, stored).is_empty());
        restarted.mark_restored();
        assert!(restarted.sync(&tabs).downloads.is_empty());
        assert_eq!(
            restarted.avatar_for_path(Some(&format!("/channel/{CHANNEL}"))),
            Some("data:image/jpeg;base64,176x176")
        );
    }

    #[test]
    fn new_avatar_replaces_and_closed_tabs_release() {
        let mut cache = ready_cache();
        let tabs = vec![channel_tab(Some(REMOTE))];
        let plan = cache.sync(&tabs);
        let token = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        cache.complete_download(&token, Some("old".into()), &tabs);
        let new_remote = "https://yt3.ggpht.com/new-avatar=s176";
        let tabs = vec![channel_tab(Some(new_remote))];
        let plan = cache.sync(&tabs);
        assert_eq!(plan.downloads.len(), 1, "a new picture refreshes");
        let token = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        let done = cache.complete_download(&token, Some("new".into()), &tabs);
        assert_eq!(done.store.unwrap().1.source, new_remote);
        // Closing every tab releases the avatar and its stored copy.
        let plan = cache.sync(&[]);
        assert_eq!(
            plan.remove_stored,
            vec![format!("avatar-channel-{CHANNEL}")]
        );
        assert_eq!(
            cache.avatar_for_path(Some(&format!("/channel/{CHANNEL}"))),
            None
        );
    }

    #[test]
    fn clear_discards_restore_and_in_flight_downloads() {
        let mut cache = AvatarCache::new();
        let started = cache.revision();
        cache.clear();
        let stored = vec![(
            format!("avatar-channel-{CHANNEL}"),
            Some(REMOTE.to_string()),
            "old".to_string(),
        )];
        assert!(cache.restore(started, stored).is_empty());
        cache.mark_restored();
        assert_eq!(
            cache.avatar_for_path(Some(&format!("/channel/{CHANNEL}"))),
            None
        );
        // A download started before a clear cannot bring the avatar back,
        // but tab use after the clear starts a fresh one.
        let tabs = vec![channel_tab(Some(REMOTE))];
        let plan = cache.sync(&tabs);
        let stale = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        cache.clear();
        let plan = cache.sync(&tabs);
        assert_eq!(plan.downloads.len(), 1);
        let fresh = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        assert!(
            !cache
                .complete_download(&stale, Some("old".into()), &tabs)
                .accepted
        );
        assert_eq!(
            cache.avatar_for_path(Some(&format!("/channel/{CHANNEL}"))),
            None
        );
        assert!(
            cache
                .complete_download(&fresh, Some("new".into()), &tabs)
                .accepted
        );
    }

    #[test]
    fn damaged_stored_entries_are_removed() {
        let mut cache = AvatarCache::new();
        let revision = cache.revision();
        let remove = cache.restore(
            revision,
            vec![
                ("avatar-channel-UCb".into(), None, "x".into()),
                (
                    "avatar-channel-UCc".into(),
                    Some(REMOTE.into()),
                    "img".into(),
                ),
            ],
        );
        assert_eq!(remove, vec!["avatar-channel-UCb"]);
        assert_eq!(cache.avatar_for_path(Some("/channel/UCc")), Some("img"));
    }

    #[test]
    fn failures_wait_for_the_connection_and_incognito_stays_in_memory() {
        let mut cache = ready_cache();
        let mut tab = channel_tab(Some(REMOTE));
        tab.incognito = true;
        let tabs = vec![tab];
        let plan = cache.sync(&tabs);
        let token = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        let done = cache.complete_download(&token, None, &tabs);
        assert!(done.failed && !done.accepted);
        assert!(!cache.retry_failed(false), "offline changes nothing");
        assert!(cache.retry_failed(true));
        let plan = cache.sync(&tabs);
        assert_eq!(plan.downloads.len(), 1, "the failed source is retried");
        let token = cache.download_token(&plan.downloads[0].0, &plan.downloads[0].1);
        let done = cache.complete_download(&token, Some("img".into()), &tabs);
        assert!(done.accepted);
        assert!(
            done.store.is_none(),
            "incognito-only avatars are not persisted"
        );
        // Non-HTTPS sources never download.
        let mut cache = ready_cache();
        let tabs = vec![channel_tab(Some("http://yt3.ggpht.com/a"))];
        assert!(cache.sync(&tabs).downloads.is_empty());
    }

    #[test]
    fn sync_waits_for_restore_and_watch_key_tracks_use() {
        let mut cache = AvatarCache::new();
        let tabs = vec![channel_tab(Some(REMOTE))];
        assert!(cache.sync(&tabs).downloads.is_empty(), "not restored yet");
        assert!(!should_initialize(false));
        assert!(should_initialize(true));
        let key = watch_key("tab", &tabs);
        assert_eq!(key, format!("tab\nchannel-{CHANNEL}:{REMOTE}"));
        assert_ne!(
            key,
            watch_key("other", &tabs),
            "switching tabs counts as use"
        );
    }
}
