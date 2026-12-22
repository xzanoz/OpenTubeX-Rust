//! Port of the pure logic of `src/main/dockMedia.js`: which window's
//! media the macOS Dock menu, the Windows taskbar thumbnail toolbar
//! and the tray menu control, the menu items for it, and the signatures
//! that keep unchanged menus from being rebuilt.
//!
//! Caller boundary: Electron windows and menus stay with the caller. It
//! reports each window's destroyed/focused state and the clock, builds
//! menus from [`MediaMenuItem`] (resolving icons and click handlers),
//! and sends the action a click names back to that window.

use std::collections::{HashMap, HashSet};

/// Decide whether a renderer update represents newly started or resumed
/// playback rather than another publication of the current Media
/// Session state. `playback_started` is the JS `=== true` result.
pub fn should_advance_dock_media_sequence(playback_state: &str, playback_started: bool) -> bool {
    playback_state == "playing" && playback_started
}

/// The menu labels, translated by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockMediaLabels {
    pub previous: String,
    pub play: String,
    pub pause: String,
    pub next: String,
    pub rewind: String,
    pub forward: String,
    pub new_window: String,
}

impl Default for DockMediaLabels {
    fn default() -> Self {
        Self {
            previous: "Previous".to_string(),
            play: "Play".to_string(),
            pause: "Pause".to_string(),
            next: "Next".to_string(),
            rewind: "Rewind 10 seconds".to_string(),
            forward: "Forward 10 seconds".to_string(),
            new_window: "New Window".to_string(),
        }
    }
}

/// The translation keys [`DockMedia::translate`] asks the caller for, in
/// label order.
pub const DOCK_MEDIA_LABEL_KEYS: [&str; 7] = [
    "Video.Previous",
    "Video.Player.Scroll Mini Player.Play",
    "Video.Player.Scroll Mini Player.Pause",
    "Video.Next",
    "Video.Player.Scroll Mini Player.Rewind 10 seconds",
    "Video.Player.Scroll Mini Player.Forward 10 seconds",
    "New Window",
];

/// One window's media session as the renderer last reported it.
#[derive(Clone, Debug, PartialEq)]
pub struct DockMediaSession {
    pub window_id: i64,
    /// `playing`, `paused` or `none`; anything else was stored as `none`.
    pub playback_state: String,
    pub has_metadata: bool,
    pub actions: HashSet<String>,
    /// The play sequence when playback last started or resumed.
    pub last_played_at: u64,
    pub updated_at: f64,
}

/// A renderer media-session update.
#[derive(Clone, Copy)]
pub struct MediaSessionUpdate<'a> {
    pub playback_state: &'a str,
    pub playback_started: bool,
    pub has_metadata: bool,
    /// `None` when the renderer sent no action list.
    pub actions: Option<&'a [&'a str]>,
}

/// Details sent with a media action request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaActionDetails {
    None,
    /// Like the tab's play button, resume the video even when its tab is
    /// in the background.
    AllowBackground,
    /// Like the mobile mini player, skip 10 seconds instead of the
    /// player's seek interval.
    SeekOffset10,
}

/// One media menu item. `icon` is the icon name the caller resolves for
/// its icon pack; `action` is what a click requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaMenuItem {
    pub label: String,
    pub icon: &'static str,
    pub enabled: bool,
    pub action: &'static str,
    pub details: MediaActionDetails,
}

/// A menu signature: the labels and enabled states that decide whether
/// a menu is rebuilt, since media sessions update with every state
/// change of the player and window focus, which mostly leave the menu
/// unchanged.
pub type MenuSignature = Vec<(String, bool)>;

fn signature(items: &[MediaMenuItem]) -> MenuSignature {
    items
        .iter()
        .map(|item| (item.label.clone(), item.enabled))
        .collect()
}

/// The thumbnail-toolbar buttons for one window, when they changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbarUpdate {
    pub window_id: i64,
    pub items: Vec<MediaMenuItem>,
}

/// The state behind `setupDockMedia`, without Electron.
#[derive(Default)]
pub struct DockMedia {
    sessions: Vec<DockMediaSession>,
    /// Windows whose focus/closed listeners the caller has registered.
    tracked_window_ids: HashSet<i64>,
    play_sequence: u64,
    labels: DockMediaLabels,
    thumbar_signatures: HashMap<i64, (String, MenuSignature)>,
    show_taskbar_media_buttons: bool,
    dock_menu_signature: Option<(String, MenuSignature)>,
}

impl DockMedia {
    pub fn new() -> Self {
        Self {
            show_taskbar_media_buttons: true,
            ..Self::default()
        }
    }

    /// Records a window's media session. Returns `true` when the caller
    /// must register its focus/closed listeners for this window (the
    /// first update from it). `now` is `Date.now()`.
    pub fn update_media_session(
        &mut self,
        window_id: i64,
        update: MediaSessionUpdate<'_>,
        now: f64,
    ) -> bool {
        let playback_state = if ["playing", "paused", "none"].contains(&update.playback_state) {
            update.playback_state
        } else {
            "none"
        };
        let advance = should_advance_dock_media_sequence(playback_state, update.playback_started);
        let previous_last_played = self
            .sessions
            .iter()
            .find(|session| session.window_id == window_id)
            .map(|session| session.last_played_at)
            .unwrap_or(0);
        let last_played_at = if advance {
            self.play_sequence += 1;
            self.play_sequence
        } else {
            previous_last_played
        };
        let session = DockMediaSession {
            window_id,
            playback_state: playback_state.to_string(),
            has_metadata: update.has_metadata,
            actions: update
                .actions
                .unwrap_or(&[])
                .iter()
                .map(|action| action.to_string())
                .collect(),
            last_played_at,
            updated_at: now,
        };
        match self
            .sessions
            .iter_mut()
            .find(|existing| existing.window_id == window_id)
        {
            Some(existing) => *existing = session,
            None => self.sessions.push(session),
        }
        self.tracked_window_ids.insert(window_id)
    }

    /// A window closed: its session and thumbnail signature go away.
    pub fn window_closed(&mut self, window_id: i64) {
        self.sessions
            .retain(|session| session.window_id != window_id);
        self.tracked_window_ids.remove(&window_id);
        self.thumbar_signatures.remove(&window_id);
    }

    /// The session the Dock/tray menu controls: the most recently
    /// started playing one, else the focused window's, else the most
    /// recently updated one with metadata. `window_state` reports
    /// `(is_destroyed, is_focused)` per window.
    pub fn dock_media_session(
        &self,
        window_state: impl Fn(i64) -> (bool, bool),
    ) -> Option<&DockMediaSession> {
        let current: Vec<&DockMediaSession> = self
            .sessions
            .iter()
            .filter(|session| !window_state(session.window_id).0)
            .collect();
        let playing: Vec<&DockMediaSession> = current
            .iter()
            .copied()
            .filter(|session| session.playback_state == "playing")
            .collect();
        if !playing.is_empty() {
            // The JS reduce keeps the later session on a tie.
            return playing.into_iter().reduce(|latest, session| {
                if session.last_played_at > latest.last_played_at {
                    session
                } else {
                    latest
                }
            });
        }
        if let Some(focused) = current
            .iter()
            .copied()
            .find(|session| session.has_metadata && window_state(session.window_id).1)
        {
            return Some(focused);
        }
        let mut with_metadata: Vec<&DockMediaSession> = current
            .into_iter()
            .filter(|session| session.has_metadata)
            .collect();
        // Stable, as the JS sort is.
        with_metadata.sort_by(|a, b| {
            b.updated_at
                .partial_cmp(&a.updated_at)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        with_metadata.into_iter().next()
    }

    /// The session to control: a named window's own, or the app's
    /// current media when `window_id` is `None`.
    pub fn media_control_session(
        &self,
        window_id: Option<i64>,
        window_state: impl Fn(i64) -> (bool, bool),
    ) -> Option<&DockMediaSession> {
        match window_id {
            Some(window_id) => self
                .sessions
                .iter()
                .find(|session| session.window_id == window_id),
            None => self.dock_media_session(window_state),
        }
    }

    /// Whether requesting `action` would reach a session that offers
    /// it, and from which window.
    pub fn request_dock_media_action(
        &self,
        action: &str,
        window_id: Option<i64>,
        window_state: impl Fn(i64) -> (bool, bool),
    ) -> Option<i64> {
        let session = self.media_control_session(window_id, window_state)?;
        if session.actions.contains(action) {
            Some(session.window_id)
        } else {
            None
        }
    }

    /// Previous / play-or-pause / next for the controlled session.
    pub fn create_media_menu_items(
        &self,
        window_id: Option<i64>,
        window_state: impl Fn(i64) -> (bool, bool),
    ) -> Vec<MediaMenuItem> {
        let session = self.media_control_session(window_id, window_state);
        let has = |action: &str| session.is_some_and(|session| session.actions.contains(action));
        let toggle = if session.is_some_and(|s| s.playback_state == "playing") {
            "pause"
        } else {
            "play"
        };
        vec![
            MediaMenuItem {
                label: self.labels.previous.clone(),
                icon: "backward-step",
                enabled: has("previoustrack"),
                action: "previoustrack",
                details: MediaActionDetails::None,
            },
            MediaMenuItem {
                label: if toggle == "pause" {
                    self.labels.pause.clone()
                } else {
                    self.labels.play.clone()
                },
                icon: toggle,
                enabled: has(toggle),
                action: toggle,
                details: if toggle == "play" {
                    MediaActionDetails::AllowBackground
                } else {
                    MediaActionDetails::None
                },
            },
            MediaMenuItem {
                label: self.labels.next.clone(),
                icon: "forward-step",
                enabled: has("nexttrack"),
                action: "nexttrack",
                details: MediaActionDetails::None,
            },
        ]
    }

    /// The thumbnail toolbar of each window controls its own media.
    /// Returns the windows whose buttons changed and must be set;
    /// `set_succeeded` is consulted per window as the caller sets them,
    /// and only a successful set records the signature, so this takes
    /// the updates one at a time through [`Self::thumbar_updates`] and
    /// [`Self::record_thumbar`]. Windows only: the caller checks the
    /// platform, as the original does.
    pub fn thumbar_updates(
        &self,
        icon_pack: &str,
        window_state: impl Fn(i64) -> (bool, bool),
    ) -> Vec<ThumbarUpdate> {
        let mut updates = Vec::new();
        for session in &self.sessions {
            if window_state(session.window_id).0 {
                continue;
            }
            let seek_item = |action: &'static str, label: &str, icon: &'static str| MediaMenuItem {
                label: label.to_string(),
                icon,
                enabled: session.actions.contains(action),
                action,
                details: MediaActionDetails::SeekOffset10,
            };
            let mut items = Vec::new();
            // Without items, the buttons that a window already shows are removed.
            if self.show_taskbar_media_buttons
                && (session.actions.contains("play") || session.actions.contains("pause"))
            {
                let menu = self.create_media_menu_items(Some(session.window_id), &window_state);
                let mut menu = menu.into_iter();
                items.push(menu.next().unwrap());
                items.push(seek_item("seekbackward", &self.labels.rewind, "rewind-10"));
                items.push(menu.next().unwrap());
                items.push(seek_item("seekforward", &self.labels.forward, "forward-10"));
                items.push(menu.next().unwrap());
            }
            let sig = (icon_pack.to_string(), signature(&items));
            if self.thumbar_signatures.get(&session.window_id) == Some(&sig) {
                continue;
            }
            if items.is_empty() && !self.thumbar_signatures.contains_key(&session.window_id) {
                continue;
            }
            updates.push(ThumbarUpdate {
                window_id: session.window_id,
                items,
            });
        }
        updates
    }

    /// Records a thumbnail toolbar the caller set successfully
    /// (Electron's `setThumbarButtons` returning true), so the same
    /// buttons are not set again.
    pub fn record_thumbar(&mut self, icon_pack: &str, update: &ThumbarUpdate) {
        self.thumbar_signatures.insert(
            update.window_id,
            (icon_pack.to_string(), signature(&update.items)),
        );
    }

    /// Whether the Dock menu must be rebuilt for these media items,
    /// recording the signature when it must. The caller checks the
    /// platform and that a Dock exists, and appends the separator and
    /// the New Window item.
    pub fn dock_menu_changed(&mut self, media_items: &[MediaMenuItem]) -> bool {
        let sig = (self.labels.new_window.clone(), signature(media_items));
        if self.dock_menu_signature.as_ref() == Some(&sig) {
            return false;
        }
        self.dock_menu_signature = Some(sig);
        true
    }

    /// `value !== false` in the original: only an explicit `false`
    /// hides the taskbar media buttons.
    pub fn set_show_taskbar_media_buttons(&mut self, value: Option<bool>) {
        self.show_taskbar_media_buttons = value != Some(false);
    }

    pub fn new_window_label(&self) -> &str {
        &self.labels.new_window
    }

    /// Replaces the labels with translations of
    /// [`DOCK_MEDIA_LABEL_KEYS`], in order.
    pub fn translate(&mut self, labels: DockMediaLabels) {
        self.labels = labels;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update<'a>(
        playback_state: &'a str,
        started: bool,
        metadata: bool,
        actions: Option<&'a [&'a str]>,
    ) -> MediaSessionUpdate<'a> {
        MediaSessionUpdate {
            playback_state,
            playback_started: started,
            has_metadata: metadata,
            actions,
        }
    }

    #[test]
    fn sequence_advances_only_on_a_fresh_play() {
        assert!(should_advance_dock_media_sequence("playing", true));
        assert!(!should_advance_dock_media_sequence("playing", false));
        assert!(!should_advance_dock_media_sequence("paused", true));
    }

    #[test]
    fn playing_session_wins_by_start_order() {
        let mut dock = DockMedia::new();
        assert!(dock.update_media_session(
            1,
            update("playing", true, true, Some(&["pause"])),
            100.0
        ));
        assert!(dock.update_media_session(
            2,
            update("playing", true, true, Some(&["pause"])),
            200.0
        ));
        // A republication from window 1 does not take the menu back.
        assert!(!dock.update_media_session(
            1,
            update("playing", false, true, Some(&["pause"])),
            300.0
        ));
        assert_eq!(
            dock.dock_media_session(|_| (false, false))
                .map(|s| s.window_id),
            Some(2)
        );
        // Resuming window 1 does.
        dock.update_media_session(1, update("paused", false, true, Some(&["play"])), 400.0);
        dock.update_media_session(1, update("playing", true, true, Some(&["pause"])), 500.0);
        assert_eq!(
            dock.dock_media_session(|_| (false, false))
                .map(|s| s.window_id),
            Some(1)
        );
        // A destroyed window is skipped even while playing.
        assert_eq!(
            dock.dock_media_session(|id| (id == 1, false))
                .map(|s| s.window_id),
            Some(2)
        );
    }

    #[test]
    fn focused_then_most_recent_metadata_session() {
        let mut dock = DockMedia::new();
        dock.update_media_session(1, update("paused", false, true, Some(&["play"])), 100.0);
        dock.update_media_session(2, update("paused", false, true, Some(&["play"])), 200.0);
        dock.update_media_session(3, update("paused", false, false, Some(&["play"])), 300.0);
        assert_eq!(
            dock.dock_media_session(|id| (false, id == 1))
                .map(|s| s.window_id),
            Some(1)
        );
        assert_eq!(
            dock.dock_media_session(|_| (false, false))
                .map(|s| s.window_id),
            Some(2)
        );
        // Unknown playback states are stored as none; no metadata, no session.
        let mut dock = DockMedia::new();
        dock.update_media_session(1, update("buffering", true, false, None), 0.0);
        assert_eq!(dock.dock_media_session(|_| (false, true)), None);
    }

    #[test]
    fn menu_items_and_action_gate() {
        let mut dock = DockMedia::new();
        dock.update_media_session(
            1,
            update("paused", false, true, Some(&["play", "nexttrack"])),
            0.0,
        );
        let items = dock.create_media_menu_items(None, |_| (false, false));
        assert_eq!(
            items
                .iter()
                .map(|i| (i.label.as_str(), i.enabled))
                .collect::<Vec<_>>(),
            vec![("Previous", false), ("Play", true), ("Next", true)]
        );
        assert_eq!(items[1].details, MediaActionDetails::AllowBackground);
        assert_eq!(
            dock.request_dock_media_action("play", None, |_| (false, false)),
            Some(1)
        );
        assert_eq!(
            dock.request_dock_media_action("pause", None, |_| (false, false)),
            None
        );
        assert_eq!(
            dock.request_dock_media_action("play", Some(9), |_| (false, false)),
            None
        );

        dock.update_media_session(1, update("playing", true, true, Some(&["pause"])), 1.0);
        let items = dock.create_media_menu_items(None, |_| (false, false));
        assert_eq!(items[1].label, "Pause");
        assert_eq!(items[1].details, MediaActionDetails::None);

        // No session at all: a disabled Play menu.
        let dock = DockMedia::new();
        let items = dock.create_media_menu_items(None, |_| (false, false));
        assert!(items.iter().all(|item| !item.enabled));
        assert_eq!(items[1].label, "Play");
    }

    #[test]
    fn thumbar_updates_are_deduplicated_by_signature() {
        let mut dock = DockMedia::new();
        dock.update_media_session(
            1,
            update("paused", false, true, Some(&["play", "seekforward"])),
            0.0,
        );
        dock.update_media_session(2, update("none", false, false, Some(&[])), 0.0);
        let updates = dock.thumbar_updates("material", |_| (false, false));
        // Window 2 has no buttons and never had any: nothing to set.
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].window_id, 1);
        assert_eq!(
            updates[0]
                .items
                .iter()
                .map(|i| i.action)
                .collect::<Vec<_>>(),
            vec![
                "previoustrack",
                "seekbackward",
                "play",
                "seekforward",
                "nexttrack"
            ]
        );
        assert_eq!(
            updates[0].items[1].details,
            MediaActionDetails::SeekOffset10
        );
        assert!(!updates[0].items[1].enabled);
        assert!(updates[0].items[3].enabled);

        dock.record_thumbar("material", &updates[0]);
        assert!(dock
            .thumbar_updates("material", |_| (false, false))
            .is_empty());
        // A new icon pack rebuilds the buttons.
        assert_eq!(dock.thumbar_updates("remix", |_| (false, false)).len(), 1);

        // Hiding the buttons removes the ones already shown, once.
        dock.set_show_taskbar_media_buttons(Some(false));
        let updates = dock.thumbar_updates("material", |_| (false, false));
        assert_eq!(updates.len(), 1);
        assert!(updates[0].items.is_empty());
        dock.record_thumbar("material", &updates[0]);
        assert!(dock
            .thumbar_updates("material", |_| (false, false))
            .is_empty());
        // Only an explicit false hides them.
        dock.set_show_taskbar_media_buttons(None);
        assert_eq!(
            dock.thumbar_updates("material", |_| (false, false)).len(),
            1
        );

        // Closing the window forgets its signature.
        dock.window_closed(1);
        assert!(dock
            .thumbar_updates("material", |_| (false, false))
            .is_empty());
    }

    #[test]
    fn dock_menu_signature_and_labels() {
        let mut dock = DockMedia::new();
        let items = dock.create_media_menu_items(None, |_| (false, false));
        assert!(dock.dock_menu_changed(&items));
        assert!(!dock.dock_menu_changed(&items));
        assert_eq!(dock.new_window_label(), "New Window");
        dock.translate(DockMediaLabels {
            new_window: "Nieuw venster".to_string(),
            ..DockMediaLabels::default()
        });
        assert_eq!(dock.new_window_label(), "Nieuw venster");
        // The New Window label is part of the signature.
        assert!(dock.dock_menu_changed(&items));
    }
}
