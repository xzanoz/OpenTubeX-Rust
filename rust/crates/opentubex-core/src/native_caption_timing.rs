//! Port of `src/renderer/helpers/player/nativeCaptionTiming.js`.
//! The unit tests below mirror `tests/unit/native-caption-timing.test.mjs`.
//!
//! Native playback supplies Shaka only the browser's active cues. Shift
//! those cues before activation; the UI displayer must then use a zero
//! delay. Cue and track identity, which the original keys by object in
//! WeakMaps, is carried by `id` here; event listeners stay with the
//! caller, which forwards events to [`NativeCaptionTiming::handle_event`].

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    pub id: u64,
    pub start_time: f64,
    pub end_time: f64,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: u64,
    pub mode: &'static str,
    pub kind: &'static str,
    pub cues: Vec<Cue>,
}

#[derive(Clone, Copy)]
struct Original {
    start: f64,
    end: f64,
    applied_start: f64,
    applied_end: f64,
}

#[derive(Default)]
pub struct NativeCaptionTiming {
    originals: HashMap<u64, Original>,
    tracks: HashMap<u64, (f64, Vec<u64>)>,
    has_shifted_cues: bool,
    released: bool,
}

impl NativeCaptionTiming {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shift cues by `offset` (`None` while playback uses MSE).
    /// `clear_displayed_cues` discards Shaka's copies of old timings and
    /// runs at most once per update. Returns the ids of tracks that
    /// changed, for which the original dispatches `cuechange`.
    pub fn update(
        &mut self,
        tracks: &mut [Track],
        offset: Option<f64>,
        mut clear_displayed_cues: impl FnMut(),
    ) -> Vec<u64> {
        let Some(offset) = offset else {
            return Vec::new();
        };
        if offset == 0.0 && !self.has_shifted_cues {
            return Vec::new();
        }
        let mut cleared = false;
        let mut changed = Vec::new();
        for track in tracks.iter_mut() {
            if track.mode == "disabled" || !matches!(track.kind, "captions" | "subtitles") {
                continue;
            }
            if track.cues.is_empty() {
                continue;
            }
            if let Some((previous_offset, previous_cues)) = self.tracks.get(&track.id) {
                let unchanged = *previous_offset == offset
                    && previous_cues.len() == track.cues.len()
                    && track.cues.iter().enumerate().all(|(index, cue)| {
                        previous_cues[index] == cue.id
                            && self.originals.get(&cue.id).is_some_and(|original| {
                                original.applied_start == cue.start_time
                                    && original.applied_end == cue.end_time
                            })
                    });
                if unchanged {
                    continue;
                }
            }
            self.has_shifted_cues |= offset != 0.0;
            if !cleared {
                clear_displayed_cues();
                cleared = true;
            }
            for cue in &mut track.cues {
                let original = self.originals.entry(cue.id).or_insert(Original {
                    start: cue.start_time,
                    end: cue.end_time,
                    applied_start: cue.start_time,
                    applied_end: cue.end_time,
                });
                // Preserve source retiming without applying our offset a
                // second time. A just-inserted original matches by
                // construction, so this only fires for known cues.
                if cue.start_time != original.applied_start {
                    original.start = cue.start_time;
                }
                if cue.end_time != original.applied_end {
                    original.end = cue.end_time;
                }
                original.applied_start = (original.start + offset).max(0.0);
                original.applied_end = (original.end + offset).max(0.0);
                cue.start_time = original.applied_start;
                cue.end_time = original.applied_end;
            }
            self.tracks.insert(
                track.id,
                (offset, track.cues.iter().map(|cue| cue.id).collect()),
            );
            changed.push(track.id);
        }
        changed
    }

    /// Forward a video/text-track event (`load`, `timeupdate`, `seeked`,
    /// `addtrack`, `change`); after [`Self::release`] events no longer
    /// reach the binding, as its listeners are removed.
    pub fn handle_event(
        &mut self,
        tracks: &mut [Track],
        offset: Option<f64>,
        clear_displayed_cues: impl FnMut(),
    ) -> Vec<u64> {
        if self.released {
            return Vec::new();
        }
        self.update(tracks, offset, clear_displayed_cues)
    }

    /// Restore every cue's original timing and stop reacting to events.
    pub fn release(&mut self, tracks: &mut [Track]) {
        self.released = true;
        for track in tracks.iter_mut() {
            for cue in &mut track.cues {
                if let Some(original) = self.originals.get(&cue.id) {
                    cue.start_time = original.start;
                    cue.end_time = original.end;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn cue(id: u64, start_time: f64, end_time: f64) -> Cue {
        Cue {
            id,
            start_time,
            end_time,
        }
    }

    fn fixture(offset: Option<f64>) -> (NativeCaptionTiming, Vec<Track>, Cell<usize>, Cell<usize>) {
        let mut binding = NativeCaptionTiming::new();
        let mut tracks = vec![Track {
            id: 1,
            mode: "hidden",
            kind: "captions",
            cues: vec![cue(1, 5.0, 7.0)],
        }];
        let clears = Cell::new(0);
        let cue_changes = Cell::new(0);
        // The original binds and immediately updates.
        let changed = binding.update(&mut tracks, offset, || clears.set(clears.get() + 1));
        cue_changes.set(changed.len());
        (binding, tracks, clears, cue_changes)
    }

    fn times(cue: &Cue) -> (f64, f64) {
        (cue.start_time, cue.end_time)
    }

    #[test]
    fn shifts_native_cues_from_their_original_times_without_accumulating() {
        let (mut binding, mut tracks, clears, cue_changes) = fixture(Some(-2.0));
        assert_eq!(times(&tracks[0].cues[0]), (3.0, 5.0));
        let update = |binding: &mut NativeCaptionTiming, tracks: &mut [Track], offset| {
            let changed = binding.update(tracks, offset, || clears.set(clears.get() + 1));
            cue_changes.set(cue_changes.get() + changed.len());
        };
        update(&mut binding, &mut tracks, Some(3.0));
        assert_eq!(times(&tracks[0].cues[0]), (8.0, 10.0));
        update(&mut binding, &mut tracks, Some(0.0));
        assert_eq!(times(&tracks[0].cues[0]), (5.0, 7.0));
        assert_eq!((clears.get(), cue_changes.get()), (3, 3));
        // A timeupdate with nothing changed clears and fires nothing.
        let changed = binding.handle_event(&mut tracks, Some(0.0), || clears.set(clears.get() + 1));
        assert!(changed.is_empty());
        assert_eq!((clears.get(), cue_changes.get()), (3, 3));
        binding.release(&mut tracks);
    }

    #[test]
    fn shifts_newly_loaded_cues_and_leaves_other_tracks_alone() {
        let (mut binding, mut tracks, _, _) = fixture(None);
        assert_eq!(times(&tracks[0].cues[0]), (5.0, 7.0));
        tracks[0].mode = "disabled";
        binding.update(&mut tracks, Some(-10.0), || {});
        tracks[0].mode = "hidden";
        tracks[0].kind = "chapters";
        binding.update(&mut tracks, Some(-10.0), || {});
        assert_eq!(times(&tracks[0].cues[0]), (5.0, 7.0));
        tracks[0].kind = "subtitles";
        binding.handle_event(&mut tracks, Some(-10.0), || {});
        assert_eq!(times(&tracks[0].cues[0]), (0.0, 0.0));
        tracks[0].cues.push(cue(2, 20.0, 22.0));
        binding.handle_event(&mut tracks, Some(-10.0), || {});
        assert_eq!(times(&tracks[0].cues[1]), (10.0, 12.0));
        binding.release(&mut tracks);
        assert_eq!(times(&tracks[0].cues[0]), (5.0, 7.0));
        assert_eq!(times(&tracks[0].cues[1]), (20.0, 22.0));
        binding.handle_event(&mut tracks, Some(1.0), || {});
        binding.handle_event(&mut tracks, Some(1.0), || {});
        assert_eq!(times(&tracks[0].cues[1]), (20.0, 22.0));
    }

    #[test]
    fn adjusts_and_restores_every_cue_in_a_live_list() {
        let (mut binding, mut tracks, _, _) = fixture(None);
        tracks[0].cues = vec![cue(1, 1.0, 2.0), cue(2, 2.0, 3.0), cue(3, 3.0, 4.0)];
        binding.update(&mut tracks, Some(-2.5), || {});
        let shifted: Vec<_> = tracks[0].cues.iter().map(times).collect();
        assert_eq!(shifted, [(0.0, 0.0), (0.0, 0.5), (0.5, 1.5)]);
        binding.release(&mut tracks);
        let restored: Vec<_> = tracks[0].cues.iter().map(times).collect();
        assert_eq!(restored, [(1.0, 2.0), (2.0, 3.0), (3.0, 4.0)]);
    }

    #[test]
    fn shifts_replaced_and_retimed_interior_cues() {
        let (mut binding, mut tracks, _, _) = fixture(None);
        tracks[0].cues = vec![cue(1, 2.0, 4.0), cue(2, 5.0, 7.0), cue(3, 10.0, 12.0)];
        binding.update(&mut tracks, Some(-2.0), || {});
        tracks[0].cues[1] = cue(4, 6.0, 8.0);
        binding.handle_event(&mut tracks, Some(-2.0), || {});
        assert_eq!(times(&tracks[0].cues[1]), (4.0, 6.0));
        tracks[0].cues[1].end_time = 9.0;
        binding.handle_event(&mut tracks, Some(-2.0), || {});
        assert_eq!(times(&tracks[0].cues[1]), (4.0, 7.0));
        tracks[0].cues[1].start_time = 7.0;
        binding.handle_event(&mut tracks, Some(-2.0), || {});
        assert_eq!(times(&tracks[0].cues[1]), (5.0, 7.0));
        binding.release(&mut tracks);
        assert_eq!(times(&tracks[0].cues[1]), (7.0, 9.0));
    }
}
