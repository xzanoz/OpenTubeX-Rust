//! Port of the watch view's `captureLoad` method in
//! `src/renderer/views/Watch/Watch.js`. The unit tests below mirror
//! `tests/unit/watch-load-guard.test.mjs`.
//!
//! The player instance identity becomes a caller-owned `player_id`;
//! `isCurrentVideoLoad` is inlined from the same view (generation and
//! route video ID must still match).

/// The watch-view state a captured load is compared against.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchLoadState {
    pub video_load_generation: i64,
    pub video_id: String,
    /// `tabRoute.params.id`
    pub route_video_id: String,
    pub playback_engine_switch_generation: i64,
    pub playback_source_key: i64,
    pub format_selection_generation: i64,
    /// Identity of `$refs.player`, if one is mounted.
    pub player_id: Option<u64>,
}

/// Which engine generation to capture: JS `false`, `true` (the current
/// one), or an explicit generation number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EngineCapture {
    #[default]
    Ignore,
    Current,
    Generation(i64),
}

/// The dimensions a load captures; unset ones are not compared.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptureLoadOptions {
    pub load_generation: Option<i64>,
    pub video_id: Option<String>,
    pub engine: EngineCapture,
    pub player: bool,
    pub source: bool,
    pub format: bool,
}

/// A load captured from a [`WatchLoadState`]; stale once any dimension it
/// captured changes, and only then.
#[derive(Clone, Debug, PartialEq)]
pub struct CapturedLoad {
    load_generation: i64,
    video_id: String,
    engine_generation: Option<i64>,
    player: bool,
    player_id: Option<u64>,
    source: bool,
    source_key: i64,
    format: bool,
    format_selection_generation: i64,
}

impl WatchLoadState {
    pub fn capture_load(&self, options: CaptureLoadOptions) -> CapturedLoad {
        CapturedLoad {
            load_generation: options
                .load_generation
                .unwrap_or(self.video_load_generation),
            video_id: options.video_id.unwrap_or_else(|| self.video_id.clone()),
            engine_generation: match options.engine {
                EngineCapture::Ignore => None,
                EngineCapture::Current => Some(self.playback_engine_switch_generation),
                EngineCapture::Generation(generation) => Some(generation),
            },
            player: options.player,
            player_id: if options.player { self.player_id } else { None },
            source: options.source,
            source_key: self.playback_source_key,
            format: options.format,
            format_selection_generation: self.format_selection_generation,
        }
    }

    fn is_current_video_load(&self, load_generation: i64, video_id: &str) -> bool {
        load_generation == self.video_load_generation && video_id == self.route_video_id
    }
}

impl CapturedLoad {
    pub fn is_current(&self, state: &WatchLoadState) -> bool {
        state.is_current_video_load(self.load_generation, &self.video_id)
            && self
                .engine_generation
                .is_none_or(|generation| generation == state.playback_engine_switch_generation)
            && (!self.player || self.player_id == state.player_id)
            && (!self.source || self.source_key == state.playback_source_key)
            && (!self.format
                || self.format_selection_generation == state.format_selection_generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_captured_load_turns_stale_when_a_dimension_it_captured_changes_and_only_then() {
        let player = 1;
        let mut view = WatchLoadState {
            video_load_generation: 3,
            video_id: "video".into(),
            route_video_id: "video".into(),
            playback_engine_switch_generation: 0,
            playback_source_key: 0,
            format_selection_generation: 0,
            player_id: Some(player),
        };
        // The first engine switch generation is 0, which must still be compared
        let engine_switch = view.capture_load(CaptureLoadOptions {
            engine: EngineCapture::Generation(view.playback_engine_switch_generation),
            ..Default::default()
        });
        let player_source = view.capture_load(CaptureLoadOptions {
            player: true,
            source: true,
            ..Default::default()
        });

        view.player_id = Some(2);
        assert!(engine_switch.is_current(&view));
        assert!(!player_source.is_current(&view));
        view.player_id = Some(player);

        view.playback_engine_switch_generation += 1;
        assert!(!engine_switch.is_current(&view));
        assert!(player_source.is_current(&view));

        view.route_video_id = "next".into();
        assert!(!player_source.is_current(&view));
    }
}
