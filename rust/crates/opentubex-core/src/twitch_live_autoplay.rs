//! Port of `src/main/twitchLiveAutoplay.js`. The unit tests below mirror
//! `tests/unit/twitch-live-autoplay.test.mjs`.
//!
//! Caller boundary: the state file and the live tabs stay with the
//! caller. It loads the saved state (`readJsonState` with the
//! `hasDismissedStreams` shape check, reported as [`SavedDismissed`]),
//! writes `{ dismissed }` atomically with mode `0o600` when
//! [`TwitchLiveAutoplay::save_dismissed`] asks, and opens, inspects and
//! closes background tabs through [`AutoplayTabs`]. The JS serializes
//! its asynchronous updates on a queue; this port runs each update to
//! completion before returning, so callers must not overlap calls. A
//! save failure is returned and retried by the next update, as in the
//! JS, where the queued task rejects but later tasks still run.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoplayChannel {
    pub id: String,
    pub login: String,
}

/// One live stream from the followed-channels feed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveStream {
    pub channel_id: String,
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoplayTabState {
    Playing,
    /// The user opened the tab, which made it theirs.
    Shown,
    /// The stream plays in another tab the user opened.
    Redundant,
    /// The app unloaded the tab, so it plays no more.
    Unloaded,
    /// Its window closed, unlike `Closed`, where the user closed the tab.
    Gone,
    Closed,
}

/// The caller's tabs. `open` resolves with the ID of the background tab
/// that plays the stream; `close` resolves with false when the user
/// closed or opened the tab meanwhile.
pub struct AutoplayTabs<O, G, C> {
    pub open: O,
    pub get_state: G,
    pub close: C,
}

/// What loading the state file found: the dismissed stream of each
/// channel, nothing saved yet, or a shape `hasDismissedStreams`
/// rejects, which the JS also treats as nothing saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedDismissed {
    Missing,
    Invalid,
    Dismissed(Vec<(String, String)>),
}

/// The caller's state file.
pub struct AutoplayStorage<L, S> {
    pub load: L,
    /// Writes the dismissed streams; an error keeps them marked changed.
    pub save: S,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AutoplayedStream {
    login: String,
    stream_id: String,
    tab_id: String,
}

/// Plays the live streams of the Twitch channels the user chose in
/// background tabs while the app runs, so that the Twitch account keeps
/// its watch streaks and earns channel points.
#[derive(Default)]
pub struct TwitchLiveAutoplay {
    /// The streams that play, by channel, in the order they started.
    playing: Vec<(String, AutoplayedStream)>,
    channel_ids: Vec<String>,
    /// The stream of each channel that shouldn't play again.
    dismissed: Option<Vec<(String, String)>>,
    dismissed_changed: bool,
    stopping: bool,
}

impl TwitchLiveAutoplay {
    pub fn new() -> Self {
        Self::default()
    }

    fn load_dismissed<L, S>(&mut self, storage: &mut AutoplayStorage<L, S>) -> &[(String, String)]
    where
        L: FnMut() -> SavedDismissed,
    {
        if self.dismissed.is_none() {
            self.dismissed = Some(match (storage.load)() {
                SavedDismissed::Dismissed(dismissed) => dismissed,
                SavedDismissed::Missing | SavedDismissed::Invalid => Vec::new(),
            });
        }
        self.dismissed.as_deref().unwrap_or(&[])
    }

    fn dismiss(&mut self, channel_id: &str, stream_id: &str) {
        let Some(dismissed) = &mut self.dismissed else {
            return;
        };
        match dismissed.iter_mut().find(|(id, _)| id == channel_id) {
            Some((_, current)) if current == stream_id => {}
            Some((_, current)) => {
                *current = stream_id.to_string();
                self.dismissed_changed = true;
            }
            None => {
                dismissed.push((channel_id.to_string(), stream_id.to_string()));
                self.dismissed_changed = true;
            }
        }
    }

    fn close<O, G, C>(
        &mut self,
        tabs: &mut AutoplayTabs<O, G, C>,
        channel_id: &str,
        stream_id: &str,
        tab_id: &str,
    ) where
        C: FnMut(&str) -> bool,
    {
        if !(tabs.close)(tab_id) {
            self.dismiss(channel_id, stream_id);
        }
    }

    /// Forgets the streams whose tab the user closed or opened, and
    /// closes the tabs of streams that shouldn't play anymore.
    fn reconcile<O, G, C>(
        &mut self,
        tabs: &mut AutoplayTabs<O, G, C>,
        keeps_playing: impl Fn(&str, &str) -> bool,
    ) where
        G: FnMut(&str, &str) -> AutoplayTabState,
        C: FnMut(&str) -> bool,
    {
        let playing = std::mem::take(&mut self.playing);
        for (channel_id, stream) in playing {
            if self.stopping {
                // The JS returns mid-loop, keeping the rest playing.
                self.playing.push((channel_id, stream));
                continue;
            }
            let state = (tabs.get_state)(&stream.tab_id, &stream.stream_id);
            match state {
                AutoplayTabState::Unloaded | AutoplayTabState::Gone => {
                    // A new tab plays the stream again.
                    if state == AutoplayTabState::Unloaded {
                        self.close(tabs, &channel_id, &stream.stream_id, &stream.tab_id);
                    }
                }
                AutoplayTabState::Shown
                | AutoplayTabState::Redundant
                | AutoplayTabState::Closed => {
                    self.dismiss(&channel_id, &stream.stream_id);
                    if state == AutoplayTabState::Redundant {
                        (tabs.close)(&stream.tab_id);
                    }
                }
                AutoplayTabState::Playing => {
                    if keeps_playing(&channel_id, &stream.stream_id) {
                        self.playing.push((channel_id, stream));
                    } else {
                        self.close(tabs, &channel_id, &stream.stream_id, &stream.tab_id);
                    }
                }
            }
        }
    }

    fn save_dismissed<L, S>(&mut self, storage: &mut AutoplayStorage<L, S>) -> Result<(), String>
    where
        S: FnMut(&[(String, String)]) -> Result<(), String>,
    {
        if !self.dismissed_changed {
            return Ok(());
        }
        self.dismissed_changed = false;
        let dismissed = self.dismissed.clone().unwrap_or_default();
        if let Err(error) = (storage.save)(&dismissed) {
            self.dismissed_changed = true;
            return Err(error);
        }
        Ok(())
    }

    /// Notes the streams whose tab the user closed or opened right away,
    /// while their windows still show which, unlike after the windows
    /// closed.
    fn note_dismissals_now<O, G, C>(&mut self, tabs: &mut AutoplayTabs<O, G, C>)
    where
        G: FnMut(&str, &str) -> AutoplayTabState,
    {
        let playing = std::mem::take(&mut self.playing);
        for (channel_id, stream) in playing {
            let state = (tabs.get_state)(&stream.tab_id, &stream.stream_id);
            if matches!(state, AutoplayTabState::Shown | AutoplayTabState::Closed) {
                self.dismiss(&channel_id, &stream.stream_id);
            } else {
                self.playing.push((channel_id, stream));
            }
        }
    }

    /// Stops the streams of the channels the user no longer chose right
    /// away, as the checks may stop with them.
    pub fn set_channels<O, G, C, L, S>(
        &mut self,
        channels: &[AutoplayChannel],
        tabs: &mut AutoplayTabs<O, G, C>,
        storage: &mut AutoplayStorage<L, S>,
    ) -> Result<(), String>
    where
        G: FnMut(&str, &str) -> AutoplayTabState,
        C: FnMut(&str) -> bool,
        L: FnMut() -> SavedDismissed,
        S: FnMut(&[(String, String)]) -> Result<(), String>,
    {
        self.channel_ids = channels.iter().map(|channel| channel.id.clone()).collect();
        if self.stopping {
            return Ok(());
        }
        self.load_dismissed(storage);
        let channel_ids = self.channel_ids.clone();
        self.reconcile(tabs, |channel_id, _| {
            channel_ids.iter().any(|id| id == channel_id)
        });
        self.save_dismissed(storage)
    }

    /// Plays the new streams of the chosen channels, and closes the tabs
    /// of those that ended, after a check for live streams.
    pub fn update<O, G, C, L, S>(
        &mut self,
        live: &[LiveStream],
        channels: &[AutoplayChannel],
        tabs: &mut AutoplayTabs<O, G, C>,
        storage: &mut AutoplayStorage<L, S>,
    ) -> Result<(), String>
    where
        O: FnMut(&str, &str) -> Option<String>,
        G: FnMut(&str, &str) -> AutoplayTabState,
        C: FnMut(&str) -> bool,
        L: FnMut() -> SavedDismissed,
        S: FnMut(&[(String, String)]) -> Result<(), String>,
    {
        self.channel_ids = channels.iter().map(|channel| channel.id.clone()).collect();
        if self.stopping {
            return Ok(());
        }
        self.load_dismissed(storage);
        // The feed also lists the streams of channels they stream
        // together with; only the chosen channels' own streams play.
        let mut streams: Vec<(String, String, String)> = Vec::new();
        for stream in live {
            let Some(channel) = channels
                .iter()
                .find(|channel| channel.id == stream.channel_id)
            else {
                continue;
            };
            if !self.channel_ids.contains(&channel.id) {
                continue;
            }
            match streams.iter_mut().find(|(id, _, _)| *id == channel.id) {
                Some((_, login, stream_id)) => {
                    *login = channel.login.clone();
                    *stream_id = stream.id.clone();
                }
                None => {
                    streams.push((channel.id.clone(), channel.login.clone(), stream.id.clone()))
                }
            }
        }
        let wanted = streams.clone();
        self.reconcile(tabs, |channel_id, stream_id| {
            wanted
                .iter()
                .any(|(id, _, current)| id == channel_id && current == stream_id)
        });
        for (channel_id, login, stream_id) in streams {
            if self.playing.iter().any(|(id, _)| *id == channel_id) {
                continue;
            }
            let dismissed = self.dismissed.clone().unwrap_or_default();
            if dismissed
                .iter()
                .any(|(id, current)| *id == channel_id && *current == stream_id)
            {
                continue;
            }
            // A closed stream plays again only once the channel streams
            // anew, not when a check misses it or the user stops
            // choosing the channel for a while.
            if let Some(dismissed) = &mut self.dismissed {
                if let Some(at) = dismissed.iter().position(|(id, _)| *id == channel_id) {
                    dismissed.remove(at);
                    self.dismissed_changed = true;
                }
            }
            if self.stopping {
                break;
            }
            let Some(tab_id) = (tabs.open)(&login, &stream_id) else {
                continue;
            };
            // The user may have stopped choosing the channel meanwhile.
            if !self.channel_ids.contains(&channel_id) {
                self.close(tabs, &channel_id, &stream_id, &tab_id);
            } else {
                self.playing.push((
                    channel_id,
                    AutoplayedStream {
                        login,
                        stream_id,
                        tab_id,
                    },
                ));
            }
        }
        self.save_dismissed(storage)
    }

    /// The background tab that plays the stream of a channel, such as for
    /// its notification, which then shows that tab instead of opening
    /// another.
    pub fn find_tab<O, G, C>(
        &mut self,
        login: &str,
        tabs: &mut AutoplayTabs<O, G, C>,
    ) -> Option<String>
    where
        G: FnMut(&str, &str) -> AutoplayTabState,
    {
        if self.stopping {
            return None;
        }
        for (_, stream) in &self.playing {
            if stream.login == login
                && (tabs.get_state)(&stream.tab_id, &stream.stream_id) == AutoplayTabState::Playing
            {
                return Some(stream.tab_id.clone());
            }
        }
        None
    }

    /// Saves the streams whose tab the user closed or opened, before a
    /// window closes, which closes the tabs in it too.
    pub fn note_dismissals<O, G, C, L, S>(
        &mut self,
        tabs: &mut AutoplayTabs<O, G, C>,
        storage: &mut AutoplayStorage<L, S>,
    ) -> Result<(), String>
    where
        G: FnMut(&str, &str) -> AutoplayTabState,
        L: FnMut() -> SavedDismissed,
        S: FnMut(&[(String, String)]) -> Result<(), String>,
    {
        if self.stopping {
            return Ok(());
        }
        self.note_dismissals_now(tabs);
        self.save_dismissed(storage)
    }

    /// Saves the streams whose tab the user closed or opened before the
    /// app quits, and stops, so the windows that close next don't count
    /// as that. The JS logs a save failure instead of rejecting.
    pub fn stop<O, G, C, L, S>(
        &mut self,
        tabs: &mut AutoplayTabs<O, G, C>,
        storage: &mut AutoplayStorage<L, S>,
    ) -> Result<(), String>
    where
        G: FnMut(&str, &str) -> AutoplayTabState,
        L: FnMut() -> SavedDismissed,
        S: FnMut(&[(String, String)]) -> Result<(), String>,
    {
        if self.stopping {
            return Ok(());
        }
        self.note_dismissals_now(tabs);
        self.playing.clear();
        self.stopping = true;
        self.save_dismissed(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const CHANNEL: (&str, &str) = ("1001", "streamer");
    const OTHER: (&str, &str) = ("1002", "other");

    fn channels(list: &[(&str, &str)]) -> Vec<AutoplayChannel> {
        list.iter()
            .map(|(id, login)| AutoplayChannel {
                id: id.to_string(),
                login: login.to_string(),
            })
            .collect()
    }

    fn stream(channel_id: &str, id: &str) -> LiveStream {
        LiveStream {
            channel_id: channel_id.to_string(),
            id: id.to_string(),
        }
    }

    #[derive(Clone)]
    struct Tab {
        stream_id: String,
        state: AutoplayTabState,
        taken_over: bool,
    }

    type TestTabs = AutoplayTabs<
        Box<dyn FnMut(&str, &str) -> Option<String>>,
        Box<dyn FnMut(&str, &str) -> AutoplayTabState>,
        Box<dyn FnMut(&str) -> bool>,
    >;
    type TestStorage = AutoplayStorage<
        Box<dyn FnMut() -> SavedDismissed>,
        Box<dyn FnMut(&[(String, String)]) -> Result<(), String>>,
    >;

    struct Harness {
        tabs: Rc<RefCell<Vec<(String, Tab)>>>,
        opened: Rc<RefCell<Vec<String>>>,
        saved: Rc<RefCell<Vec<(String, String)>>>,
    }

    impl Harness {
        fn new() -> Self {
            Harness {
                tabs: Rc::new(RefCell::new(Vec::new())),
                opened: Rc::new(RefCell::new(Vec::new())),
                saved: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn autoplay_tabs(&self) -> TestTabs {
            let tabs = self.tabs.clone();
            let opened = self.opened.clone();
            let mut next_id = 0;
            let open_tabs = tabs.clone();
            let state_tabs = tabs.clone();
            AutoplayTabs {
                open: Box::new(move |_login: &str, stream_id: &str| {
                    next_id += 1;
                    let id = format!("tab-{next_id}");
                    open_tabs.borrow_mut().push((
                        id.clone(),
                        Tab {
                            stream_id: stream_id.to_string(),
                            state: AutoplayTabState::Playing,
                            taken_over: false,
                        },
                    ));
                    opened.borrow_mut().push(stream_id.to_string());
                    Some(id)
                }),
                get_state: Box::new(move |tab_id: &str, stream_id: &str| {
                    let mut tabs = state_tabs.borrow_mut();
                    let Some(at) = tabs.iter().position(|(id, _)| id == tab_id) else {
                        return AutoplayTabState::Closed;
                    };
                    let tab = &tabs[at].1;
                    if tab.state == AutoplayTabState::Gone {
                        let state = tab.state;
                        tabs.remove(at);
                        return state;
                    }
                    if tab.stream_id == stream_id {
                        tab.state
                    } else {
                        AutoplayTabState::Shown
                    }
                }),
                close: Box::new(move |tab_id: &str| {
                    let mut tabs = tabs.borrow_mut();
                    let Some(at) = tabs.iter().position(|(id, _)| id == tab_id) else {
                        return true;
                    };
                    if tabs[at].1.taken_over {
                        tabs[at].1.state = AutoplayTabState::Shown;
                        return false;
                    }
                    tabs.remove(at);
                    true
                }),
            }
        }

        fn storage(&self) -> TestStorage {
            let saved = self.saved.clone();
            let load_saved = saved.clone();
            AutoplayStorage {
                load: Box::new(move || {
                    let dismissed = load_saved.borrow().clone();
                    if dismissed.is_empty() {
                        SavedDismissed::Missing
                    } else {
                        SavedDismissed::Dismissed(dismissed)
                    }
                }),
                save: Box::new(move |dismissed: &[(String, String)]| {
                    *saved.borrow_mut() = dismissed.to_vec();
                    Ok(())
                }),
            }
        }

        fn playing_streams(&self) -> Vec<String> {
            self.tabs
                .borrow()
                .iter()
                .filter(|(_, tab)| tab.state == AutoplayTabState::Playing)
                .map(|(_, tab)| tab.stream_id.clone())
                .collect()
        }

        fn set_state(&self, stream_id: &str, state: AutoplayTabState) {
            for (_, tab) in self.tabs.borrow_mut().iter_mut() {
                if tab.stream_id == stream_id {
                    tab.state = state;
                }
            }
        }

        fn remove_stream(&self, stream_id: &str) {
            self.tabs
                .borrow_mut()
                .retain(|(_, tab)| tab.stream_id != stream_id);
        }
    }

    #[test]
    fn plays_each_stream_once_and_closes_its_tab_when_it_ends() {
        let harness = Harness::new();
        let mut tabs = harness.autoplay_tabs();
        let mut storage = harness.storage();
        let mut autoplay = TwitchLiveAutoplay::new();

        // The other channel isn't chosen, and only streams together with this one.
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1"), stream(OTHER.0, "o1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert_eq!(harness.playing_streams(), ["s1"]);
        let tab_id = harness.tabs.borrow()[0].0.clone();
        assert_eq!(
            autoplay.find_tab(CHANNEL.1, &mut tabs).as_deref(),
            Some(tab_id.as_str())
        );
        assert_eq!(autoplay.find_tab(OTHER.1, &mut tabs), None);

        // Later checks keep the tab that plays it.
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert_eq!(*harness.opened.borrow(), ["s1"]);

        // An unloaded tab makes way for a new one.
        harness.set_state("s1", AutoplayTabState::Unloaded);
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert!(!harness.tabs.borrow().iter().any(|(id, _)| *id == tab_id));
        assert_eq!(*harness.opened.borrow(), ["s1", "s1"]);

        // The stream ended; the next one plays until the channel is unchosen.
        autoplay
            .update(&[], &channels(&[CHANNEL]), &mut tabs, &mut storage)
            .unwrap();
        assert!(harness.playing_streams().is_empty());
        autoplay
            .update(
                &[stream(CHANNEL.0, "s2")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert_eq!(harness.playing_streams(), ["s2"]);
        autoplay.set_channels(&[], &mut tabs, &mut storage).unwrap();
        assert!(harness.playing_streams().is_empty());
        autoplay
            .update(&[stream(CHANNEL.0, "s2")], &[], &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(*harness.opened.borrow(), ["s1", "s1", "s2"]);

        // A tab the user opens while it closes stays theirs.
        autoplay
            .update(
                &[stream(CHANNEL.0, "s3")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        for (_, tab) in harness.tabs.borrow_mut().iter_mut() {
            if tab.stream_id == "s3" {
                tab.taken_over = true;
            }
        }
        autoplay.set_channels(&[], &mut tabs, &mut storage).unwrap();
        assert_eq!(harness.tabs.borrow()[0].1.state, AutoplayTabState::Shown);
        autoplay
            .update(
                &[stream(CHANNEL.0, "s3")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert_eq!(*harness.opened.borrow(), ["s1", "s1", "s2", "s3"]);
    }

    #[test]
    fn never_replays_a_dismissed_stream_also_after_a_restart() {
        let harness = Harness::new();
        let mut tabs = harness.autoplay_tabs();
        let mut storage = harness.storage();
        let mut autoplay = TwitchLiveAutoplay::new();
        let both = channels(&[CHANNEL, OTHER]);
        let live = [stream(CHANNEL.0, "s1"), stream(OTHER.0, "o1")];

        autoplay
            .update(&live, &both, &mut tabs, &mut storage)
            .unwrap();
        harness.remove_stream("s1");
        harness.set_state("o1", AutoplayTabState::Shown);
        autoplay
            .update(&live, &both, &mut tabs, &mut storage)
            .unwrap();
        // Neither a missed check nor unchoosing a channel forgets it.
        autoplay
            .update(&[stream(OTHER.0, "o1")], &both, &mut tabs, &mut storage)
            .unwrap();
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[OTHER]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        let mut autoplay = TwitchLiveAutoplay::new();
        autoplay
            .update(&live, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(*harness.opened.borrow(), ["s1", "o1"]);
        assert_eq!(autoplay.find_tab(OTHER.1, &mut tabs), None);

        // The opened tab stays the user's when its stream ends.
        autoplay
            .update(&[], &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(harness.tabs.borrow().len(), 1);
        assert_eq!(harness.tabs.borrow()[0].1.state, AutoplayTabState::Shown);

        // The next streams play again; a redundant tab closes.
        let live2 = [stream(CHANNEL.0, "s2"), stream(OTHER.0, "o2")];
        autoplay
            .update(&live2, &both, &mut tabs, &mut storage)
            .unwrap();
        let mut playing = harness.playing_streams();
        playing.sort();
        assert_eq!(playing, ["o2", "s2"]);
        harness.set_state("s2", AutoplayTabState::Redundant);
        autoplay
            .update(&live2, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(harness.playing_streams(), ["o2"]);

        // Noted before its window closes, a shown tab stays dismissed.
        harness.set_state("o2", AutoplayTabState::Shown);
        autoplay.note_dismissals(&mut tabs, &mut storage).unwrap();
        harness.set_state("o2", AutoplayTabState::Gone);
        autoplay
            .update(&live2, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(*harness.opened.borrow(), ["s1", "o1", "s2", "o2"]);

        // Closed just before quit stays closed; gone at quit replays.
        let live3 = [stream(CHANNEL.0, "s3"), stream(OTHER.0, "o3")];
        autoplay
            .update(&live3, &both, &mut tabs, &mut storage)
            .unwrap();
        harness.remove_stream("s3");
        autoplay.stop(&mut tabs, &mut storage).unwrap();
        autoplay
            .update(&live3, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(
            *harness.opened.borrow(),
            ["s1", "o1", "s2", "o2", "s3", "o3"]
        );
        harness.tabs.borrow_mut().clear();
        let mut autoplay = TwitchLiveAutoplay::new();
        autoplay
            .update(&live3, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(
            harness.opened.borrow().last().map(String::as_str),
            Some("o3")
        );
        harness.set_state("o3", AutoplayTabState::Gone);
        autoplay
            .update(&live3, &both, &mut tabs, &mut storage)
            .unwrap();
        assert_eq!(
            harness
                .opened
                .borrow()
                .iter()
                .filter(|id| *id == "o3")
                .count(),
            3
        );
    }

    #[test]
    fn save_failure_is_retried_by_the_next_update() {
        let harness = Harness::new();
        let mut tabs = harness.autoplay_tabs();
        let attempts = Rc::new(RefCell::new(0));
        let seen = attempts.clone();
        let mut storage = AutoplayStorage {
            load: || SavedDismissed::Invalid,
            save: move |_: &[(String, String)]| {
                *seen.borrow_mut() += 1;
                if *seen.borrow() == 1 {
                    Err("disk full".to_string())
                } else {
                    Ok(())
                }
            },
        };
        let mut autoplay = TwitchLiveAutoplay::new();
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        harness.remove_stream("s1");
        assert!(autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .is_err());
        autoplay
            .update(
                &[stream(CHANNEL.0, "s1")],
                &channels(&[CHANNEL]),
                &mut tabs,
                &mut storage,
            )
            .unwrap();
        assert_eq!(*attempts.borrow(), 2);
        assert_eq!(*harness.opened.borrow(), ["s1"]);
    }
}
