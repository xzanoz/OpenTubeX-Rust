//! Video lookups that load their API client on first use, ported from
//! `src/renderer/helpers/api/lazyVideoLookups.js`. Keeping the clients
//! behind a dynamic import keeps them out of the startup bundle of the
//! list cards that offer these lookups.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller performs the actual module load and the
//! asynchronous call. This module decides which module and export a
//! lookup resolves to, whether that module still needs its first load,
//! and which arguments are forwarded. The abort signal is opaque here:
//! the caller passes whether one was supplied and forwards its own
//! signal object when [`LookupPlan::forward_signal`] is set.

/// One of the two lazy lookups the source exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoLookup {
    /// `getLocalVideoChannels(videoId)` from `./local`.
    LocalVideoChannels,
    /// `invidiousGetVideoInformation(videoId, signal)` from `./invidious`.
    InvidiousVideoInformation,
}

impl VideoLookup {
    /// The module the dynamic import loads, relative to the source file.
    pub fn module_path(self) -> &'static str {
        match self {
            VideoLookup::LocalVideoChannels => "./local",
            VideoLookup::InvidiousVideoInformation => "./invidious",
        }
    }

    /// The export taken from that module; it has the same name as the
    /// wrapper in the source.
    pub fn export_name(self) -> &'static str {
        match self {
            VideoLookup::LocalVideoChannels => "getLocalVideoChannels",
            VideoLookup::InvidiousVideoInformation => "invidiousGetVideoInformation",
        }
    }

    /// Only the Invidious lookup accepts (and forwards) an abort signal.
    pub fn accepts_signal(self) -> bool {
        matches!(self, VideoLookup::InvidiousVideoInformation)
    }
}

/// A requested lookup, before its client module is loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupRequest {
    pub lookup: VideoLookup,
    pub video_id: String,
    /// Whether the caller supplied an abort signal. The local lookup
    /// never carries one, exactly as in the source.
    pub has_signal: bool,
}

impl LookupRequest {
    pub fn local_video_channels(video_id: impl Into<String>) -> Self {
        Self {
            lookup: VideoLookup::LocalVideoChannels,
            video_id: video_id.into(),
            has_signal: false,
        }
    }

    pub fn invidious_video_information(video_id: impl Into<String>, has_signal: bool) -> Self {
        Self {
            lookup: VideoLookup::InvidiousVideoInformation,
            video_id: video_id.into(),
            has_signal,
        }
    }
}

/// What the caller does to serve one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupPlan {
    pub lookup: VideoLookup,
    pub module_path: &'static str,
    pub export_name: &'static str,
    pub video_id: String,
    /// True only for the first request of each lookup: the dynamic
    /// import loads the client then, and later requests reuse it.
    pub needs_load: bool,
    /// Forward the caller's abort signal as the second argument. The
    /// source passes `signal` through even when it is `undefined`, so
    /// this is set for every Invidious request and no local one.
    pub forward_signal: bool,
}

/// Tracks which client modules have had their first load.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LazyVideoLookups {
    local_loaded: bool,
    invidious_loaded: bool,
}

impl LazyVideoLookups {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_loaded(&self, lookup: VideoLookup) -> bool {
        match lookup {
            VideoLookup::LocalVideoChannels => self.local_loaded,
            VideoLookup::InvidiousVideoInformation => self.invidious_loaded,
        }
    }

    /// Plans one request and records the module as loaded, mirroring
    /// the cached dynamic import in the source.
    pub fn plan(&mut self, request: LookupRequest) -> LookupPlan {
        let needs_load = !self.is_loaded(request.lookup);
        match request.lookup {
            VideoLookup::LocalVideoChannels => self.local_loaded = true,
            VideoLookup::InvidiousVideoInformation => self.invidious_loaded = true,
        }
        LookupPlan {
            lookup: request.lookup,
            module_path: request.lookup.module_path(),
            export_name: request.lookup.export_name(),
            video_id: request.video_id,
            needs_load,
            forward_signal: request.lookup.accepts_signal(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_lookup_loads_local_module_once_without_signal() {
        let mut lookups = LazyVideoLookups::new();
        let first = lookups.plan(LookupRequest::local_video_channels("abc"));
        assert_eq!(first.module_path, "./local");
        assert_eq!(first.export_name, "getLocalVideoChannels");
        assert_eq!(first.video_id, "abc");
        assert!(first.needs_load);
        assert!(!first.forward_signal);

        let second = lookups.plan(LookupRequest::local_video_channels("def"));
        assert!(!second.needs_load);
        assert_eq!(second.video_id, "def");
        assert!(lookups.is_loaded(VideoLookup::LocalVideoChannels));
        // The two clients load independently.
        assert!(!lookups.is_loaded(VideoLookup::InvidiousVideoInformation));
    }

    #[test]
    fn invidious_lookup_forwards_signal_whether_supplied_or_not() {
        let mut lookups = LazyVideoLookups::new();
        let with_signal = lookups.plan(LookupRequest::invidious_video_information("abc", true));
        assert_eq!(with_signal.module_path, "./invidious");
        assert_eq!(with_signal.export_name, "invidiousGetVideoInformation");
        assert!(with_signal.needs_load);
        assert!(with_signal.forward_signal);

        // The source forwards `signal` even when it is undefined.
        let without_signal = lookups.plan(LookupRequest::invidious_video_information("abc", false));
        assert!(!without_signal.needs_load);
        assert!(without_signal.forward_signal);
    }

    #[test]
    fn only_invidious_accepts_a_signal() {
        assert!(!VideoLookup::LocalVideoChannels.accepts_signal());
        assert!(VideoLookup::InvidiousVideoInformation.accepts_signal());
        assert!(!LookupRequest::local_video_channels("x").has_signal);
        assert!(LookupRequest::invidious_video_information("x", true).has_signal);
    }
}
