//! Port of `src/renderer/components/WatchCast/WatchCast.vue`
//! (pure logic).
//!
//! Caller boundary: rendering, translating label keys, the protocol
//! controllers (Google Cast, FCast, DLNA) and their device lists,
//! slider drafts, and sending receiver commands stay with the
//! caller. There is no JS unit test for this component; the tests
//! below follow the source branches.

pub const CAST_ICON_NAME: &str = "cast";
pub const CAST_LABEL_KEY: &str = "Video.Player.Cast";
pub const DROPDOWN_POSITION_X: &str = "right";
pub const DROPDOWN_CLASS: &str = "castMenu";
pub const THEME: &str = "base-no-default";

pub const EMITS: [&str; 4] = ["dlna-change", "casting-change", "playback-state", "ended"];

/// A cast protocol, in the source's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Google,
    Fcast,
    Dlna,
}

impl Protocol {
    pub const ALL: [Protocol; 3] = [Protocol::Google, Protocol::Fcast, Protocol::Dlna];

    pub fn id(self) -> &'static str {
        match self {
            Protocol::Google => "google",
            Protocol::Fcast => "fcast",
            Protocol::Dlna => "dlna",
        }
    }

    /// Protocol brand names are the same in every locale.
    pub fn name(self) -> &'static str {
        match self {
            Protocol::Google => "Google Cast",
            Protocol::Fcast => "FCast",
            Protocol::Dlna => "DLNA",
        }
    }
}

/// The enabled protocols, in source order.
pub fn protocols(google_enabled: bool, fcast_enabled: bool, dlna_enabled: bool) -> Vec<Protocol> {
    let mut enabled = Vec::new();
    if google_enabled {
        enabled.push(Protocol::Google);
    }
    if fcast_enabled {
        enabled.push(Protocol::Fcast);
    }
    if dlna_enabled {
        enabled.push(Protocol::Dlna);
    }
    enabled
}

/// Remote activity per protocol. Google Cast and FCast report busy
/// and casting; DLNA reports only active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemoteState {
    pub google_busy: bool,
    pub fcast_busy: bool,
    pub google_casting: bool,
    pub fcast_casting: bool,
    pub dlna_active: bool,
}

impl RemoteState {
    pub fn protocol_active(&self, protocol: Protocol) -> bool {
        match protocol {
            Protocol::Google => self.google_busy || self.google_casting,
            Protocol::Fcast => self.fcast_busy || self.fcast_casting,
            Protocol::Dlna => self.dlna_active,
        }
    }

    /// A starting, casting or stopping protocol keeps the others
    /// unavailable.
    pub fn protocol_disabled(&self, protocol: Protocol) -> bool {
        Protocol::ALL
            .iter()
            .any(|other| *other != protocol && self.protocol_active(*other))
    }

    /// The first enabled protocol that is active.
    pub fn active_protocol(&self, enabled: &[Protocol]) -> Option<Protocol> {
        enabled
            .iter()
            .copied()
            .find(|protocol| self.protocol_active(*protocol))
    }

    /// Google Cast and FCast both hand playback to the receiver, so
    /// Watch sees them as one remote session.
    pub fn remote_casting(&self) -> bool {
        self.google_casting || self.fcast_casting
    }
}

/// Casting is any controller holding a cast ID, enabled or not.
pub fn casting(controller_cast_ids: &[bool]) -> bool {
    controller_cast_ids.iter().any(|has_id| *has_id)
}

/// The cast button is disabled when every enabled protocol is
/// disabled; with none enabled, `every` on an empty list is true.
pub fn button_disabled(enabled: &[Protocol], state: &RemoteState) -> bool {
    enabled
        .iter()
        .all(|protocol| state.protocol_disabled(*protocol))
}

/// The protocol whose menu title the button shows: the active one,
/// else the only enabled one, else none (the generic Cast title).
pub fn menu_title_protocol(enabled: &[Protocol], state: &RemoteState) -> Option<Protocol> {
    state.active_protocol(enabled).or_else(|| {
        if enabled.len() == 1 {
            Some(enabled[0])
        } else {
            None
        }
    })
}

/// The button's protocol class, by enabled priority.
pub fn control_class(google_enabled: bool, dlna_enabled: bool) -> &'static str {
    if google_enabled {
        "chromecastControl"
    } else if dlna_enabled {
        "dlnaCastControl"
    } else {
        "fcastControl"
    }
}

/// Protocols a refresh asks for devices: enabled and not disabled.
pub fn refresh_targets(enabled: &[Protocol], state: &RemoteState) -> Vec<Protocol> {
    enabled
        .iter()
        .copied()
        .filter(|protocol| !state.protocol_disabled(*protocol))
        .collect()
}

/// What choosing a device or receiver command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooseAction {
    /// A busy receiver ignores commands; its controls stay open.
    IgnoreBusy,
    /// Run the choice and hide the dropdown: choosing a device or
    /// stopping closes it.
    RunAndClose,
    /// Run the choice and keep the remote controls open.
    RunAndStayOpen,
}

pub fn choose_action(has_remote_session: bool, remote_busy: bool, value: &str) -> ChooseAction {
    if has_remote_session && remote_busy {
        ChooseAction::IgnoreBusy
    } else if !has_remote_session || value == "stop" {
        ChooseAction::RunAndClose
    } else {
        ChooseAction::RunAndStayOpen
    }
}

/// One device option from a protocol controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceOption<'a> {
    pub option_type: Option<&'a str>,
    pub label: &'a str,
    pub value: Option<&'a str>,
    pub disabled: bool,
}

/// One row of the shared device list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceRow<'a> {
    pub protocol: Protocol,
    pub label: &'a str,
    pub value: Option<&'a str>,
    pub disabled: bool,
}

/// Every protocol's devices share one list; dividers and the refresh
/// option are dropped, and a protocol without devices shows its
/// status row (no value) instead.
pub fn device_rows<'a>(
    protocol: Protocol,
    options: &[DeviceOption<'a>],
    state: &RemoteState,
) -> Vec<DeviceRow<'a>> {
    options
        .iter()
        .filter(|option| option.option_type != Some("divider") && option.value != Some("refresh"))
        .map(|option| DeviceRow {
            protocol,
            label: option.label,
            value: option.value,
            disabled: option.disabled || state.protocol_disabled(protocol),
        })
        .collect()
}

/// A status row (no value) is shown disabled with an info icon;
/// device rows get the cast icon.
pub fn device_row_icon(value: Option<&str>) -> &'static str {
    if value.is_none() {
        "circle-info"
    } else {
        "cast"
    }
}

pub fn device_row_disabled(row_disabled: bool, value: Option<&str>) -> bool {
    row_disabled || value.is_none()
}

/// The protocol caption and description show only with several
/// protocols enabled.
pub fn show_protocol_caption(enabled_count: usize) -> bool {
    enabled_count > 1
}

/// The hidden protocol-name element ID a device button describes by.
pub fn protocol_name_id(id: &str, protocol: Protocol) -> String {
    format!("{id}-{}", protocol.id())
}

/// The seek slider shows for non-live playback with a duration.
pub fn show_seek(is_live: bool, duration: f64) -> bool {
    !is_live && duration > 0.0
}

/// The slider value: the draft while dragging, else the status.
pub fn slider_value(draft: Option<f64>, status_value: f64) -> f64 {
    draft.unwrap_or(status_value)
}

/// Volume as a whole percent, `Math.round(volume * 100)`.
pub fn volume_percent(volume: f64) -> f64 {
    (volume * 100.0 + 0.5).floor()
}

pub fn play_label_key(paused: bool) -> &'static str {
    if paused {
        "Video.Player.Scroll Mini Player.Play"
    } else {
        "Video.Player.Scroll Mini Player.Pause"
    }
}

pub fn play_action(paused: bool) -> &'static str {
    if paused {
        "play"
    } else {
        "pause"
    }
}

pub fn play_icon_name(paused: bool) -> &'static str {
    if paused {
        "play"
    } else {
        "pause"
    }
}

pub fn mute_label_key(muted: bool) -> &'static str {
    if muted {
        "Video.Player.SponsorBlock.MuteToastUnmute"
    } else {
        "Video.Player.SponsorBlock.MuteActionType"
    }
}

pub fn mute_icon_name(muted: bool) -> &'static str {
    if muted {
        "volume-xmark"
    } else {
        "volume-high"
    }
}

/// A caption button is pressed: index 0 is subtitles off (no active
/// tracks); other indexes match the active track IDs.
pub fn caption_pressed(index: usize, active_track_ids: &[usize]) -> bool {
    if index == 0 {
        active_track_ids.is_empty()
    } else {
        active_track_ids.contains(&index)
    }
}

/// The caption choice value sent to the controller.
pub fn caption_choice(index: usize) -> String {
    format!("caption-{index}")
}

/// Whether a slider draft is sent now, or kept until a pending
/// receiver command finishes. A value already sending is not resent.
pub fn should_send_draft(
    has_control: bool,
    draft: Option<f64>,
    control_busy: bool,
    sending: Option<f64>,
) -> bool {
    match draft {
        Some(value) => has_control && !control_busy && sending != Some(value),
        None => false,
    }
}

/// After a draft command finishes: its sending marker clears only if
/// no newer value replaced it, and the draft clears only if it still
/// holds the sent value.
pub fn draft_after_send(
    sent: f64,
    sending: Option<f64>,
    draft: Option<f64>,
) -> (Option<f64>, Option<f64>) {
    let sending = if sending == Some(sent) { None } else { sending };
    let draft = if draft == Some(sent) { None } else { draft };
    (sending, draft)
}

/// One mobile action option, mapped from a controller option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobileOption<'a> {
    Separator,
    Action {
        label: &'a str,
        icon_name: Option<&'a str>,
        checked: bool,
        enabled: bool,
        value: Option<&'a str>,
    },
}

/// A controller option as a mobile action: dividers become
/// separators, the active option gets a check icon.
pub fn mobile_option<'a>(
    option_type: Option<&str>,
    label: &'a str,
    icon_name: Option<&'a str>,
    active: bool,
    disabled: bool,
    value: Option<&'a str>,
) -> MobileOption<'a> {
    if option_type == Some("divider") {
        MobileOption::Separator
    } else {
        MobileOption::Action {
            label,
            icon_name: if active { Some("check") } else { icon_name },
            checked: active,
            enabled: !disabled && value.is_some(),
            value,
        }
    }
}

/// How the mobile actions are listed: one protocol directly (the
/// active one, or the only enabled one), several as submenus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobileActions {
    Direct(Protocol),
    Submenus,
}

pub fn mobile_actions(enabled: &[Protocol], state: &RemoteState) -> MobileActions {
    if let Some(active) = state.active_protocol(enabled) {
        MobileActions::Direct(active)
    } else if enabled.len() == 1 {
        MobileActions::Direct(enabled[0])
    } else {
        MobileActions::Submenus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocols_in_source_order() {
        assert_eq!(protocols(true, true, true), Protocol::ALL);
        assert_eq!(protocols(false, true, false), [Protocol::Fcast]);
        assert!(protocols(false, false, false).is_empty());
        assert_eq!(Protocol::Google.name(), "Google Cast");
        assert_eq!(Protocol::Fcast.name(), "FCast");
        assert_eq!(Protocol::Dlna.name(), "DLNA");
    }

    #[test]
    fn active_protocol_disables_the_others() {
        let state = RemoteState {
            google_casting: true,
            ..RemoteState::default()
        };
        assert!(state.protocol_active(Protocol::Google));
        assert!(!state.protocol_disabled(Protocol::Google));
        assert!(state.protocol_disabled(Protocol::Fcast));
        assert!(state.protocol_disabled(Protocol::Dlna));
        assert!(state.remote_casting());
        let dlna = RemoteState {
            dlna_active: true,
            ..RemoteState::default()
        };
        assert!(dlna.protocol_disabled(Protocol::Google));
        assert!(!dlna.remote_casting());
        let idle = RemoteState::default();
        assert!(!idle.protocol_disabled(Protocol::Google));
    }

    #[test]
    fn button_and_menu_title() {
        let idle = RemoteState::default();
        // No protocols: every() on [] disables the button.
        assert!(button_disabled(&[], &idle));
        assert!(!button_disabled(&[Protocol::Google], &idle));
        let busy = RemoteState {
            fcast_busy: true,
            ..RemoteState::default()
        };
        assert!(button_disabled(&[Protocol::Google], &busy));
        assert_eq!(
            menu_title_protocol(&[Protocol::Google, Protocol::Dlna], &idle),
            None
        );
        assert_eq!(
            menu_title_protocol(&[Protocol::Dlna], &idle),
            Some(Protocol::Dlna)
        );
        assert_eq!(
            menu_title_protocol(&[Protocol::Google, Protocol::Fcast], &busy),
            Some(Protocol::Fcast)
        );
        assert_eq!(control_class(true, true), "chromecastControl");
        assert_eq!(control_class(false, true), "dlnaCastControl");
        assert_eq!(control_class(false, false), "fcastControl");
        assert!(casting(&[false, true, false]));
        assert!(!casting(&[false, false]));
    }

    #[test]
    fn refresh_and_choose() {
        let busy = RemoteState {
            google_busy: true,
            ..RemoteState::default()
        };
        assert_eq!(refresh_targets(&Protocol::ALL, &busy), [Protocol::Google]);
        assert_eq!(choose_action(true, true, "play"), ChooseAction::IgnoreBusy);
        assert_eq!(
            choose_action(false, false, "device1"),
            ChooseAction::RunAndClose
        );
        assert_eq!(
            choose_action(true, false, "stop"),
            ChooseAction::RunAndClose
        );
        assert_eq!(
            choose_action(true, false, "play"),
            ChooseAction::RunAndStayOpen
        );
    }

    #[test]
    fn device_rows_filter_and_disable() {
        let options = [
            DeviceOption {
                option_type: None,
                label: "Living room",
                value: Some("d1"),
                disabled: false,
            },
            DeviceOption {
                option_type: Some("divider"),
                label: "",
                value: None,
                disabled: false,
            },
            DeviceOption {
                option_type: None,
                label: "Refresh",
                value: Some("refresh"),
                disabled: false,
            },
            DeviceOption {
                option_type: None,
                label: "No devices",
                value: None,
                disabled: false,
            },
        ];
        let rows = device_rows(Protocol::Google, &options, &RemoteState::default());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label, "Living room");
        assert!(!rows[0].disabled);
        assert_eq!(device_row_icon(rows[0].value), "cast");
        assert_eq!(device_row_icon(rows[1].value), "circle-info");
        assert!(device_row_disabled(rows[1].disabled, rows[1].value));
        let other_active = RemoteState {
            dlna_active: true,
            ..RemoteState::default()
        };
        let rows = device_rows(Protocol::Google, &options, &other_active);
        assert!(rows[0].disabled);
        assert!(show_protocol_caption(2));
        assert!(!show_protocol_caption(1));
        assert_eq!(protocol_name_id("v1", Protocol::Dlna), "v1-dlna");
    }

    #[test]
    fn remote_controls() {
        assert!(show_seek(false, 120.0));
        assert!(!show_seek(true, 120.0));
        assert!(!show_seek(false, 0.0));
        assert_eq!(slider_value(Some(30.0), 10.0), 30.0);
        assert_eq!(slider_value(None, 10.0), 10.0);
        assert_eq!(volume_percent(0.5), 50.0);
        assert_eq!(volume_percent(0.125), 13.0);
        assert_eq!(volume_percent(0.0), 0.0);
        assert_eq!(play_action(true), "play");
        assert_eq!(play_action(false), "pause");
        assert_eq!(mute_icon_name(true), "volume-xmark");
        assert!(caption_pressed(0, &[]));
        assert!(!caption_pressed(0, &[1]));
        assert!(caption_pressed(2, &[1, 2]));
        assert!(!caption_pressed(3, &[1, 2]));
        assert_eq!(caption_choice(0), "caption-0");
    }

    #[test]
    fn drafts_and_mobile_actions() {
        assert!(should_send_draft(true, Some(30.0), false, None));
        assert!(!should_send_draft(true, Some(30.0), true, None));
        assert!(!should_send_draft(true, Some(30.0), false, Some(30.0)));
        assert!(!should_send_draft(false, Some(30.0), false, None));
        assert!(!should_send_draft(true, None, false, None));
        assert_eq!(draft_after_send(30.0, Some(30.0), Some(30.0)), (None, None));
        // A newer drag value keeps its marker and draft.
        assert_eq!(
            draft_after_send(30.0, Some(45.0), Some(45.0)),
            (Some(45.0), Some(45.0))
        );
        assert_eq!(
            mobile_option(Some("divider"), "", None, false, false, None),
            MobileOption::Separator
        );
        assert_eq!(
            mobile_option(None, "TV", Some("cast"), true, false, Some("d1")),
            MobileOption::Action {
                label: "TV",
                icon_name: Some("check"),
                checked: true,
                enabled: true,
                value: Some("d1"),
            }
        );
        let idle = RemoteState::default();
        assert_eq!(
            mobile_actions(&[Protocol::Dlna], &idle),
            MobileActions::Direct(Protocol::Dlna)
        );
        assert_eq!(
            mobile_actions(&[Protocol::Google, Protocol::Dlna], &idle),
            MobileActions::Submenus
        );
        let active = RemoteState {
            dlna_active: true,
            ..RemoteState::default()
        };
        assert_eq!(
            mobile_actions(&[Protocol::Google, Protocol::Dlna], &active),
            MobileActions::Direct(Protocol::Dlna)
        );
    }
}
