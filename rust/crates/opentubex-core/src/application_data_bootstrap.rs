//! Port of the pure decisions in `src/main/applicationDataBootstrap.js`.
//!
//! Caller boundary: importing this before modules that resolve
//! `app.getPath('userData')` during import, the portable-environment
//! and application-data-path configuration itself (see
//! `application_data_paths`), creating the crash-dumps directory,
//! `app.setPath`, and starting Electron's crash reporter stay with
//! the caller. This module holds the startup order and whether E2E
//! crash dumps are kept, and where.

use std::path::{Path, PathBuf};

/// The configuration calls in source order: the portable environment
/// first, then the application data paths that read it.
pub const STARTUP_ORDER: [&str; 2] = [
    "configurePortableEnvironment",
    "configureApplicationDataPaths",
];
/// Environment variable whose presence marks an E2E run.
pub const E2E_USER_DATA_DIR_ENV: &str = "OPENTUBEX_E2E_USER_DATA_DIR";
/// Environment variable naming where E2E crash dumps go.
pub const E2E_CRASH_DUMPS_DIR_ENV: &str = "OPENTUBEX_E2E_CRASH_DUMPS_DIR";
/// Directory under `userData` that holds crash dumps by default.
pub const CRASH_DUMPS_DIRECTORY_NAME: &str = "Crashpad";
/// The `app.setPath` name the crash-dumps directory is registered as.
pub const CRASH_DUMPS_PATH_NAME: &str = "crashDumps";

/// What the caller reads from the process environment and Electron.
#[derive(Clone, Copy, Debug)]
pub struct BootstrapEnv<'a> {
    /// `OPENTUBEX_E2E_USER_DATA_DIR`, `None` when unset.
    pub e2e_user_data_dir: Option<&'a str>,
    /// `OPENTUBEX_E2E_CRASH_DUMPS_DIR`, `None` when unset.
    pub e2e_crash_dumps_dir: Option<&'a str>,
    /// `app.getPath('userData')` after the startup configuration.
    pub user_data_path: &'a Path,
}

/// The crash-dump setup for an E2E run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashDumpSetup {
    /// Directory to create recursively, then register with
    /// `app.setPath` under [`CRASH_DUMPS_PATH_NAME`]; `setPath` throws
    /// for a directory that does not exist yet.
    pub path: PathBuf,
    /// Minidumps are kept for tracing a renderer crash and are never
    /// uploaded.
    pub upload_to_server: bool,
}

/// Whether crash dumps are kept, and where. Only an E2E run keeps
/// them, so a rare renderer crash on CI can be traced; the gate is
/// JavaScript truthiness, so an empty `OPENTUBEX_E2E_USER_DATA_DIR`
/// counts as no E2E run while `0` and `false` count as one. The
/// directory is the test's own when it sets one: the `??` fallback
/// keeps even an empty `OPENTUBEX_E2E_CRASH_DUMPS_DIR`, and only an
/// unset one falls back to `Crashpad` under `userData`.
pub fn crash_dump_setup(env: &BootstrapEnv) -> Option<CrashDumpSetup> {
    let e2e = env.e2e_user_data_dir.is_some_and(|dir| !dir.is_empty());
    if !e2e {
        return None;
    }
    let path = match env.e2e_crash_dumps_dir {
        Some(dir) => PathBuf::from(dir),
        None => env.user_data_path.join(CRASH_DUMPS_DIRECTORY_NAME),
    };
    Some(CrashDumpSetup {
        path,
        upload_to_server: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(user_data_dir: Option<&'a str>, crash_dir: Option<&'a str>) -> BootstrapEnv<'a> {
        BootstrapEnv {
            e2e_user_data_dir: user_data_dir,
            e2e_crash_dumps_dir: crash_dir,
            user_data_path: Path::new("/tmp/user-data"),
        }
    }

    #[test]
    fn no_e2e_run_keeps_no_crash_dumps() {
        assert_eq!(crash_dump_setup(&env(None, None)), None);
        assert_eq!(crash_dump_setup(&env(Some(""), None)), None);
        // A crash-dumps directory alone does not open the gate.
        assert_eq!(crash_dump_setup(&env(None, Some("/tmp/dumps"))), None);
    }

    #[test]
    fn e2e_defaults_to_crashpad_under_user_data() {
        for marker in ["/tmp/e2e", "0", "false"] {
            let setup = crash_dump_setup(&env(Some(marker), None)).unwrap();
            assert_eq!(setup.path, Path::new("/tmp/user-data/Crashpad"), "{marker}");
            assert!(!setup.upload_to_server);
        }
    }

    #[test]
    fn the_tests_own_directory_wins_even_when_empty() {
        let setup = crash_dump_setup(&env(Some("/tmp/e2e"), Some("/tmp/dumps"))).unwrap();
        assert_eq!(setup.path, Path::new("/tmp/dumps"));
        let empty = crash_dump_setup(&env(Some("/tmp/e2e"), Some(""))).unwrap();
        assert_eq!(empty.path, Path::new(""));
    }
}
