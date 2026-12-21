//! Port of `src/main/kwinScripts.js`.
//! The unit tests below mirror `tests/unit/kwin-scripts.test.mjs`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Identifies this app's windows in KWin. Inside Flatpak, the sandbox's PID
/// namespace hides the host PID that KWin reports, so match the Flatpak app ID
/// instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KwinWindowOwner {
    Process(i64),
    Flatpak(String),
}

/// `flatpak_id` is the `FLATPAK_ID` environment variable; an empty value is
/// falsy in JavaScript and falls back to the process ID.
pub fn get_kwin_window_owner(flatpak_id: Option<&str>, process_id: i64) -> KwinWindowOwner {
    match flatpak_id {
        Some(id) if !id.is_empty() => KwinWindowOwner::Flatpak(id.to_string()),
        _ => KwinWindowOwner::Process(process_id),
    }
}

/// Plugin name for an owner's script. Inside Flatpak it stays the same across
/// launches, so a launch unloads a script that a crashed one left behind.
pub fn get_kwin_script_plugin_name(prefix: &str, owner: &KwinWindowOwner) -> String {
    match owner {
        KwinWindowOwner::Flatpak(id) => format!("{prefix}-{id}"),
        KwinWindowOwner::Process(pid) => format!("{prefix}-{pid}"),
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// KWin script source of a function that tells whether a KWin window belongs
/// to the owner. Inside Flatpak, a window without an app ID, such as
/// Chromium's Picture-in-Picture window, matches by sharing the PID of a
/// window that has the Flatpak app ID.
pub fn create_kwin_window_owner_check(owner: &KwinWindowOwner) -> String {
    match owner {
        KwinWindowOwner::Process(pid) => format!("window => window.pid === {pid}"),
        KwinWindowOwner::Flatpak(id) => format!(
            "window => workspace.stackingOrder.some(other => other.pid === window.pid && other.desktopFileName === {})",
            json_string(id)
        ),
    }
}

/// Whether KWin's D-Bus window info belongs to the owner.
pub fn is_kwin_window_owned_by(pid: i64, desktop_file: &str, owner: &KwinWindowOwner) -> bool {
    match owner {
        KwinWindowOwner::Process(process_id) => pid == *process_id,
        KwinWindowOwner::Flatpak(id) => desktop_file == id,
    }
}

/// Directory for script files that KWin, outside the sandbox, can read.
/// Flatpak shares `$XDG_RUNTIME_DIR/app/$FLATPAK_ID` with the host at the
/// same path. `tmp_dir` stands in for `os.tmpdir()`.
pub fn get_kwin_script_base_directory(
    flatpak_id: Option<&str>,
    runtime_directory: Option<&str>,
    tmp_dir: &Path,
) -> PathBuf {
    match (flatpak_id, runtime_directory) {
        (Some(id), Some(runtime)) if !id.is_empty() && !runtime.is_empty() => {
            Path::new(runtime).join("app").join(id)
        }
        _ => tmp_dir.to_path_buf(),
    }
}

/// A private directory holding one KWin script file.
#[derive(Debug)]
pub struct KwinScriptFile {
    pub path: PathBuf,
    directory: PathBuf,
}

impl KwinScriptFile {
    pub fn write(&self, source: &str) -> io::Result<()> {
        fs::write(&self.path, source)
    }

    /// Removing twice, as cleanup after a failed close does, is harmless.
    pub fn remove(&self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

/// Creates a private directory for a KWin script file, like Node's
/// `mkdtemp(join(base, 'opentubex-kwin-'))`.
pub fn create_kwin_script_file(
    file_name: &str,
    flatpak_id: Option<&str>,
    runtime_directory: Option<&str>,
    tmp_dir: &Path,
) -> io::Result<KwinScriptFile> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let base = get_kwin_script_base_directory(flatpak_id, runtime_directory, tmp_dir);
    loop {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let directory = base.join(format!("opentubex-kwin-{}-{unique}", std::process::id()));
        match fs::create_dir(&directory) {
            Ok(()) => {
                return Ok(KwinScriptFile {
                    path: directory.join(file_name),
                    directory,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLATPAK_ID: &str = "org.opentubex.OpenTubeX";

    #[test]
    fn matches_kwin_dbus_window_info_to_the_owner() {
        let native_owner = get_kwin_window_owner(None, 1234);
        let flatpak_owner = get_kwin_window_owner(Some(FLATPAK_ID), 2);
        assert!(is_kwin_window_owned_by(1234, "opentubex", &native_owner));
        assert!(!is_kwin_window_owned_by(99, "opentubex", &native_owner));
        // KWin reports the host PID, never the sandbox's
        assert!(is_kwin_window_owned_by(9001, FLATPAK_ID, &flatpak_owner));
        assert!(!is_kwin_window_owned_by(2, "opentubex", &flatpak_owner));
        assert_eq!(
            get_kwin_script_plugin_name("opentubex", &flatpak_owner),
            "opentubex-org.opentubex.OpenTubeX"
        );
        assert_eq!(
            get_kwin_script_plugin_name("opentubex", &native_owner),
            "opentubex-1234"
        );
    }

    #[test]
    fn the_kwin_window_check_matches_windows_of_the_owner() {
        // The generated script, evaluated by hand over the JS test's windows:
        // main (9001, app ID), picture-in-picture (9001, no ID), other (7),
        // and the sandbox PID (2) match [true, true, false, false] in
        // Flatpak and [false, false, true, false] outside it.
        assert_eq!(
            create_kwin_window_owner_check(&get_kwin_window_owner(Some(FLATPAK_ID), 2)),
            "window => workspace.stackingOrder.some(other => other.pid === window.pid && other.desktopFileName === \"org.opentubex.OpenTubeX\")"
        );
        assert_eq!(
            create_kwin_window_owner_check(&get_kwin_window_owner(None, 7)),
            "window => window.pid === 7"
        );
    }

    #[test]
    fn writes_rewrites_and_removes_a_script_file_in_its_own_directory() {
        let runtime = std::env::temp_dir().join(format!(
            "opentubex-runtime-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let shared = runtime.join("app").join(FLATPAK_ID);
        fs::create_dir_all(&shared).unwrap();

        let file = create_kwin_script_file(
            "test.js",
            Some(FLATPAK_ID),
            Some(runtime.to_str().unwrap()),
            Path::new("/tmp"),
        )
        .unwrap();
        assert_eq!(file.path.file_name().unwrap(), "test.js");
        assert_eq!(file.path.parent().unwrap().parent().unwrap(), shared);
        file.write("first").unwrap();
        file.write("second").unwrap();
        assert_eq!(fs::read_to_string(&file.path).unwrap(), "second");

        file.remove();
        assert_eq!(fs::read_dir(&shared).unwrap().count(), 0);
        // Removing twice, as cleanup after a failed close does, is harmless
        file.remove();
        fs::remove_dir_all(&runtime).unwrap();
    }
}
