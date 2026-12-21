//! Capacitor tab preview cache, ported from
//! `src/renderer/tabs/capacitorPreviewCache.js`.
//! The unit tests below mirror `tests/unit/capacitor-preview-cache.test.mjs`.
//!
//! Last-seen images stay on this device and never enter persisted/synced
//! tabs. The caller owns the native capture and the disk mirror: methods
//! return [`StorageOp`]s for it to apply, and a capture runs between
//! [`CapacitorPreviewCache::begin_capture`] and
//! [`CapacitorPreviewCache::finish_capture`]. Images keep the grayscale
//! filter they were captured with and only show while it matches.

/// One cached preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewEntry {
    pub route: String,
    pub image: String,
    pub filter: String,
}

/// A preview read back from storage. `route` is `None` for a stored
/// entry without one; `filter` is `None` when it was stored before
/// filters were tracked (or not as a string).
#[derive(Debug, Clone, PartialEq)]
pub struct StoredPreview {
    pub route: Option<String>,
    pub image: String,
    pub filter: Option<String>,
    pub captured_at: f64,
}

/// A tab as the cache sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTab {
    pub id: String,
    pub route: Option<String>,
    pub is_incognito: bool,
}

impl PreviewTab {
    pub fn new(id: &str, route: &str) -> Self {
        Self {
            id: id.to_string(),
            route: Some(route.to_string()),
            is_incognito: false,
        }
    }
}

/// A change for the caller to mirror to disk.
#[derive(Debug, Clone, PartialEq)]
pub enum StorageOp {
    Write {
        id: String,
        route: String,
        image: String,
        filter: String,
        captured_at: f64,
    },
    Remove(String),
}

/// An in-flight capture, handed back to
/// [`CapacitorPreviewCache::finish_capture`] with its image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCapture {
    generation: u64,
    tab: PreviewTab,
    route: String,
    filter: String,
}

/// A capture request that arrived while another was in flight. After
/// that capture finishes, [`CapacitorPreviewCache::resume_capture`]
/// decides whether this request still runs its own capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingCapture {
    revision: u64,
    previous_generation: u64,
    tab: PreviewTab,
}

/// What a capture request should do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureStart {
    /// Run the native capture, then finish with this token.
    Started(PendingCapture),
    /// Wait for the in-flight capture, then resume with this token.
    Waiting(WaitingCapture),
}

#[derive(Debug, Clone)]
pub struct CapacitorPreviewCache {
    entries: Vec<(String, PreviewEntry)>,
    limit: usize,
    generation: u64,
    pending_generation: Option<u64>,
}

impl Default for CapacitorPreviewCache {
    fn default() -> Self {
        Self::new(24)
    }
}

impl CapacitorPreviewCache {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: Vec::new(),
            limit,
            generation: 0,
            pending_generation: None,
        }
    }

    /// Cached ids, least recently seen first.
    pub fn ids(&self) -> Vec<&str> {
        self.entries.iter().map(|(id, _)| id.as_str()).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The preview to show for `tab` under the current grayscale filter.
    pub fn get(&self, tab: &PreviewTab, filter: &str) -> Option<&str> {
        let entry = self
            .entries
            .iter()
            .find(|(id, _)| *id == tab.id)
            .map(|(_, entry)| entry)?;
        (tab.route.as_deref() == Some(entry.route.as_str()) && entry.filter == filter)
            .then_some(entry.image.as_str())
    }

    pub fn invalidate(&mut self) {
        self.generation += 1;
    }

    /// Disabling previews clears the images; storage is left alone.
    pub fn clear(&mut self) {
        self.generation += 1;
        self.entries.clear();
    }

    /// Drop previews of closed or navigated tabs.
    pub fn prune(&mut self, tabs: &[PreviewTab]) -> Vec<StorageOp> {
        let mut ops = Vec::new();
        self.entries.retain(|(id, entry)| {
            let keep = tabs
                .iter()
                .any(|tab| tab.id == *id && tab.route.as_deref() == Some(entry.route.as_str()));
            if !keep {
                ops.push(StorageOp::Remove(id.clone()));
            }
            keep
        });
        ops
    }

    /// Add the stored previews of open tabs as the least recently seen,
    /// keeping newer captures. Delete the others before they count
    /// toward the limit.
    pub fn restore(
        &mut self,
        stored: Vec<(String, StoredPreview)>,
        tabs: &[PreviewTab],
    ) -> Vec<StorageOp> {
        let mut ops = Vec::new();
        let current = std::mem::take(&mut self.entries);
        let mut oldest_first = stored;
        oldest_first.sort_by(|(_, a), (_, b)| a.captured_at.total_cmp(&b.captured_at));
        for (id, stored) in oldest_first {
            if current.iter().any(|(current_id, _)| *current_id == id) {
                continue;
            }
            let route = stored.route.clone().unwrap_or_default();
            if tabs
                .iter()
                .any(|tab| tab.id == id && tab.route.as_deref() == Some(route.as_str()))
            {
                self.entries.push((
                    id,
                    PreviewEntry {
                        route,
                        image: stored.image,
                        // Images stored before filters were tracked show
                        // the page without one.
                        filter: stored.filter.unwrap_or_default(),
                    },
                ));
            } else {
                ops.push(StorageOp::Remove(id));
            }
        }
        self.entries.extend(current);
        ops.extend(self.evict());
        ops
    }

    /// Start capturing `tab` under the current grayscale filter, or wait
    /// for the capture already in flight: overlapping requests share one
    /// native capture and never assign it to another tab.
    pub fn begin_capture(&mut self, tab: PreviewTab, filter: &str) -> CaptureStart {
        if let Some(previous_generation) = self.pending_generation {
            return CaptureStart::Waiting(WaitingCapture {
                revision: self.generation,
                previous_generation,
                tab,
            });
        }
        self.pending_generation = Some(self.generation);
        CaptureStart::Started(PendingCapture {
            generation: self.generation,
            route: tab.route.clone().unwrap_or_default(),
            tab,
            filter: filter.to_string(),
        })
    }

    /// The in-flight capture finished; decide a waiting request. A
    /// stable-page request must not be consumed by an invalidated
    /// capture, so it runs its own when the page settled meanwhile.
    pub fn resume_capture(
        &mut self,
        waiting: WaitingCapture,
        filter: &str,
    ) -> Option<CaptureStart> {
        if waiting.revision == self.generation && waiting.revision != waiting.previous_generation {
            Some(self.begin_capture(waiting.tab, filter))
        } else {
            None
        }
    }

    /// Publish a finished capture unless it went stale: no image, an
    /// invalidation meanwhile, or a grayscale filter change discards it.
    /// Incognito tabs keep their previews in memory only.
    pub fn finish_capture(
        &mut self,
        pending: PendingCapture,
        image: Option<String>,
        current_filter: &str,
        captured_at: f64,
    ) -> Vec<StorageOp> {
        self.pending_generation = None;
        let Some(image) = image else {
            return Vec::new();
        };
        if pending.generation != self.generation || pending.filter != current_filter {
            return Vec::new();
        }
        self.entries.retain(|(id, _)| *id != pending.tab.id);
        self.entries.push((
            pending.tab.id.clone(),
            PreviewEntry {
                route: pending.route.clone(),
                image: image.clone(),
                filter: pending.filter.clone(),
            },
        ));
        let mut ops = Vec::new();
        if !pending.tab.is_incognito {
            ops.push(StorageOp::Write {
                id: pending.tab.id,
                route: pending.route,
                image,
                filter: pending.filter,
                captured_at,
            });
        }
        ops.extend(self.evict());
        ops
    }

    fn evict(&mut self) -> Vec<StorageOp> {
        let mut ops = Vec::new();
        while self.entries.len() > self.limit {
            let (id, _) = self.entries.remove(0);
            ops.push(StorageOp::Remove(id));
        }
        ops
    }
}

/// The presented tab as capture eligibility sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentedTab {
    pub id: String,
    pub is_loading: bool,
    pub load_state: String,
}

/// The store getters capture eligibility reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptureGetters {
    pub show_tab_previews: bool,
    pub any_prompt_open: bool,
    pub settings_window_open: bool,
    pub settings_window_morphing: bool,
    pub presented_tab: Option<PresentedTab>,
    pub active_tab_id: Option<String>,
}

pub fn can_capture_capacitor_tab(getters: &CaptureGetters, visible: bool) -> bool {
    let Some(tab) = &getters.presented_tab else {
        return false;
    };
    getters.show_tab_previews
        && !getters.any_prompt_open
        && !getters.settings_window_open
        && !getters.settings_window_morphing
        && visible
        && !tab.is_loading
        && getters.active_tab_id.as_deref() == Some(tab.id.as_str())
        && tab.load_state == "loaded"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str) -> PreviewTab {
        PreviewTab::new(id, "/home")
    }

    fn capture(cache: &mut CapacitorPreviewCache, tab: PreviewTab, image: &str) -> Vec<StorageOp> {
        match cache.begin_capture(tab, "") {
            CaptureStart::Started(pending) => {
                cache.finish_capture(pending, Some(image.to_string()), "", 0.0)
            }
            CaptureStart::Waiting(_) => panic!("capture should start"),
        }
    }

    // Mirrors 'last-seen previews are bounded and closed/navigated tabs
    // are pruned'.
    #[test]
    fn bounded_and_pruned() {
        let mut cache = CapacitorPreviewCache::new(2);
        capture(&mut cache, tab("a"), "image");
        capture(&mut cache, tab("b"), "image");
        capture(&mut cache, PreviewTab::new("a", "/history"), "image");
        capture(&mut cache, tab("c"), "image");
        assert_eq!(cache.ids(), ["a", "c"]);
        cache.prune(&[tab("a"), tab("c")]);
        assert_eq!(cache.ids(), ["c"]);
        cache.prune(&[]);
        assert!(cache.is_empty());
    }

    // Mirrors 'switching away and back during capture cannot publish a
    // stale frame'.
    #[test]
    fn stale_frame_is_not_published() {
        let mut cache = CapacitorPreviewCache::default();
        let CaptureStart::Started(pending) = cache.begin_capture(tab("a"), "") else {
            panic!("capture should start");
        };
        cache.invalidate(); // A -> B
        cache.invalidate(); // B -> A
        cache.finish_capture(pending, Some("stale image".to_string()), "", 0.0);
        assert!(cache.is_empty());
        capture(&mut cache, tab("a"), "stale image");
        assert_eq!(cache.get(&tab("a"), ""), Some("stale image"));
    }

    // Mirrors 'disabling previews clears images and discards an
    // in-flight capture'.
    #[test]
    fn clear_discards_in_flight_capture() {
        let mut cache = CapacitorPreviewCache::default();
        capture(&mut cache, tab("b"), "image");
        let CaptureStart::Started(pending) = cache.begin_capture(tab("a"), "") else {
            panic!("capture should start");
        };
        cache.clear();
        cache.finish_capture(pending, Some("image".to_string()), "", 0.0);
        assert!(cache.is_empty());
    }

    // Mirrors 'overlapping requests share one native capture and never
    // assign it to another tab'.
    #[test]
    fn overlapping_requests_share_one_capture() {
        let mut cache = CapacitorPreviewCache::default();
        let CaptureStart::Started(first) = cache.begin_capture(tab("a"), "") else {
            panic!("capture should start");
        };
        let CaptureStart::Waiting(second) = cache.begin_capture(tab("b"), "") else {
            panic!("second capture should wait");
        };
        cache.finish_capture(first, Some("image".to_string()), "", 0.0);
        assert_eq!(cache.resume_capture(second, ""), None);
        assert_eq!(cache.ids(), ["a"]);
    }

    // Mirrors 'capture eligibility excludes settings, prompts,
    // background and loading tabs'.
    #[test]
    fn capture_eligibility() {
        let presented = PresentedTab {
            id: "a".to_string(),
            is_loading: false,
            load_state: "loaded".to_string(),
        };
        let getters = CaptureGetters {
            show_tab_previews: true,
            presented_tab: Some(presented.clone()),
            active_tab_id: Some("a".to_string()),
            ..Default::default()
        };
        assert!(can_capture_capacitor_tab(&getters, true));
        for getters in [
            CaptureGetters {
                any_prompt_open: true,
                ..getters.clone()
            },
            CaptureGetters {
                settings_window_open: true,
                ..getters.clone()
            },
            CaptureGetters {
                settings_window_morphing: true,
                ..getters.clone()
            },
        ] {
            assert!(!can_capture_capacitor_tab(&getters, true));
        }
        assert!(!can_capture_capacitor_tab(&getters, false));
        assert!(!can_capture_capacitor_tab(
            &CaptureGetters {
                active_tab_id: Some("b".to_string()),
                ..getters.clone()
            },
            true
        ));
        assert!(!can_capture_capacitor_tab(
            &CaptureGetters {
                show_tab_previews: false,
                ..getters.clone()
            },
            true
        ));
        assert!(!can_capture_capacitor_tab(
            &CaptureGetters {
                presented_tab: Some(PresentedTab {
                    is_loading: true,
                    ..presented
                }),
                ..getters
            },
            true
        ));
    }

    // Mirrors 'stored previews are mirrored and restored as the least
    // recently seen'.
    #[test]
    fn stored_previews_restored_as_least_recently_seen() {
        let mut cache = CapacitorPreviewCache::new(3);
        let ops = capture(&mut cache, tab("a"), "fresh");
        assert!(matches!(
            ops.as_slice(),
            [StorageOp::Write { id, route, .. }] if id == "a" && route == "/home"
        ));

        let stored = |route: Option<&str>, image: &str, captured_at: f64| StoredPreview {
            route: route.map(str::to_string),
            image: image.to_string(),
            filter: None,
            captured_at,
        };
        let ops = cache.restore(
            vec![
                ("c".to_string(), stored(Some("/c"), "c", 2.0)),
                ("a".to_string(), stored(Some("/home"), "stale", 3.0)),
                ("b".to_string(), stored(Some("/b"), "b", 1.0)),
                ("invalid".to_string(), stored(None, "no route", 0.0)),
            ],
            &[
                tab("a"),
                PreviewTab::new("b", "/b"),
                PreviewTab::new("c", "/c"),
            ],
        );
        assert_eq!(cache.ids(), ["b", "c", "a"]);
        assert_eq!(cache.get(&tab("a"), ""), Some("fresh"));
        assert_eq!(ops, [StorageOp::Remove("invalid".to_string())]);

        // Capturing d evicts b from storage; pruning then removes c.
        let mut removed: Vec<String> = capture(&mut cache, tab("d"), "fresh")
            .into_iter()
            .filter_map(|op| match op {
                StorageOp::Remove(id) => Some(id),
                StorageOp::Write { .. } => None,
            })
            .collect();
        assert_eq!(cache.ids(), ["c", "a", "d"]);
        removed.extend(
            cache
                .prune(&[tab("a"), tab("d")])
                .into_iter()
                .map(|op| match op {
                    StorageOp::Remove(id) => id,
                    StorageOp::Write { .. } => panic!("prune only removes"),
                }),
        );
        assert_eq!(removed, ["b", "c"]);
    }

    // Mirrors 'previews only show while the grayscale filter they were
    // captured with applies'.
    #[test]
    fn previews_follow_their_grayscale_filter() {
        let mut cache = CapacitorPreviewCache::new(3);
        capture(&mut cache, tab("a"), "color");
        cache.restore(
            vec![(
                "b".to_string(),
                StoredPreview {
                    route: Some("/home".to_string()),
                    image: "stored".to_string(),
                    filter: None,
                    captured_at: 0.0,
                },
            )],
            &[tab("a"), tab("b")],
        );
        assert_eq!(cache.get(&tab("a"), "content"), None);
        assert_eq!(cache.get(&tab("b"), "content"), None);
        assert_eq!(cache.get(&tab("a"), ""), Some("color"));
        assert_eq!(cache.get(&tab("b"), ""), Some("stored"));

        // A capture that the filter changed during is discarded.
        let mut changing = CapacitorPreviewCache::new(3);
        let CaptureStart::Started(pending) = changing.begin_capture(tab("c"), "") else {
            panic!("capture should start");
        };
        changing.finish_capture(pending, Some("mixed".to_string()), "content", 0.0);
        assert!(changing.is_empty());
    }
}
