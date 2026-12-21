//! Port of `src/renderer/tabs/TabResidency.js`, plus the
//! Picture-in-Picture / mini-player slice of `TabMediaCoordinator.js`
//! that drives it. The unit tests below mirror
//! `tests/unit/tab-residency.test.mjs`.
//!
//! The JS module-level `Map` becomes an owned [`TabResidency`]; the
//! coordinator's owner/power-save side effects are not ported.

/// Keeps background tabs loaded while unloading them would interrupt
/// something: Picture-in-Picture, the mini player, casting, or unsaved
/// edits. Explicitly unloading a tab still works.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabResidency {
    reasons_by_tab_id: Vec<(String, Vec<String>)>,
}

impl TabResidency {
    /// Keep `tab_id` loaded for `reason` while `active`. A missing or
    /// empty tab ID is ignored, as in JS (`if (!tabId) return`).
    pub fn keep_tab_loaded(&mut self, tab_id: Option<&str>, reason: &str, active: bool) {
        let Some(tab_id) = tab_id.filter(|id| !id.is_empty()) else {
            return;
        };
        let position = self
            .reasons_by_tab_id
            .iter()
            .position(|(id, _)| id == tab_id);
        if active {
            match position {
                Some(index) => {
                    let reasons = &mut self.reasons_by_tab_id[index].1;
                    if !reasons.iter().any(|existing| existing == reason) {
                        reasons.push(reason.to_string());
                    }
                }
                None => self
                    .reasons_by_tab_id
                    .push((tab_id.to_string(), vec![reason.to_string()])),
            }
        } else if let Some(index) = position {
            let reasons = &mut self.reasons_by_tab_id[index].1;
            if let Some(reason_index) = reasons.iter().position(|existing| existing == reason) {
                reasons.remove(reason_index);
                if reasons.is_empty() {
                    self.reasons_by_tab_id.remove(index);
                }
            }
        }
    }

    pub fn get_tabs_kept_loaded(&self) -> Vec<String> {
        self.reasons_by_tab_id
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// The part of `tabMediaCoordinator` the residency test exercises: which
/// tabs exist, and which one is in Picture-in-Picture / the mini player.
/// Only one video can be in each at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabMediaCoordinator {
    pub residency: TabResidency,
    registered_tab_ids: Vec<String>,
    picture_in_picture_tab_id: Option<String>,
    mini_player_tab_id: Option<String>,
}

impl TabMediaCoordinator {
    /// A non-`none` playback state registers the tab, as in JS.
    pub fn set_playback_state(&mut self, tab_id: &str, playback_state: &str) {
        if playback_state != "none" && !self.registered_tab_ids.iter().any(|id| id == tab_id) {
            self.registered_tab_ids.push(tab_id.to_string());
        }
    }

    pub fn set_mini_player(&mut self, tab_id: &str, active: bool) {
        if active {
            if !self.registered_tab_ids.iter().any(|id| id == tab_id) {
                return;
            }
            let previous = self.mini_player_tab_id.clone();
            self.residency
                .keep_tab_loaded(previous.as_deref(), "miniPlayer", false);
            self.mini_player_tab_id = Some(tab_id.to_string());
        } else if self.mini_player_tab_id.as_deref() == Some(tab_id) {
            self.mini_player_tab_id = None;
        }
        let current = active && self.mini_player_tab_id.as_deref() == Some(tab_id);
        self.residency
            .keep_tab_loaded(Some(tab_id), "miniPlayer", current);
    }

    pub fn set_picture_in_picture(&mut self, tab_id: &str, active: bool) {
        if active {
            if !self.registered_tab_ids.iter().any(|id| id == tab_id) {
                return;
            }
            let previous = self.picture_in_picture_tab_id.clone();
            self.residency
                .keep_tab_loaded(previous.as_deref(), "pictureInPicture", false);
            self.picture_in_picture_tab_id = Some(tab_id.to_string());
        } else if self.picture_in_picture_tab_id.as_deref() == Some(tab_id) {
            self.picture_in_picture_tab_id = None;
        }
        let current = active && self.picture_in_picture_tab_id.as_deref() == Some(tab_id);
        self.residency
            .keep_tab_loaded(Some(tab_id), "pictureInPicture", current);
    }

    pub fn unregister(&mut self, tab_id: &str) {
        self.registered_tab_ids.retain(|id| id != tab_id);
        if self.picture_in_picture_tab_id.as_deref() == Some(tab_id) {
            self.picture_in_picture_tab_id = None;
            self.residency
                .keep_tab_loaded(Some(tab_id), "pictureInPicture", false);
        }
        if self.mini_player_tab_id.as_deref() == Some(tab_id) {
            self.mini_player_tab_id = None;
            self.residency
                .keep_tab_loaded(Some(tab_id), "miniPlayer", false);
        }
    }

    pub fn get_tabs_kept_loaded(&self) -> Vec<String> {
        self.residency.get_tabs_kept_loaded()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut ids: Vec<String>) -> Vec<String> {
        ids.sort();
        ids
    }

    #[test]
    fn keeps_the_picture_in_picture_and_mini_player_tabs_loaded() {
        let mut coordinator = TabMediaCoordinator::default();
        for tab_id in ["pip-1", "pip-2", "mini-player"] {
            coordinator.set_playback_state(tab_id, "paused");
        }

        coordinator.set_picture_in_picture("pip-1", true);
        coordinator.set_mini_player("mini-player", true);
        assert_eq!(
            sorted(coordinator.get_tabs_kept_loaded()),
            ["mini-player", "pip-1"]
        );

        // Only one video can be in Picture-in-Picture.
        coordinator.set_picture_in_picture("pip-2", true);
        assert_eq!(
            sorted(coordinator.get_tabs_kept_loaded()),
            ["mini-player", "pip-2"]
        );

        coordinator.set_picture_in_picture("pip-1", false);
        coordinator.set_mini_player("mini-player", false);
        assert_eq!(coordinator.get_tabs_kept_loaded(), ["pip-2"]);

        coordinator.unregister("pip-2");
        assert_eq!(coordinator.get_tabs_kept_loaded(), Vec::<String>::new());
    }
}
