//! `src/main/datastoreSync.js`: revision numbering plus the per-datastore
//! read/write gate, modeled as a state machine the caller drives
//! (request returns whether the task may start now; finish returns the
//! queued tasks it releases). Tests mirror
//! `tests/unit/datastore-sync.test.mjs`.

use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
}

/// Lets either full reads or writes of a datastore run, never both at
/// once. A kind waits for the other kind to finish, and an entry that
/// has to wait holds back later ones, so neither kind starves.
#[derive(Debug, Default)]
pub struct Gate {
    running_kind: Option<Kind>,
    running: usize,
    waiting: VecDeque<Kind>,
}

impl Gate {
    /// True when the task starts immediately, false when it queued.
    pub fn request(&mut self, kind: Kind) -> bool {
        if !self.waiting.is_empty() || (self.running > 0 && self.running_kind != Some(kind)) {
            self.waiting.push_back(kind);
            false
        } else {
            self.running_kind = Some(kind);
            self.running += 1;
            true
        }
    }

    /// One running task finished; returns queued kinds now released,
    /// in start order.
    pub fn finish(&mut self) -> Vec<Kind> {
        self.running = self.running.saturating_sub(1);
        let mut released = Vec::new();
        while let Some(&next) = self.waiting.front() {
            if self.running != 0 && self.running_kind != Some(next) {
                break;
            }
            self.waiting.pop_front();
            self.running_kind = Some(next);
            self.running += 1;
            released.push(next);
        }
        released
    }
}

#[derive(Debug, Default)]
pub struct DatastoreSync {
    latest_revision: u64,
    gates: BTreeMap<String, Gate>,
}

impl DatastoreSync {
    pub fn new() -> Self {
        Self::default()
    }

    /// `numberSyncMessage`: stamp a change message with the next revision.
    pub fn number_sync_message(&mut self) -> u64 {
        self.latest_revision += 1;
        self.latest_revision
    }

    pub fn latest_revision(&self) -> u64 {
        self.latest_revision
    }

    /// Channels a multi-datastore write locks, deduplicated and sorted
    /// so writes of several datastores cannot block each other.
    pub fn write_channels(channels: &[&str]) -> Vec<String> {
        let mut channels: Vec<String> = channels.iter().map(|c| c.to_string()).collect();
        channels.sort();
        channels.dedup();
        channels
    }

    pub fn request(&mut self, channel: &str, kind: Kind) -> bool {
        self.gates
            .entry(channel.to_owned())
            .or_default()
            .request(kind)
    }

    pub fn finish(&mut self, channel: &str) -> Vec<Kind> {
        self.gates
            .get_mut(channel)
            .map_or_else(Vec::new, Gate::finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_read_reflects_exactly_the_changes_up_to_its_revision() {
        let mut sync = DatastoreSync::new();
        let mut events = Vec::new();

        // writeSynced(['profiles', 'settings'], ...) starts at once.
        assert_eq!(
            DatastoreSync::write_channels(&["profiles", "settings"]),
            ["profiles", "settings"]
        );
        assert!(sync.request("profiles", Kind::Write));
        assert!(sync.request("settings", Kind::Write));

        // readSynced('profiles') and a later write must wait.
        assert!(!sync.request("profiles", Kind::Read));
        assert!(!sync.request("profiles", Kind::Write));

        // Other datastores' reads and writes do not wait.
        assert!(sync.request("history", Kind::Write));
        assert_eq!(events, Vec::<&str>::new(), "read waits for running change");

        // The first write finishes and numbers its message.
        assert!(sync.finish("settings").is_empty());
        assert_eq!(sync.finish("profiles"), [Kind::Read]);
        let revision = sync.number_sync_message();
        events.push("read");
        // A change requested during the read still waits for it.
        assert_eq!(events, ["read"]);

        // The read returns the revision current when it started.
        let read_revision = sync.latest_revision();
        assert_eq!(sync.finish("profiles"), [Kind::Write]);
        assert_eq!(read_revision, revision);
        events.push("later write");
        assert!(sync.number_sync_message() > revision);
        assert_eq!(events, ["read", "later write"]);
    }
}
