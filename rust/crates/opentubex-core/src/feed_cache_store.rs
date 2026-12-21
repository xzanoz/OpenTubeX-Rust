//! Port of `src/renderer/helpers/feedCacheStore.js`.
//! The unit tests below mirror `tests/unit/feed-cache-store.test.mjs`.
//!
//! The datastore, local storage, JSON parsing and promises stay with
//! the caller. It reads and writes documents through the closures and
//! two-phase calls here, in the order the JavaScript queues them
//! (writes one at a time, a save coalesced with the one before it
//! starts), and delivers the returned notifications to each mirror's
//! window. Documents are the caller's type: `PartialEq` decides
//! whether one changed, where the JavaScript diff in `src/feedCache.js`
//! compares fields with object identity for nested values, so a caller
//! that needs that rule encodes identity in its document type.
//! Document order is insertion order, as in a JavaScript `Map`.

/// The documents to write so the stored ones match the current ones:
/// full IDs, `None` removals are listed separately.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedCacheChange<D> {
    pub docs: Vec<(String, D)>,
    pub removed: Vec<String>,
}

impl<D> FeedCacheChange<D> {
    fn is_empty(&self) -> bool {
        self.docs.is_empty() && self.removed.is_empty()
    }

    fn ids(&self) -> Vec<String> {
        self.docs
            .iter()
            .map(|(id, _)| id.clone())
            .chain(self.removed.iter().cloned())
            .collect()
    }
}

/// What a mirror's window is told: the documents another window
/// changed, by key, `None` for the removed ones, or `None` for the
/// whole change once the cache was cleared.
#[derive(Debug, Clone, PartialEq)]
pub struct MirrorNotification<D> {
    pub mirror: usize,
    pub change: Option<Vec<(String, Option<D>)>>,
}

struct Mirror {
    prefix: String,
    /// Mirrors join once their window loads them, as the changes of
    /// other windows apply to a loaded state only.
    loaded: bool,
}

/// The shared store behind every window's mirror.
pub struct FeedCacheStore<D> {
    mirrors: Vec<Mirror>,
    /// The stored documents by ID, as this window last read or wrote
    /// them; `None` until the first successful read.
    stored: Option<Vec<(String, D)>>,
    /// Whether the windows started without the stored documents.
    read_failed: bool,
    /// The IDs of the write in flight. Changes of other windows that
    /// arrive meanwhile reached the datastore before it, so it
    /// supersedes them.
    writing: Vec<String>,
    /// A save waiting for the write before it to start. Its window
    /// builds the state only once the save begins, after the read.
    pending: Option<usize>,
    /// The save that began and waits for its window's built state.
    building: Option<usize>,
    /// The change of the write in flight, applied once it is written.
    pending_write: Option<FeedCacheChange<D>>,
}

impl<D: Clone + PartialEq> FeedCacheStore<D> {
    pub fn new() -> Self {
        FeedCacheStore {
            mirrors: Vec::new(),
            stored: None,
            read_failed: false,
            writing: Vec::new(),
            pending: None,
            building: None,
            pending_write: None,
        }
    }

    /// A mirror keeping the documents whose IDs start with `prefix` in
    /// sync with a window's state. Returns its handle.
    pub fn create_mirror(&mut self, prefix: &str) -> usize {
        self.mirrors.push(Mirror {
            prefix: prefix.to_string(),
            loaded: false,
        });
        self.mirrors.len() - 1
    }

    fn read_stored(
        &mut self,
        read: &mut dyn FnMut() -> Result<Vec<(String, D)>, String>,
    ) -> Result<Vec<MirrorNotification<D>>, String> {
        if self.stored.is_some() {
            return Ok(Vec::new());
        }
        match read() {
            Ok(documents) => {
                self.stored = Some(documents);
                if self.read_failed {
                    // Windows that loaded nothing take the documents
                    // before they save over them.
                    let all: Vec<(String, Option<D>)> = self
                        .stored
                        .as_ref()
                        .unwrap()
                        .iter()
                        .map(|(id, doc)| (id.clone(), Some(doc.clone())))
                        .collect();
                    Ok(self.notify(&all))
                } else {
                    Ok(Vec::new())
                }
            }
            Err(error) => {
                // Read again by the next save, which never writes
                // without the documents.
                self.read_failed = true;
                Err(error)
            }
        }
    }

    fn notify(&self, changes: &[(String, Option<D>)]) -> Vec<MirrorNotification<D>> {
        self.mirrors
            .iter()
            .enumerate()
            .filter(|(_, mirror)| mirror.loaded)
            .filter_map(|(index, mirror)| {
                let own: Vec<(String, Option<D>)> = changes
                    .iter()
                    .filter_map(|(id, doc)| {
                        id.strip_prefix(&mirror.prefix)
                            .map(|key| (key.to_string(), doc.clone()))
                    })
                    .collect();
                (!own.is_empty()).then_some(MirrorNotification {
                    mirror: index,
                    change: Some(own),
                })
            })
            .collect()
    }

    /// The mirror's stored documents, by key. Loading joins the mirror
    /// to the others; a failed read loads nothing and is retried by
    /// the next save. Also returns notifications for windows that had
    /// loaded nothing before a retried read succeeded.
    pub fn loaded(
        &mut self,
        mirror: usize,
        read: &mut dyn FnMut() -> Result<Vec<(String, D)>, String>,
    ) -> (Vec<(String, D)>, Vec<MirrorNotification<D>>) {
        self.mirrors[mirror].loaded = true;
        let notifications = self.read_stored(read).unwrap_or_default();
        let prefix = &self.mirrors[mirror].prefix;
        let documents = self
            .stored
            .as_ref()
            .map(|stored| {
                stored
                    .iter()
                    .filter_map(|(id, doc)| {
                        id.strip_prefix(prefix)
                            .map(|key| (key.to_string(), doc.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        (documents, notifications)
    }

    /// Queue a save of the window's state. Saves made before the
    /// previous one starts write once, with the latest state: returns
    /// whether this save joined one already queued, in which case its
    /// result is that save's.
    pub fn queue_save(&mut self, mirror: usize) -> bool {
        let queued = self.pending.is_some();
        self.pending = Some(mirror);
        queued
    }

    /// Start the queued save by reading the stored documents. The
    /// caller delivers the notifications (windows that loaded nothing
    /// take the documents over), applies any remote change that
    /// arrived with the read, and only then builds the window's state
    /// for [`Self::diff_save`], as the JavaScript builds after its
    /// read. A failed read fails the save: nothing may be written.
    pub fn begin_save(
        &mut self,
        read: &mut dyn FnMut() -> Result<Vec<(String, D)>, String>,
    ) -> Result<Vec<MirrorNotification<D>>, String> {
        let Some(mirror) = self.pending.take() else {
            return Ok(Vec::new());
        };
        let notifications = self.read_stored(read)?;
        self.building = Some(mirror);
        Ok(notifications)
    }

    /// Diff the state the window built, by key, against the stored
    /// documents. `None` means nothing differs; the caller writes a
    /// returned change and reports through [`Self::finish_save`].
    pub fn diff_save(&mut self, current: Vec<(String, D)>) -> Option<FeedCacheChange<D>> {
        let mirror = self.building.take()?;
        let prefix = self.mirrors[mirror].prefix.clone();
        let stored = self.stored.as_ref().unwrap();
        let current: Vec<(String, D)> = current
            .into_iter()
            .map(|(key, doc)| (format!("{prefix}{key}"), doc))
            .collect();
        let change = FeedCacheChange {
            docs: current
                .iter()
                .filter(|(id, doc)| {
                    stored
                        .iter()
                        .find(|(stored_id, _)| stored_id == id)
                        .is_none_or(|(_, stored_doc)| stored_doc != doc)
                })
                .cloned()
                .collect(),
            removed: stored
                .iter()
                .filter(|(id, _)| {
                    id.starts_with(&prefix)
                        && !current.iter().any(|(current_id, _)| current_id == id)
                })
                .map(|(id, _)| id.clone())
                .collect(),
        };
        if change.is_empty() {
            return None;
        }
        self.writing = change.ids();
        self.pending_write = Some(change.clone());
        Some(change)
    }

    /// The write finished. Only once written do the stored documents
    /// move, so the next save retries a failed write. Returns whether
    /// the documents are written.
    pub fn finish_save(&mut self, written: bool) -> bool {
        self.writing.clear();
        let Some(change) = self.pending_write.take() else {
            return written;
        };
        if !written {
            return false;
        }
        let stored = self.stored.as_mut().unwrap();
        for (id, doc) in change.docs {
            match stored.iter_mut().find(|(stored_id, _)| *stored_id == id) {
                Some(entry) => entry.1 = doc,
                None => stored.push((id, doc)),
            }
        }
        stored.retain(|(id, _)| !change.removed.contains(id));
        true
    }

    /// Another window changed the cache: upserted documents and removed
    /// IDs, or `None` once it was cleared. IDs of the write in flight
    /// are superseded by that write and skipped.
    pub fn apply_remote_change(
        &mut self,
        change: Option<FeedCacheChange<D>>,
    ) -> Vec<MirrorNotification<D>> {
        let Some(stored) = self.stored.as_mut() else {
            return Vec::new();
        };
        let Some(change) = change else {
            stored.clear();
            return self
                .mirrors
                .iter()
                .enumerate()
                .filter(|(_, mirror)| mirror.loaded)
                .map(|(index, _)| MirrorNotification {
                    mirror: index,
                    change: None,
                })
                .collect();
        };
        let mut changes: Vec<(String, Option<D>)> = Vec::new();
        for (id, doc) in change.docs {
            if self.writing.contains(&id) {
                continue;
            }
            match stored.iter_mut().find(|(stored_id, _)| *stored_id == id) {
                Some(entry) => entry.1 = doc.clone(),
                None => stored.push((id.clone(), doc.clone())),
            }
            changes.push((id, Some(doc)));
        }
        for id in change.removed {
            if self.writing.contains(&id) {
                continue;
            }
            stored.retain(|(stored_id, _)| *stored_id != id);
            changes.push((id, None));
        }
        self.notify(&changes)
    }

    /// Remove every feed and channel document. The windows forget
    /// theirs only once the datastore has forgotten them too: a failed
    /// delete leaves every window its items and returns the error.
    pub fn clear(
        &mut self,
        read: &mut dyn FnMut() -> Result<Vec<(String, D)>, String>,
        delete_all: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Vec<MirrorNotification<D>>, String> {
        self.read_stored(read)?;
        delete_all()?;
        self.stored.as_mut().unwrap().clear();
        Ok(self
            .mirrors
            .iter()
            .enumerate()
            .filter(|(_, mirror)| mirror.loaded)
            .map(|(index, _)| MirrorNotification {
                mirror: index,
                change: None,
            })
            .collect())
    }
}

impl<D: Clone + PartialEq> Default for FeedCacheStore<D> {
    fn default() -> Self {
        Self::new()
    }
}

/// What loading a mirror decided about the cache earlier versions kept
/// in local storage.
#[derive(Debug, Clone, PartialEq)]
pub enum Migration<D> {
    /// The datastore had documents; the legacy cache is removed.
    Stored(Vec<(String, D)>),
    /// The legacy cache was taken over; it stays until a save writes
    /// it, so a failed write loses nothing. `unreadable` is the parse
    /// error to log: an unreadable cache migrates as empty and is
    /// removed once that empty state is saved.
    Migrated {
        documents: Vec<(String, D)>,
        unreadable: Option<String>,
    },
}

/// Load a mirror's documents, taking over the legacy local-storage
/// cache while the datastore has none. `legacy_values` are the stored
/// strings by key, `None` for missing keys; `to_documents` parses
/// them, with `None` for the missing ones.
#[allow(clippy::type_complexity)]
pub fn load_migrated<D>(
    stored: Vec<(String, D)>,
    legacy_values: &[Option<String>],
    to_documents: &dyn Fn(&[Option<String>]) -> Result<Vec<(String, D)>, String>,
) -> Migration<D> {
    if !stored.is_empty() {
        return Migration::Stored(stored);
    }
    if legacy_values.iter().all(Option::is_none) {
        return Migration::Stored(stored);
    }
    match to_documents(legacy_values) {
        Ok(documents) => Migration::Migrated {
            documents,
            unreadable: None,
        },
        Err(error) => Migration::Migrated {
            documents: Vec::new(),
            unreadable: Some(error),
        },
    }
}

/// Whether the legacy keys may be removed now: at once when nothing
/// migrated, after a migration only once its save reported written.
pub fn remove_legacy_cache<D>(migration: &Migration<D>, saved: Option<bool>) -> bool {
    match migration {
        Migration::Stored(_) => true,
        Migration::Migrated { .. } => saved == Some(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Doc = &'static str;
    type Store = FeedCacheStore<Doc>;

    fn docs(values: &[(&str, Doc)]) -> Vec<(String, Doc)> {
        values
            .iter()
            .map(|(id, doc)| (id.to_string(), *doc))
            .collect()
    }

    fn save(store: &mut Store, mirror: usize, current: Vec<(String, Doc)>, written: bool) -> bool {
        store.queue_save(mirror);
        store.begin_save(&mut || Ok(Vec::new())).unwrap();
        let change = store.diff_save(current);
        if change.is_none() {
            return true;
        }
        store.finish_save(written)
    }

    #[test]
    fn a_failed_read_is_retried_before_a_save_replaces_the_cache() {
        let mut store = Store::new();
        let window = store.create_mirror("rss:");
        let mut finds = 0;
        let mut read = || {
            finds += 1;
            if finds == 1 {
                Err("Database busy".to_string())
            } else {
                Ok(docs(&[
                    ("rss:https://kept.example.test/feed", "old"),
                    ("rss:https://gone.example.test/feed", "gone"),
                ]))
            }
        };
        let (loaded, _) = store.loaded(window, &mut read);
        assert!(loaded.is_empty());
        // The save reads again; the other window's later change, which
        // arrived before this one listened, is applied on top.
        store.queue_save(window);
        let notifications = store.begin_save(&mut read).unwrap();
        assert_eq!(notifications.len(), 1);
        let taken = &notifications[0].change.as_ref().unwrap();
        assert!(taken.contains(&("https://kept.example.test/feed".into(), Some("old"))));
        store.apply_remote_change(Some(FeedCacheChange {
            docs: docs(&[("rss:https://kept.example.test/feed", "newer")]),
            removed: vec!["rss:https://gone.example.test/feed".into()],
        }));
        // Built after the read, the window's state holds its own feed
        // plus the stored history it took over.
        let change = store
            .diff_save(docs(&[
                ("https://a.example.test/feed", "a"),
                ("https://kept.example.test/feed", "newer"),
            ]))
            .unwrap();
        assert_eq!(
            change.docs,
            docs(&[("rss:https://a.example.test/feed", "a")])
        );
        assert!(change.removed.is_empty(), "stored history is not removed");
        assert!(store.finish_save(true));
    }

    #[test]
    fn a_failed_write_is_retried_by_the_next_save() {
        let mut store = Store::new();
        let window = store.create_mirror("platform:");
        store.loaded(window, &mut || Ok(Vec::new()));
        let current = || docs(&[("twitch:1", "live")]);
        assert!(!save(&mut store, window, current(), false));
        assert!(save(&mut store, window, current(), true));
        // Written now, so an unchanged save writes nothing.
        store.queue_save(window);
        store.begin_save(&mut || Ok(Vec::new())).unwrap();
        assert_eq!(store.diff_save(current()), None);
    }

    #[test]
    fn a_failed_clear_leaves_the_windows_their_items() {
        let mut store = Store::new();
        let window = store.create_mirror("platform:");
        store.loaded(window, &mut || Ok(docs(&[("platform:twitch:1", "live")])));
        let result = store.clear(&mut || Ok(Vec::new()), &mut || Err("Disk full".to_string()));
        assert_eq!(result, Err("Disk full".to_string()));
        // The documents are still there to load.
        let other = store.create_mirror("platform:");
        let (loaded, _) = store.loaded(other, &mut || Ok(Vec::new()));
        assert_eq!(loaded, docs(&[("twitch:1", "live")]));
    }

    #[test]
    fn a_remote_change_does_not_replace_a_later_write() {
        let mut store = Store::new();
        let window = store.create_mirror("platform:");
        store.loaded(window, &mut || Ok(Vec::new()));
        store.queue_save(window);
        store.begin_save(&mut || Ok(Vec::new())).unwrap();
        let change = store.diff_save(docs(&[("twitch:2", "ours")]));
        assert!(change.is_some());
        // The other window's write reached the datastore before this one.
        let notifications = store.apply_remote_change(Some(FeedCacheChange {
            docs: docs(&[("platform:twitch:2", "theirs")]),
            removed: Vec::new(),
        }));
        assert!(notifications.is_empty());
        assert!(store.finish_save(true));
        // And the window's state is what it wrote: no further write.
        store.queue_save(window);
        store.begin_save(&mut || Ok(Vec::new())).unwrap();
        assert_eq!(store.diff_save(docs(&[("twitch:2", "ours")])), None);
    }

    #[test]
    fn an_unloaded_mirror_ignores_remote_changes_until_it_loads() {
        let mut store = Store::new();
        let platform = store.create_mirror("platform:");
        store.loaded(platform, &mut || Ok(Vec::new()));
        let rss = store.create_mirror("rss:");
        let notifications = store.apply_remote_change(Some(FeedCacheChange {
            docs: docs(&[("rss:https://refreshed.example.test/feed", "items")]),
            removed: Vec::new(),
        }));
        assert!(notifications.iter().all(|n| n.mirror != rss));
        store.loaded(rss, &mut || Ok(Vec::new()));
        let notifications = store.apply_remote_change(Some(FeedCacheChange {
            docs: docs(&[("rss:https://later.example.test/feed", "items")]),
            removed: Vec::new(),
        }));
        assert_eq!(notifications.len(), 1);
        assert_eq!(notifications[0].mirror, rss);
        assert_eq!(
            notifications[0].change.as_ref().unwrap()[0].0,
            "https://later.example.test/feed"
        );
    }

    #[test]
    fn legacy_cache_stays_until_the_datastore_has_it() {
        let legacy = vec![Some("[{\"id\":\"a\"}]".to_string()), None];
        let parse = |values: &[Option<String>]| {
            assert!(values[0].is_some() && values[1].is_none());
            Ok(docs(&[("a", "items")]))
        };
        let migration = load_migrated(Vec::new(), &legacy, &parse);
        assert_eq!(
            migration,
            Migration::Migrated {
                documents: docs(&[("a", "items")]),
                unreadable: None
            }
        );
        assert!(!remove_legacy_cache(&migration, Some(false)));
        assert!(remove_legacy_cache(&migration, Some(true)));
        // Later starts take the stored items and remove the legacy keys.
        let migration = load_migrated(docs(&[("a", "items")]), &legacy, &parse);
        assert!(matches!(migration, Migration::Stored(_)));
        assert!(remove_legacy_cache(&migration, None));
    }

    #[test]
    fn an_unreadable_legacy_cache_migrates_empty() {
        let migration: Migration<Doc> =
            load_migrated(Vec::new(), &[Some("{".to_string())], &|_| {
                Err("SyntaxError".to_string())
            });
        assert_eq!(
            migration,
            Migration::Migrated {
                documents: Vec::new(),
                unreadable: Some("SyntaxError".to_string())
            }
        );
        assert!(remove_legacy_cache(&migration, Some(true)));
    }
}
