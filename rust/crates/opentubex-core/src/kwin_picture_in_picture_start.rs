//! The startup and shutdown sequence of
//! `startKwinPictureInPictureBounds` in
//! `src/main/kwinPictureInPictureBounds.js`. Building the KWin script
//! and judging its ID are already ported in
//! `kwin_picture_in_picture_bounds`; that module names neither
//! `startKwinPictureInPictureBounds` nor the script file, the plugin
//! prefix, or the cleanup order, so this sequence was not yet
//! ported.
//!
//! Caller boundary: the D-Bus session, the script file, and the
//! bounds store stay with the caller, which performs each step in
//! order and feeds results back. Unlike the KDE window-state backend
//! there is no reconnect and no retry here: any failure cleans up
//! what exists and the start resolves to no backend. The tests below
//! follow the branches of the source; the script cases of
//! `tests/unit/picture-in-picture-bounds.test.mjs` belong to the
//! script module.

/// The KWin service the script is loaded through (also in
/// `kwin_picture_in_picture_bounds`).
pub const KWIN_SERVICE: &str = "org.kde.KWin";
/// The scripting object path and interface.
pub const KWIN_SCRIPTING_PATH: &str = "/Scripting";
pub const KWIN_SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
/// Where the script reports bounds back, and under what interface.
pub const REPORT_PATH: &str = "/io/github/OpenTubeX/KWinPictureInPicture";
pub const REPORT_INTERFACE: &str = "io.github.OpenTubeX.KWinPictureInPicture";

/// The plugin-name prefix the owner suffix is appended to.
pub const PLUGIN_NAME_PREFIX: &str = "opentubex-picture-in-picture";
/// The script file the generated KWin script is written to.
pub const SCRIPT_FILE_NAME: &str = "picture-in-picture.js";

/// The bus connection: a two-second timeout and no reconnect, unlike
/// the window-state backend's reconnecting bus. Bus errors are
/// swallowed by an empty error listener either way.
pub const BUS_TIMEOUT_MS: u64 = 2_000;
pub const BUS_RECONNECTS: bool = false;

/// The exported report method: four doubles in, nothing back, and
/// each report is saved to the bounds store as the window's bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportMethod {
    pub name: &'static str,
    pub signature: &'static str,
    pub argument_names: [&'static str; 4],
    pub return_signature: &'static str,
}

pub const REPORT_METHOD: ReportMethod = ReportMethod {
    name: "ReportBounds",
    signature: "dddd",
    argument_names: ["x", "y", "width", "height"],
    return_signature: "",
};

/// The bounds one report carries, saved as-is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReportedBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The `loadScript` call: the script path and plugin name as two
/// strings, answered with the script ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadScriptCall {
    pub destination: &'static str,
    pub path: &'static str,
    pub interface: &'static str,
    pub member: &'static str,
    pub signature: &'static str,
}

pub const LOAD_SCRIPT_CALL: LoadScriptCall = LoadScriptCall {
    destination: KWIN_SERVICE,
    path: KWIN_SCRIPTING_PATH,
    interface: KWIN_SCRIPTING_INTERFACE,
    member: "loadScript",
    signature: "ss",
};

/// The error a rejected script ID raises, which the failure cleanup
/// then turns into no backend.
pub const SCRIPT_REJECTED_ERROR: &str = "KWin rejected the Picture-in-Picture script";
/// The error when the bus has no unique name to report back to.
pub const NO_BUS_NAME_ERROR: &str = "D-Bus connection has no unique name";

/// The startup steps in source order. The report interface is
/// exported before the script file is created, the script is written
/// with the saved bounds loaded from the store, any previous script
/// of the same plugin name is unloaded (its failure swallowed)
/// before the new one loads, and the scripting manager is started
/// last so the script runs even when its ID collides with another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartStep {
    ConnectBus,
    GetScriptingInterface,
    RequireBusName,
    ExportReportInterface,
    CreateScriptFile,
    WriteScriptWithSavedBounds,
    UnloadPreviousScript,
    LoadScript,
    RequireAcceptedScriptId,
    StartScripting,
}

pub const START_STEPS: [StartStep; 10] = [
    StartStep::ConnectBus,
    StartStep::GetScriptingInterface,
    StartStep::RequireBusName,
    StartStep::ExportReportInterface,
    StartStep::CreateScriptFile,
    StartStep::WriteScriptWithSavedBounds,
    StartStep::UnloadPreviousScript,
    StartStep::LoadScript,
    StartStep::RequireAcceptedScriptId,
    StartStep::StartScripting,
];

/// A script ID is accepted only as a non-negative integer, as in
/// `kwin_picture_in_picture_bounds`; anything else raises
/// [`SCRIPT_REJECTED_ERROR`].
pub fn script_id_accepted(script_id: f64) -> bool {
    script_id.is_finite() && script_id.fract() == 0.0 && script_id >= 0.0
}

/// The cleanup steps, shared by the failure path and the returned
/// close function, in source order: unload the script, remove the
/// script file, close the bus. Every step's failure is swallowed, so
/// cleanup always runs to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupStep {
    UnloadScript,
    RemoveScriptFile,
    CloseBus,
}

pub const CLEANUP_STEPS: [CleanupStep; 3] = [
    CleanupStep::UnloadScript,
    CleanupStep::RemoveScriptFile,
    CleanupStep::CloseBus,
];

/// Which cleanup steps run for what exists so far. The scripting
/// interface, script file, and bus are each optional-chained in the
/// source, so a failure before any of them skips only its step. The
/// close function of a successful start has all three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CleanupPlan {
    pub unload_script: bool,
    pub remove_script_file: bool,
    pub close_bus: bool,
}

pub fn cleanup_plan(has_scripting: bool, has_script_file: bool, has_bus: bool) -> CleanupPlan {
    CleanupPlan {
        unload_script: has_scripting,
        remove_script_file: has_script_file,
        close_bus: has_bus,
    }
}

/// What a failed start resolves to: no backend, whatever the error.
/// There is no timeout retry here, unlike the window-state backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartOutcome {
    Backend,
    NoBackend,
}

pub fn start_outcome(succeeded: bool) -> StartOutcome {
    if succeeded {
        StartOutcome::Backend
    } else {
        StartOutcome::NoBackend
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bus_does_not_reconnect() {
        assert_eq!((BUS_TIMEOUT_MS, BUS_RECONNECTS), (2_000, false));
        assert_eq!(PLUGIN_NAME_PREFIX, "opentubex-picture-in-picture");
        assert_eq!(SCRIPT_FILE_NAME, "picture-in-picture.js");
    }

    #[test]
    fn bounds_are_reported_as_four_doubles() {
        assert_eq!(REPORT_METHOD.name, "ReportBounds");
        assert_eq!(REPORT_METHOD.signature, "dddd");
        assert_eq!(REPORT_METHOD.argument_names, ["x", "y", "width", "height"]);
        assert_eq!(REPORT_METHOD.return_signature, "");
        assert_eq!(REPORT_PATH, "/io/github/OpenTubeX/KWinPictureInPicture");
    }

    #[test]
    fn startup_exports_before_writing_and_unloads_before_loading() {
        let position = |step: StartStep| START_STEPS.iter().position(|s| *s == step).unwrap();
        assert!(position(StartStep::RequireBusName) < position(StartStep::ExportReportInterface));
        assert!(position(StartStep::ExportReportInterface) < position(StartStep::CreateScriptFile));
        assert!(
            position(StartStep::WriteScriptWithSavedBounds)
                < position(StartStep::UnloadPreviousScript)
        );
        assert!(position(StartStep::UnloadPreviousScript) < position(StartStep::LoadScript));
        assert!(position(StartStep::LoadScript) < position(StartStep::StartScripting));
        assert_eq!(LOAD_SCRIPT_CALL.signature, "ss");
        assert_eq!(LOAD_SCRIPT_CALL.member, "loadScript");
    }

    #[test]
    fn only_a_non_negative_integer_script_id_is_accepted() {
        assert!(script_id_accepted(0.0));
        assert!(script_id_accepted(3.0));
        assert!(!script_id_accepted(-1.0));
        assert!(!script_id_accepted(1.5));
        assert!(!script_id_accepted(f64::NAN));
        assert_eq!(
            SCRIPT_REJECTED_ERROR,
            "KWin rejected the Picture-in-Picture script"
        );
    }

    #[test]
    fn cleanup_skips_only_what_never_existed() {
        assert_eq!(
            cleanup_plan(true, true, true),
            CleanupPlan {
                unload_script: true,
                remove_script_file: true,
                close_bus: true,
            }
        );
        // A failure connecting the bus leaves nothing to clean.
        assert_eq!(
            cleanup_plan(false, false, false),
            CleanupPlan {
                unload_script: false,
                remove_script_file: false,
                close_bus: false,
            }
        );
        // A failure writing the script still unloads and closes.
        let plan = cleanup_plan(true, true, true);
        assert!(plan.unload_script && plan.remove_script_file && plan.close_bus);
        assert_eq!(
            CLEANUP_STEPS,
            [
                CleanupStep::UnloadScript,
                CleanupStep::RemoveScriptFile,
                CleanupStep::CloseBus,
            ]
        );
    }

    #[test]
    fn any_failure_resolves_to_no_backend() {
        assert_eq!(start_outcome(true), StartOutcome::Backend);
        assert_eq!(start_outcome(false), StartOutcome::NoBackend);
        assert_eq!(NO_BUS_NAME_ERROR, "D-Bus connection has no unique name");
    }
}
