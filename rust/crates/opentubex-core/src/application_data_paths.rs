//! Application data paths, ported from `src/main/applicationDataPaths.js`.
//!
//! The environment is a plain map the caller fills from the process
//! environment, and the Electron `app` object is two callbacks, so the
//! path decisions stay testable without either. Directories are created
//! for real, as `mkdirSync(..., { recursive: true })` does.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PORTABLE_DATA_DIRECTORY_NAME: &str = "OpenTubeX-data";
const WINDOWS_PORTABLE_MARKER_NAME: &str = "portable.marker";

/// Whether this is a portable build: `PORTABLE_EXECUTABLE_DIR` is set
/// and non-empty.
pub fn is_portable_build(environment: &BTreeMap<String, String>) -> bool {
    environment
        .get("PORTABLE_EXECUTABLE_DIR")
        .is_some_and(|dir| !dir.is_empty())
}

/// Marks a Windows archive build portable when a `portable.marker` file
/// sits beside the executable, so its data stays beside it too. Paths
/// are joined the Windows way regardless of the host, as `path.win32`
/// does in the original.
pub fn configure_portable_environment(
    environment: &mut BTreeMap<String, String>,
    platform: &str,
    executable_path: &str,
    file_exists: impl Fn(&str) -> bool,
) {
    if platform != "win32" || is_portable_build(environment) {
        return;
    }
    let executable_directory = win32_dirname(executable_path);
    let marker = format!("{executable_directory}\\{WINDOWS_PORTABLE_MARKER_NAME}");
    if file_exists(&marker) {
        environment.insert(
            "PORTABLE_EXECUTABLE_DIR".to_string(),
            executable_directory.to_string(),
        );
    }
}

fn win32_dirname(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        // Keep a root or drive root whole: "C:\app.exe" lives in "C:\".
        Some(0) => &trimmed[..1],
        Some(index) if index == 2 && trimmed.as_bytes()[1] == b':' => &trimmed[..3],
        Some(index) => &trimmed[..index],
        None => ".",
    }
}

/// Points the app's data paths at the development override when one is
/// set, else beside the executable for a portable build, creating the
/// directories. Otherwise the platform defaults stand.
pub fn configure_application_data_paths(
    environment: &BTreeMap<String, String>,
    set_path: &mut dyn FnMut(&str, &Path),
    set_app_logs_path: &mut dyn FnMut(&Path),
) -> std::io::Result<()> {
    let development_data_path = environment
        .get("OPENTUBEX_E2E_USER_DATA_DIR")
        .or_else(|| environment.get("OPENTUBEX_DEV_USER_DATA_DIR"));
    if let Some(path) = development_data_path.filter(|path| !path.is_empty()) {
        let path = Path::new(path);
        set_path("userData", path);
        set_path("sessionData", path);
        return Ok(());
    }

    if !is_portable_build(environment) {
        return Ok(());
    }
    let data_path: PathBuf =
        Path::new(&environment["PORTABLE_EXECUTABLE_DIR"]).join(PORTABLE_DATA_DIRECTORY_NAME);
    let crash_dumps_path = data_path.join("Crashpad");
    let logs_path = data_path.join("logs");
    for directory in [&data_path, &crash_dumps_path, &logs_path] {
        std::fs::create_dir_all(directory)?;
    }
    set_path("userData", &data_path);
    set_path("sessionData", &data_path);
    set_path("crashDumps", &crash_dumps_path);
    set_app_logs_path(&logs_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn record(environment: &BTreeMap<String, String>) -> BTreeMap<String, PathBuf> {
        let configured = std::cell::RefCell::new(BTreeMap::new());
        configure_application_data_paths(
            environment,
            &mut |name, path| {
                configured
                    .borrow_mut()
                    .insert(name.to_string(), path.to_path_buf());
            },
            &mut |path| {
                configured
                    .borrow_mut()
                    .insert("logs".to_string(), path.to_path_buf());
            },
        )
        .unwrap();
        configured.into_inner()
    }

    #[test]
    fn keeps_windows_portable_application_data_beside_the_executable() {
        let portable_directory =
            std::env::temp_dir().join(format!("opentubex-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&portable_directory);
        std::fs::create_dir_all(&portable_directory).unwrap();

        let configured = record(&environment(&[(
            "PORTABLE_EXECUTABLE_DIR",
            portable_directory.to_str().unwrap(),
        )]));
        let data_directory = portable_directory.join("OpenTubeX-data");
        assert_eq!(
            configured,
            BTreeMap::from([
                ("userData".to_string(), data_directory.clone()),
                ("sessionData".to_string(), data_directory.clone()),
                ("crashDumps".to_string(), data_directory.join("Crashpad")),
                ("logs".to_string(), data_directory.join("logs")),
            ])
        );
        for directory in [
            &data_directory,
            &data_directory.join("Crashpad"),
            &data_directory.join("logs"),
        ] {
            assert!(directory.is_dir(), "{directory:?}");
        }
        std::fs::remove_dir_all(&portable_directory).unwrap();
    }

    #[test]
    fn detects_marked_windows_archive_builds_before_configuring_paths() {
        let mut env = environment(&[]);
        let checked = std::cell::RefCell::new(Vec::new());
        configure_portable_environment(&mut env, "win32", "D:\\OpenTubeX\\OpenTubeX.exe", |path| {
            checked.borrow_mut().push(path.to_string());
            path == "D:\\OpenTubeX\\portable.marker"
        });
        assert_eq!(checked.into_inner(), ["D:\\OpenTubeX\\portable.marker"]);
        assert_eq!(env["PORTABLE_EXECUTABLE_DIR"], "D:\\OpenTubeX");

        // Unmarked, non-Windows, and already-portable builds are left alone.
        let mut env = environment(&[]);
        configure_portable_environment(&mut env, "win32", "D:\\OpenTubeX\\OpenTubeX.exe", |_| {
            false
        });
        configure_portable_environment(&mut env, "linux", "/opt/OpenTubeX", |_| true);
        assert!(env.is_empty());
        let mut env = environment(&[("PORTABLE_EXECUTABLE_DIR", "E:\\Elsewhere")]);
        configure_portable_environment(&mut env, "win32", "D:\\OpenTubeX\\OpenTubeX.exe", |_| {
            panic!("already portable")
        });
        assert_eq!(env["PORTABLE_EXECUTABLE_DIR"], "E:\\Elsewhere");
    }

    #[test]
    fn development_override_wins_and_defaults_stand_otherwise() {
        let configured = record(&environment(&[
            ("OPENTUBEX_E2E_USER_DATA_DIR", "/tmp/e2e"),
            ("OPENTUBEX_DEV_USER_DATA_DIR", "/tmp/dev"),
            ("PORTABLE_EXECUTABLE_DIR", "/tmp/portable"),
        ]));
        assert_eq!(
            configured,
            BTreeMap::from([
                ("userData".to_string(), PathBuf::from("/tmp/e2e")),
                ("sessionData".to_string(), PathBuf::from("/tmp/e2e")),
            ])
        );
        assert!(record(&environment(&[])).is_empty());
        assert!(record(&environment(&[("PORTABLE_EXECUTABLE_DIR", "")])).is_empty());
    }
}
