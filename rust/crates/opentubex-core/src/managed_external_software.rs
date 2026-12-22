//! Port of the pure planning in
//! `src/renderer/composables/useManagedExternalSoftware.js`:
//! which managed yt-dlp/FFmpeg binaries to download or update,
//! which settings flip to managed, download progress combining,
//! the outdated yt-dlp notice, and update-check candidates.
//!
//! Caller boundary: Vue lifecycle, the yt-dlp bridge calls,
//! network recovery, toasts/notifications, localStorage, store
//! dispatches, version comparison (`isOutdatedYtDlpVersion`), and
//! timers stay with the caller, which supplies availability,
//! settings, and results. The JavaScript unit test is
//! `tests/unit/managed-tools-offline.test.mjs`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    YtDlp,
    Ffmpeg,
    Ffprobe,
}

impl Binary {
    pub fn name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Ffprobe => "ffprobe",
        }
    }
    /// Binaries that download as one unit (FFprobe rides FFmpeg).
    pub fn download_unit(self) -> Self {
        match self {
            Self::Ffprobe => Self::Ffmpeg,
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Availability {
    pub yt_dlp: bool,
    pub ffmpeg: bool,
    pub ffprobe: bool,
}

impl Availability {
    pub fn available(self, binary: Binary) -> bool {
        match binary {
            Binary::YtDlp => self.yt_dlp,
            Binary::Ffmpeg => self.ffmpeg,
            Binary::Ffprobe => self.ffprobe,
        }
    }
    pub fn missing(self) -> Vec<Binary> {
        [Binary::YtDlp, Binary::Ffmpeg, Binary::Ffprobe]
            .into_iter()
            .filter(|binary| !self.available(*binary))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMode {
    Automatic,
    Ask,
    Other,
}

/// Inputs the caller reads from settings and the bridge.
#[derive(Clone, Copy, Debug)]
pub struct PlanInputs {
    pub is_capacitor: bool,
    pub update_mode: UpdateMode,
    pub yt_dlp_source_managed: bool,
    pub ffmpeg_source_managed: bool,
    /// Updates the user explicitly accepted; `None` on startup.
    pub requested: Option<Requested>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requested {
    pub yt_dlp: bool,
    pub ffmpeg: bool,
}

impl Requested {
    pub fn includes(self, binary: Binary) -> bool {
        match binary {
            Binary::YtDlp => self.yt_dlp,
            Binary::Ffmpeg => self.ffmpeg,
            Binary::Ffprobe => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Missing under the configured sources.
    pub missing: Vec<Binary>,
    /// Missing even under managed sources (what must download).
    pub missing_managed: Vec<Binary>,
    /// Download units to fetch, yt-dlp before FFmpeg.
    pub to_update: Vec<Binary>,
    /// Settings to flip to `managed` because the configured
    /// executable is missing.
    pub flip_yt_dlp_source: bool,
    pub flip_ffmpeg_source: bool,
}

/// Plan one initialization. `managed` is the availability under
/// managed sources, checked by the caller only when updates are
/// not automatic and something is missing; pass `None` when it
/// was not checked.
pub fn plan(inputs: PlanInputs, info: Availability, managed: Option<Availability>) -> Plan {
    let missing = info.missing();
    let automatic = inputs.update_mode == UpdateMode::Automatic;
    let missing_managed = match managed {
        Some(managed) if !automatic && !missing.is_empty() => missing
            .iter()
            .copied()
            .filter(|binary| !managed.available(*binary))
            .collect(),
        _ => missing.clone(),
    };
    let requested = |binary| inputs.requested.is_some_and(|r| r.includes(binary));
    let mut to_update = Vec::new();
    if missing_managed.contains(&Binary::YtDlp)
        || ((inputs.is_capacitor || inputs.yt_dlp_source_managed)
            && (automatic || requested(Binary::YtDlp)))
    {
        to_update.push(Binary::YtDlp);
    }
    if missing_managed.contains(&Binary::Ffmpeg)
        || missing_managed.contains(&Binary::Ffprobe)
        || (!inputs.is_capacitor
            && inputs.ffmpeg_source_managed
            && (automatic || requested(Binary::Ffmpeg)))
    {
        to_update.push(Binary::Ffmpeg);
    }
    Plan {
        flip_yt_dlp_source: missing.contains(&Binary::YtDlp) && !inputs.yt_dlp_source_managed,
        flip_ffmpeg_source: (missing.contains(&Binary::Ffmpeg)
            || missing.contains(&Binary::Ffprobe))
            && !inputs.ffmpeg_source_managed,
        missing,
        missing_managed,
        to_update,
    }
}

/// Whether startup should check for offered updates: ask mode,
/// nothing explicitly requested, and (after downloads) only for
/// binaries not already handled or offered elsewhere.
pub fn update_candidates(inputs: PlanInputs, skipped: &[Binary]) -> Vec<Binary> {
    let mut candidates = Vec::new();
    if (inputs.is_capacitor || inputs.yt_dlp_source_managed) && !skipped.contains(&Binary::YtDlp) {
        candidates.push(Binary::YtDlp);
    }
    if !inputs.is_capacitor
        && inputs.ffmpeg_source_managed
        && !skipped.contains(&Binary::Ffmpeg)
        && !skipped.contains(&Binary::Ffprobe)
    {
        candidates.push(Binary::Ffmpeg);
    }
    candidates
}

/// Combined download progress: each binary's percent only grows,
/// and the shown percentage is the mean, also only growing.
#[derive(Clone, Debug)]
pub struct Progress {
    per_binary: Vec<(Binary, f64)>,
    shown: f64,
}

impl Progress {
    pub fn new(binaries: &[Binary]) -> Self {
        Self {
            per_binary: binaries.iter().map(|binary| (*binary, 0.0)).collect(),
            shown: 0.0,
        }
    }
    /// Record one progress event; `None` when the event is not
    /// for a downloading binary or has no percent.
    pub fn record(
        &mut self,
        binary: Binary,
        percent: Option<f64>,
        in_progress: bool,
    ) -> Option<f64> {
        let percent = percent?;
        if !in_progress {
            return None;
        }
        let entry = self
            .per_binary
            .iter_mut()
            .find(|(candidate, _)| *candidate == binary)?;
        entry.1 = entry.1.max(percent);
        let mean = self.per_binary.iter().map(|(_, value)| value).sum::<f64>()
            / self.per_binary.len() as f64;
        self.shown = self.shown.max(mean);
        Some(self.shown)
    }
    pub fn shown(&self) -> f64 {
        self.shown
    }
}

/// The stored outdated-notice key: version, minimum, and source,
/// so each combination is reported once.
pub fn outdated_notice_key(version: &str, minimum: &str, managed: bool) -> String {
    format!(
        "{version} {minimum} {}",
        if managed { "managed" } else { "system" }
    )
}

/// Whether an earlier failure notification is over: every tool it
/// named updated successfully after it was created.
pub fn failure_cleared(tools: &[Binary], updated_at: &[(Binary, i64)], created_at: i64) -> bool {
    !tools.is_empty()
        && tools.iter().all(|tool| {
            updated_at
                .iter()
                .find(|(binary, _)| binary == tool)
                .is_some_and(|(_, at)| *at > created_at)
        })
}

/// Tools named in a failure notification's query value.
pub fn failure_tools_query(failures: &[Binary]) -> String {
    failures
        .iter()
        .map(|binary| binary.name())
        .collect::<Vec<_>>()
        .join(",")
}

/// Preview-event payload filter: only download units, deduped,
/// defaulting to yt-dlp.
pub fn preview_updates(detail: &[&str]) -> Vec<Binary> {
    let mut updates: Vec<Binary> = Vec::new();
    for name in detail {
        let binary = match *name {
            "yt-dlp" => Binary::YtDlp,
            "ffmpeg" => Binary::Ffmpeg,
            _ => continue,
        };
        if !updates.contains(&binary) {
            updates.push(binary);
        }
    }
    if updates.is_empty() {
        updates.push(Binary::YtDlp);
    }
    updates
}

/// `"yt-dlp and ffmpeg"` for toast templates.
pub fn join_tools(binaries: &[Binary]) -> String {
    binaries
        .iter()
        .map(|binary| binary.name())
        .collect::<Vec<_>>()
        .join(" and ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> PlanInputs {
        PlanInputs {
            is_capacitor: false,
            update_mode: UpdateMode::Ask,
            yt_dlp_source_managed: false,
            ffmpeg_source_managed: false,
            requested: None,
        }
    }
    const ALL: Availability = Availability {
        yt_dlp: true,
        ffmpeg: true,
        ffprobe: true,
    };

    #[test]
    fn missing_binaries_download_and_flip_settings() {
        let info = Availability {
            yt_dlp: false,
            ffmpeg: true,
            ffprobe: false,
        };
        let planned = plan(inputs(), info, Some(info));
        assert_eq!(planned.missing, vec![Binary::YtDlp, Binary::Ffprobe]);
        assert_eq!(planned.to_update, vec![Binary::YtDlp, Binary::Ffmpeg]);
        assert!(planned.flip_yt_dlp_source);
        assert!(planned.flip_ffmpeg_source);
    }

    #[test]
    fn managed_copy_covers_missing_system_binary() {
        let info = Availability {
            yt_dlp: false,
            ..ALL
        };
        let planned = plan(inputs(), info, Some(ALL));
        assert!(planned.missing_managed.is_empty());
        assert!(planned.to_update.is_empty());
        assert!(planned.flip_yt_dlp_source);
    }

    #[test]
    fn automatic_and_requested_updates() {
        let mut automatic = inputs();
        automatic.update_mode = UpdateMode::Automatic;
        automatic.yt_dlp_source_managed = true;
        automatic.ffmpeg_source_managed = true;
        assert_eq!(
            plan(automatic, ALL, None).to_update,
            vec![Binary::YtDlp, Binary::Ffmpeg]
        );
        // Capacitor updates yt-dlp only, even when FFmpeg is managed.
        automatic.is_capacitor = true;
        assert_eq!(plan(automatic, ALL, None).to_update, vec![Binary::YtDlp]);
        let mut requested = inputs();
        requested.yt_dlp_source_managed = true;
        requested.requested = Some(Requested {
            yt_dlp: true,
            ffmpeg: false,
        });
        assert_eq!(plan(requested, ALL, None).to_update, vec![Binary::YtDlp]);
        // Nothing managed and nothing missing: nothing to do.
        assert!(plan(inputs(), ALL, None).to_update.is_empty());
    }

    #[test]
    fn candidates_progress_and_notices() {
        let mut managed = inputs();
        managed.yt_dlp_source_managed = true;
        managed.ffmpeg_source_managed = true;
        assert_eq!(
            update_candidates(managed, &[Binary::YtDlp]),
            vec![Binary::Ffmpeg]
        );
        assert!(update_candidates(managed, &[Binary::Ffprobe]).contains(&Binary::YtDlp));
        let mut progress = Progress::new(&[Binary::YtDlp, Binary::Ffmpeg]);
        assert_eq!(progress.record(Binary::YtDlp, Some(50.0), true), Some(25.0));
        assert_eq!(progress.record(Binary::YtDlp, Some(10.0), true), Some(25.0));
        assert_eq!(progress.record(Binary::Ffprobe, Some(90.0), true), None);
        assert_eq!(progress.record(Binary::Ffmpeg, None, true), None);
        assert_eq!(
            progress.record(Binary::Ffmpeg, Some(100.0), true),
            Some(75.0)
        );
        assert_eq!(
            outdated_notice_key("2025.01.01", "2025.06.01", true),
            "2025.01.01 2025.06.01 managed"
        );
        assert!(failure_cleared(
            &[Binary::YtDlp],
            &[(Binary::YtDlp, 200)],
            100
        ));
        assert!(!failure_cleared(&[Binary::YtDlp], &[], 100));
        assert_eq!(
            failure_tools_query(&[Binary::YtDlp, Binary::Ffmpeg]),
            "yt-dlp,ffmpeg"
        );
        assert_eq!(
            preview_updates(&["ffmpeg", "ffmpeg", "bogus"]),
            vec![Binary::Ffmpeg]
        );
        assert_eq!(preview_updates(&[]), vec![Binary::YtDlp]);
        assert_eq!(
            join_tools(&[Binary::YtDlp, Binary::Ffmpeg]),
            "yt-dlp and ffmpeg"
        );
    }
}
