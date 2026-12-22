//! Port of the pure decisions in
//! `src/renderer/components/Settings/Advanced/ExperimentalSettings.vue`.
//!
//! Caller boundary: rendering, the Electron bridge calls
//! (`getReplaceHttpCache`, `getDisableHardwareAcceleration`,
//! `confirmRestart`, and the two toggle calls), and translating the
//! labels stay with the caller; it feeds the fetched running states
//! and the restart confirmation in and performs the returned action.
//! There is no JavaScript unit test for this component; the tests
//! below follow the source branches.

/// Which experimental switch a toggle came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentalSwitch {
    ReplaceHttpCache,
    DisableHardwareAcceleration,
}

/// The section's state. The current values start `false` and the
/// running states `null` (`None` here) until the mount fetch lands;
/// cancelling the restart prompt restores the running states, `null`
/// included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExperimentalState {
    pub replace_http_cache_loading: bool,
    pub replace_http_cache: Option<bool>,
    pub replace_http_cache_running: Option<bool>,
    pub disable_hardware_acceleration_loading: bool,
    pub disable_hardware_acceleration: Option<bool>,
    pub disable_hardware_acceleration_running: Option<bool>,
    pub show_restart_prompt: bool,
}

impl Default for ExperimentalState {
    fn default() -> Self {
        Self {
            replace_http_cache_loading: true,
            replace_http_cache: Some(false),
            replace_http_cache_running: None,
            disable_hardware_acceleration_loading: true,
            disable_hardware_acceleration: Some(false),
            disable_hardware_acceleration_running: None,
            show_restart_prompt: false,
        }
    }
}

/// After mounting: on Electron the fetched pair becomes both the
/// current values and the running states; elsewhere the defaults
/// stand. Either way both switches stop loading, so on non-Electron
/// they are enabled with their default `false` values.
pub fn mounted(is_electron: bool, fetched: Option<(bool, bool)>) -> ExperimentalState {
    let mut state = ExperimentalState {
        replace_http_cache_loading: false,
        disable_hardware_acceleration_loading: false,
        ..ExperimentalState::default()
    };
    if is_electron {
        if let Some((replace_http_cache, disable_hardware_acceleration)) = fetched {
            state.replace_http_cache = Some(replace_http_cache);
            state.replace_http_cache_running = Some(replace_http_cache);
            state.disable_hardware_acceleration = Some(disable_hardware_acceleration);
            state.disable_hardware_acceleration_running = Some(disable_hardware_acceleration);
        }
    }
    state
}

/// Toggling a switch (resetting it toggles it to `false`) records the
/// new value and asks about restarting; nothing is saved yet.
pub fn toggled(
    mut state: ExperimentalState,
    switch: ExperimentalSwitch,
    value: bool,
) -> ExperimentalState {
    match switch {
        ExperimentalSwitch::ReplaceHttpCache => state.replace_http_cache = Some(value),
        ExperimentalSwitch::DisableHardwareAcceleration => {
            state.disable_hardware_acceleration = Some(value)
        }
    }
    state.show_restart_prompt = true;
    state
}

/// One switch row's wiring: the performance-impact key is the setting
/// name, and a switch counts as changed exactly while it is on, even
/// when the running state is also on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwitchRow {
    pub performance_impact_key: &'static str,
    pub disabled: bool,
    pub is_changed: bool,
}

pub fn switch_row(switch: ExperimentalSwitch, value: Option<bool>, loading: bool) -> SwitchRow {
    SwitchRow {
        performance_impact_key: match switch {
            ExperimentalSwitch::ReplaceHttpCache => "replaceHttpCache",
            ExperimentalSwitch::DisableHardwareAcceleration => "disableHardwareAcceleration",
        },
        disabled: loading,
        // The original binds the boolean value itself; a restored
        // `null` is falsy there.
        is_changed: value == Some(true),
    }
}

/// The restart prompt's answer: its option values, or `None` for the
/// prompt's `null` dismissal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartChoice {
    Restart,
    Cancel,
}

/// What answering the restart prompt does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartAction {
    /// Put both switches back to their running states.
    Revert,
    ToggleReplaceHttpCache,
    ToggleDisableHardwareAcceleration,
    /// Restarting with nothing changed, or not on Electron.
    Nothing,
}

/// Answering the prompt always hides it. Cancelling, dismissing, or
/// Electron refusing the restart (the running-downloads prompt)
/// reverts both switches. Otherwise the changed switch is toggled
/// on the Electron side; the original's `else if` means that when
/// both changed, only the HTTP cache toggle is sent.
pub fn restart_answered(
    mut state: ExperimentalState,
    choice: Option<RestartChoice>,
    is_electron: bool,
    restart_confirmed: bool,
) -> (ExperimentalState, RestartAction) {
    state.show_restart_prompt = false;
    if choice != Some(RestartChoice::Restart) || (is_electron && !restart_confirmed) {
        state.replace_http_cache = state.replace_http_cache_running;
        state.disable_hardware_acceleration = state.disable_hardware_acceleration_running;
        return (state, RestartAction::Revert);
    }
    if !is_electron {
        return (state, RestartAction::Nothing);
    }
    let action = if state.replace_http_cache != state.replace_http_cache_running {
        RestartAction::ToggleReplaceHttpCache
    } else if state.disable_hardware_acceleration != state.disable_hardware_acceleration_running {
        RestartAction::ToggleDisableHardwareAcceleration
    } else {
        RestartAction::Nothing
    };
    (state, action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounting_on_electron_adopts_the_running_states() {
        let state = mounted(true, Some((true, false)));
        assert_eq!(state.replace_http_cache, Some(true));
        assert_eq!(state.replace_http_cache_running, Some(true));
        assert_eq!(state.disable_hardware_acceleration, Some(false));
        assert_eq!(state.disable_hardware_acceleration_running, Some(false));
        assert!(!state.replace_http_cache_loading);
        assert!(!state.disable_hardware_acceleration_loading);
    }

    #[test]
    fn mounting_elsewhere_keeps_defaults_and_stops_loading() {
        let state = mounted(false, Some((true, true)));
        assert_eq!(state.replace_http_cache, Some(false));
        assert_eq!(state.replace_http_cache_running, None);
        assert_eq!(state.disable_hardware_acceleration, Some(false));
        assert!(!state.replace_http_cache_loading);
        assert!(!state.disable_hardware_acceleration_loading);
    }

    #[test]
    fn toggling_records_the_value_and_prompts() {
        let state = toggled(
            mounted(true, Some((false, false))),
            ExperimentalSwitch::DisableHardwareAcceleration,
            true,
        );
        assert_eq!(state.disable_hardware_acceleration, Some(true));
        assert_eq!(state.replace_http_cache, Some(false));
        assert!(state.show_restart_prompt);
        // Resetting is a toggle to false and prompts just the same.
        let state = toggled(
            state,
            ExperimentalSwitch::DisableHardwareAcceleration,
            false,
        );
        assert_eq!(state.disable_hardware_acceleration, Some(false));
        assert!(state.show_restart_prompt);
    }

    #[test]
    fn switch_rows_key_and_changed_follow_the_value() {
        let row = switch_row(ExperimentalSwitch::ReplaceHttpCache, Some(true), false);
        assert_eq!(row.performance_impact_key, "replaceHttpCache");
        assert!(row.is_changed);
        assert!(!row.disabled);
        let row = switch_row(ExperimentalSwitch::DisableHardwareAcceleration, None, true);
        assert_eq!(row.performance_impact_key, "disableHardwareAcceleration");
        assert!(!row.is_changed);
        assert!(row.disabled);
    }

    #[test]
    fn cancelling_or_dismissing_reverts_both_switches() {
        let state = toggled(
            mounted(true, Some((true, false))),
            ExperimentalSwitch::ReplaceHttpCache,
            false,
        );
        for choice in [Some(RestartChoice::Cancel), None] {
            let (state, action) = restart_answered(state, choice, true, true);
            assert_eq!(action, RestartAction::Revert);
            assert_eq!(state.replace_http_cache, Some(true));
            assert!(!state.show_restart_prompt);
        }
        // Before the mount fetch lands the running states are null,
        // and reverting restores that null.
        let state = toggled(
            ExperimentalState::default(),
            ExperimentalSwitch::ReplaceHttpCache,
            true,
        );
        let (state, _) = restart_answered(state, None, true, true);
        assert_eq!(state.replace_http_cache, None);
    }

    #[test]
    fn refusing_the_restart_reverts_on_electron_only() {
        let state = toggled(
            mounted(true, Some((false, false))),
            ExperimentalSwitch::ReplaceHttpCache,
            true,
        );
        let (reverted, action) = restart_answered(state, Some(RestartChoice::Restart), true, false);
        assert_eq!(action, RestartAction::Revert);
        assert_eq!(reverted.replace_http_cache, Some(false));
        // Off Electron there is no confirmation to refuse and no
        // toggle to send; the chosen value simply stands.
        let (kept, action) = restart_answered(state, Some(RestartChoice::Restart), false, false);
        assert_eq!(action, RestartAction::Nothing);
        assert_eq!(kept.replace_http_cache, Some(true));
    }

    #[test]
    fn restarting_toggles_the_changed_switch_cache_first() {
        let base = mounted(true, Some((false, false)));
        let state = toggled(base, ExperimentalSwitch::DisableHardwareAcceleration, true);
        let (_, action) = restart_answered(state, Some(RestartChoice::Restart), true, true);
        assert_eq!(action, RestartAction::ToggleDisableHardwareAcceleration);

        // Both changed: the else-if sends only the cache toggle.
        let state = toggled(state, ExperimentalSwitch::ReplaceHttpCache, true);
        let (_, action) = restart_answered(state, Some(RestartChoice::Restart), true, true);
        assert_eq!(action, RestartAction::ToggleReplaceHttpCache);

        // Toggled back to the running state: nothing to send.
        let state = toggled(base, ExperimentalSwitch::ReplaceHttpCache, true);
        let state = toggled(state, ExperimentalSwitch::ReplaceHttpCache, false);
        let (_, action) = restart_answered(state, Some(RestartChoice::Restart), true, true);
        assert_eq!(action, RestartAction::Nothing);
    }
}
