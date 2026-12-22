//! Port of `src/tvos/runtime/storage.js` (pure logic).
//!
//! Caller boundary: reading and writing the saved file through the
//! native bridge, JSON encoding, scheduling the deferred save, and
//! logging stay with the caller; this module owns the Web Storage
//! shape, when a change is reported, and what a saved file means
//! at startup. Keys and values reach it already stringified
//! (`String(key)` / `String(value)` in the source). The unit test
//! for an unreadable saved file lives in
//! `tests/unit/tvos-runtime.test.mjs`; the tests below follow it
//! and the source branches.

/// The file `localStorage` is kept in, inside the app.
pub const LOCAL_STORAGE_FILE: &str = "localStorage.json";

/// Where an unreadable saved file is kept:
/// `${LOCAL_STORAGE_FILE}.unreadable`.
pub fn unreadable_storage_file() -> String {
    format!("{LOCAL_STORAGE_FILE}.unreadable")
}

/// A `Storage`: `localStorage` with a change callback, or
/// `sessionStorage` without one, kept until the app quits. Items
/// keep first-insertion order, as the source `Map` does. Mutations
/// return whether the source calls `onChange`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Storage {
    items: Vec<(String, String)>,
}

impl Storage {
    pub fn new() -> Self {
        Self::default()
    }

    /// `length`.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `key(index)`: the key at that position, or `None` past the
    /// end.
    pub fn key(&self, index: usize) -> Option<&str> {
        self.items.get(index).map(|(key, _)| key.as_str())
    }

    /// `getItem(key)`.
    pub fn get_item(&self, key: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// `setItem(key, value)`: always reports a change, even when
    /// the value is unchanged.
    pub fn set_item(&mut self, key: &str, value: &str) -> bool {
        if let Some((_, kept)) = self.items.iter_mut().find(|(name, _)| name == key) {
            *kept = value.to_string();
        } else {
            self.items.push((key.to_string(), value.to_string()));
        }
        true
    }

    /// `removeItem(key)`: reports a change only when an item was
    /// actually deleted.
    pub fn remove_item(&mut self, key: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|(name, _)| name != key);
        self.items.len() != before
    }

    /// `clear()`: always reports a change, even when already empty.
    pub fn clear(&mut self) -> bool {
        self.items.clear();
        true
    }

    /// The items in insertion order, as saved with
    /// `Object.fromEntries(localStorage._items)`.
    pub fn entries(&self) -> &[(String, String)] {
        &self.items
    }
}

/// The deferred `localStorage` save runs only while no save is
/// already scheduled and the saved file may be replaced. The file
/// is kept when it could not be read, so this session does not
/// replace items a later start can still read.
pub fn should_schedule_save(save_scheduled: bool, keep_saved_file: bool) -> bool {
    !save_scheduled && !keep_saved_file
}

/// What startup does with the saved `localStorage` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedStorageAction {
    /// No saved file, or an empty one: start empty.
    StartEmpty,
    /// Load the parsed items.
    LoadItems,
    /// The file is unreadable: start empty and keep its contents
    /// in the `.unreadable` copy.
    KeepUnreadableCopy,
    /// The file is unreadable and the copy failed: leave the
    /// original in place and do not save over it this session.
    KeepOriginalFile,
}

pub fn saved_storage_action(
    saved: Option<&str>,
    parsed: bool,
    backup_written: bool,
) -> SavedStorageAction {
    match saved {
        None | Some("") => SavedStorageAction::StartEmpty,
        Some(_) if parsed => SavedStorageAction::LoadItems,
        Some(_) if backup_written => SavedStorageAction::KeepUnreadableCopy,
        Some(_) => SavedStorageAction::KeepOriginalFile,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_keep_insertion_order_and_replace_in_place() {
        let mut storage = Storage::new();
        assert!(storage.is_empty());
        assert!(storage.set_item("theme", "dark"));
        assert!(storage.set_item("volume", "1"));
        assert!(storage.set_item("theme", "light"));
        assert_eq!(storage.len(), 2);
        assert_eq!(storage.key(0), Some("theme"));
        assert_eq!(storage.key(1), Some("volume"));
        assert_eq!(storage.key(2), None);
        assert_eq!(storage.get_item("theme"), Some("light"));
        assert_eq!(storage.get_item("missing"), None);
    }

    #[test]
    fn change_is_reported_like_the_source() {
        let mut storage = Storage::new();
        assert!(storage.set_item("theme", "dark"));
        // Same value again: the source still calls onChange.
        assert!(storage.set_item("theme", "dark"));
        assert!(storage.remove_item("theme"));
        assert!(!storage.remove_item("theme"));
        // Clearing an empty storage still calls onChange.
        assert!(storage.clear());
        assert!(storage.is_empty());
    }

    #[test]
    fn save_is_scheduled_once_and_never_over_a_kept_file() {
        assert!(should_schedule_save(false, false));
        assert!(!should_schedule_save(true, false));
        assert!(!should_schedule_save(false, true));
        assert!(!should_schedule_save(true, true));
    }

    #[test]
    fn unreadable_saved_file_is_kept_as_a_copy() {
        assert_eq!(unreadable_storage_file(), "localStorage.json.unreadable");
        assert_eq!(
            saved_storage_action(Some("{\"setting\": \"va"), false, true),
            SavedStorageAction::KeepUnreadableCopy
        );
        assert_eq!(
            saved_storage_action(Some("{\"setting\": \"va"), false, false),
            SavedStorageAction::KeepOriginalFile
        );
    }

    #[test]
    fn readable_or_missing_saved_file_starts_normally() {
        assert_eq!(
            saved_storage_action(Some("{\"theme\":\"dark\"}"), true, false),
            SavedStorageAction::LoadItems
        );
        assert_eq!(
            saved_storage_action(None, false, false),
            SavedStorageAction::StartEmpty
        );
        assert_eq!(
            saved_storage_action(Some(""), false, false),
            SavedStorageAction::StartEmpty
        );
    }
}
