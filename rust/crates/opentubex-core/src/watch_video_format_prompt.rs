//! Pure rules from `src/renderer/components/WatchVideoFormatPrompt/WatchVideoFormatPrompt.vue`.
//! Caller owns Vue rendering, i18n text, icons and emitted events.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlaybackEngine {
    BuiltIn,
    YtDlp,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StreamType {
    Sabr,
    Dash,
    Hls,
    None,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Dash,
    Legacy,
    Audio,
}
pub const ENGINE_ORDER: [PlaybackEngine; 2] = [PlaybackEngine::YtDlp, PlaybackEngine::BuiltIn];
pub const PROMPT_GAP_PX: u32 = 16;
pub const PROMPT_MAX_INLINE_PX: u32 = 440;
/// Version is shown only when yt-dlp is selected, actually running, and known.
pub fn show_engine_version(
    selection: PlaybackEngine,
    running: PlaybackEngine,
    version: Option<&str>,
) -> bool {
    selection == PlaybackEngine::YtDlp && running == PlaybackEngine::YtDlp && version.is_some()
}
/// Fixed protocol labels; `None` falls back to the localized Progressive label in caller.
pub fn stream_type_label(t: StreamType) -> Option<&'static str> {
    match t {
        StreamType::Sabr => Some("SABR"),
        StreamType::Hls => Some("HLS"),
        StreamType::Dash => Some("DASH"),
        StreamType::None => None,
    }
}
pub fn show_engine_selector(offline: bool, can_change: bool, local_file: bool) -> bool {
    !offline && can_change && !local_file
}
pub fn show_stream_badge(
    local_file: bool,
    selection: PlaybackEngine,
    running: PlaybackEngine,
) -> bool {
    !local_file && selection == running
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OptionKind {
    Local(u64),
    Online,
    Format(Format),
}
/// Option list order: locals first; offline stops there; local playback adds
/// Online; otherwise Dash, Legacy, Audio follow.
pub fn option_kinds(local_ids: &[u64], offline: bool, local_file: bool) -> Vec<OptionKind> {
    let mut v: Vec<_> = local_ids.iter().map(|&id| OptionKind::Local(id)).collect();
    if offline {
        return v;
    }
    if local_file {
        v.push(OptionKind::Online);
    } else {
        v.extend([Format::Dash, Format::Legacy, Format::Audio].map(OptionKind::Format));
    }
    v
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectAction {
    UseLocal(u64),
    UseOnline,
    ChangeFormat(Format),
    CloseOnly,
}
/// Selecting the already-active local download only closes; the active
/// online format still emits change (supersedes a loading selection).
pub fn select_action(kind: OptionKind, active_local_id: Option<u64>) -> SelectAction {
    match kind {
        OptionKind::Local(id) if active_local_id == Some(id) => SelectAction::CloseOnly,
        OptionKind::Local(id) => SelectAction::UseLocal(id),
        OptionKind::Online => SelectAction::UseOnline,
        OptionKind::Format(f) => SelectAction::ChangeFormat(f),
    }
}
pub fn engine_change_emitted(value: PlaybackEngine, selection: PlaybackEngine) -> bool {
    value != selection
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels() {
        assert_eq!(stream_type_label(StreamType::Sabr), Some("SABR"));
        assert_eq!(stream_type_label(StreamType::None), None);
        assert!(show_engine_version(
            PlaybackEngine::YtDlp,
            PlaybackEngine::YtDlp,
            Some("1")
        ));
        assert!(!show_engine_version(
            PlaybackEngine::YtDlp,
            PlaybackEngine::BuiltIn,
            Some("1")
        ));
    }
    #[test]
    fn options() {
        assert_eq!(option_kinds(&[7], true, false), vec![OptionKind::Local(7)]);
        assert_eq!(option_kinds(&[7], false, true).len(), 2);
        assert_eq!(option_kinds(&[], false, false).len(), 3);
    }
    #[test]
    fn select() {
        assert_eq!(
            select_action(OptionKind::Local(7), Some(7)),
            SelectAction::CloseOnly
        );
        assert_eq!(
            select_action(OptionKind::Local(7), None),
            SelectAction::UseLocal(7)
        );
        assert!(!engine_change_emitted(
            PlaybackEngine::BuiltIn,
            PlaybackEngine::BuiltIn
        ));
    }
}
