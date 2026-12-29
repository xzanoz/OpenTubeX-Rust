//! Port of `src/main/linuxDesktopEntry.js` (with `writeFileAtomic` inlined).
//! The unit tests below mirror `tests/unit/linux-desktop-entry.test.mjs`.
//!
//! Desktop environments show the icon of the desktop entry that matches a
//! window's app ID, and Wayland offers apps no other way to change it. An
//! entry in the user's data directory replaces the installed one with the
//! same name, so this keeps a copy of the installed entry there with the
//! selected icon. Only entries that start this executable, or a launcher
//! script that starts this app with it, are copied, which leaves AppImage,
//! Flatpak and development builds, and other installations, alone, and a
//! copy made by another existing app belongs to another installation. A
//! copy without the marker belongs to the user. Neither is ever touched.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAIN_GROUP: &str = "[Desktop Entry]";
/// Names the app, or for older copies the executable, whose copy it is,
/// since PATH can resolve Exec to another installation's program.
const MARKER_KEY: &str = "X-OpenTubeX-Icon-Override";

/// The app or executable that made the copy, or `None` for an entry it did
/// not make.
pub fn get_override_owner(entry: &str) -> Option<&str> {
    entry.lines().find_map(|line| {
        line.trim()
            .strip_prefix(MARKER_KEY)
            .and_then(|rest| rest.strip_prefix('='))
    })
}

/// The program the entry's Exec key starts.
pub fn get_desktop_entry_program(entry: &str) -> Option<String> {
    let mut group = "";
    for line in entry.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            group = trimmed;
        }
        if group != MAIN_GROUP {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("Exec") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(value) = rest.strip_prefix('=').map(str::trim) else {
            continue;
        };
        if !value.starts_with('"') {
            return value.split_whitespace().next().map(str::to_string);
        }
        // /^"((?:[^"\\]|\\.)*)"/ with the escapes then removed.
        let mut program = String::new();
        let mut chars = value[1..].chars();
        loop {
            match chars.next() {
                Some('"') => return Some(program),
                Some('\\') => program.push(chars.next()?),
                Some(c) => program.push(c),
                None => return None,
            }
        }
    }
    None
}

/// Copies a desktop entry with another icon. TryExec hides the copy once
/// the program it starts is uninstalled.
pub fn create_desktop_entry_override(
    entry: &str,
    icon_path: &str,
    program: &str,
    owner: &str,
) -> String {
    let entry = entry.replace("\r\n", "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut group = "";
    for line in entry.split('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            group = trimmed;
            lines.push(line.to_string());
            if group == MAIN_GROUP {
                lines.push(format!("{MARKER_KEY}={owner}"));
                lines.push(format!("Icon={icon_path}"));
                lines.push(format!("TryExec={program}"));
            }
            continue;
        }
        if group == MAIN_GROUP && is_icon_or_try_exec(trimmed) {
            continue;
        }
        lines.push(line.to_string());
    }
    lines.join("\n")
}

/// /^(Icon|TryExec)(\[[^\]]*\])?\s*=/
fn is_icon_or_try_exec(trimmed: &str) -> bool {
    for key in ["Icon", "TryExec"] {
        let Some(rest) = trimmed.strip_prefix(key) else {
            continue;
        };
        let rest = match rest.strip_prefix('[') {
            Some(localized) => match localized.find(']') {
                Some(end) => &localized[end + 1..],
                None => continue,
            },
            None => rest,
        };
        if rest.trim_start().starts_with('=') {
            return true;
        }
    }
    false
}

fn exists(file: &Path) -> bool {
    fs::metadata(file).is_ok()
}

fn resolve_program(program: &str, path_env: Option<&str>) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if program.contains('/') {
        vec![PathBuf::from(program)]
    } else {
        path_env
            .unwrap_or("")
            .split(':')
            .filter(|directory| !directory.is_empty())
            .map(|directory| Path::new(directory).join(program))
            .collect()
    };
    for candidate in candidates {
        if exists(&candidate) {
            return fs::canonicalize(candidate).ok();
        }
    }
    None
}

/// Whether the line has the word as a whole shell word, such as an argument.
fn contains_word(line: &str, word: &str) -> bool {
    for (index, _) in line.match_indices(word) {
        let before = line[..index].chars().next_back();
        let quote = match before {
            Some(c @ ('"' | '\'')) => Some(c),
            _ => None,
        };
        if let Some(before) = before {
            if quote.is_none() && !before.is_whitespace() && before != '=' {
                continue;
            }
        }
        // A quoted word ends with its closing quote; anything after it
        // would extend the word.
        let end = index + word.len();
        let after_quote = match quote {
            Some(quote) => {
                if !line[end..].starts_with(quote) {
                    continue;
                }
                end + quote.len_utf8()
            }
            None => end,
        };
        match line[after_quote..].chars().next() {
            None => return true,
            Some(c) if c.is_whitespace() || c == ';' => return true,
            _ => {}
        }
    }
    false
}

/// Whether the shell line runs Electron, such as `exec electron45 …`.
fn launches_electron(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut index = usize::from(words.first() == Some(&"exec"));
    while words.get(index).is_some_and(|word| {
        word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    }) {
        index += 1;
    }
    let Some(word) = words.get(index) else {
        return false;
    };
    let base = Path::new(word)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    // /^electron\d*$/
    base.strip_prefix("electron")
        .is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Distribution packages that use a shared Electron start the app with a
/// script, such as `exec electron45 /usr/lib/app/app.asar "$@"`.
fn is_launcher_script(file: &Path, app_path: &str) -> bool {
    const LIMIT: usize = 64 * 1024;
    let Ok(mut handle) = fs::File::open(file) else {
        return false;
    };
    // Read no more than a script's worth, since the file can be a program.
    let mut buffer = Vec::new();
    if Read::by_ref(&mut handle)
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut buffer)
        .is_err()
        || buffer.len() > LIMIT
        || !buffer.starts_with(b"#!")
    {
        return false;
    }
    let content = String::from_utf8_lossy(&buffer);
    content.lines().any(|line| {
        // Strip comments, which start at a # that starts a word.
        let uncommented = match line
            .match_indices('#')
            .find(|(index, _)| *index == 0 || line[..*index].ends_with(char::is_whitespace))
        {
            Some((index, _)) => &line[..index],
            None => line,
        };
        launches_electron(line) && contains_word(uncommented, app_path)
    })
}

/// Replaces a file so that a crash or power loss leaves either its old or
/// its new content.
fn write_file_atomic(file: &Path, data: &str) -> io::Result<()> {
    let temporary = PathBuf::from(format!("{}.tmp", file.display()));
    let result = (|| {
        {
            let mut handle = fs::File::create(&temporary)?;
            handle.write_all(data.as_bytes())?;
            // Otherwise the rename can reach the disk before the data, leaving
            // an empty or partial file after a power loss.
            handle.sync_all()?;
            // The handle closes at the end of this scope, before
            // the rename; an explicit `drop` is a clippy error on
            // wasm32, where `File` does not implement `Drop`.
        }
        fs::rename(&temporary, file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntryEnvironment {
    pub xdg_data_home: Option<String>,
    pub xdg_data_dirs: Option<String>,
    pub path: Option<String>,
    pub home: Option<String>,
}

pub struct LinuxDesktopEntry {
    desktop_name: String,
    executable_path: PathBuf,
    app_path: Option<String>,
    environment: DesktopEntryEnvironment,
    target: PathBuf,
    data_directories: Vec<String>,
}

struct OwnState {
    current: Option<String>,
    executable: PathBuf,
    identity: String,
}

impl LinuxDesktopEntry {
    pub fn new(
        desktop_name: &str,
        executable_path: impl Into<PathBuf>,
        app_path: Option<String>,
        environment: DesktopEntryEnvironment,
    ) -> Self {
        let data_home = environment
            .xdg_data_home
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                Path::new(environment.home.as_deref().unwrap_or(""))
                    .join(".local")
                    .join("share")
                    .to_string_lossy()
                    .into_owned()
            });
        let data_directories = environment
            .xdg_data_dirs
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string())
            .split(':')
            .filter(|directory| !directory.is_empty())
            .map(str::to_string)
            .collect();
        Self {
            target: Path::new(&data_home)
                .join("applications")
                .join(desktop_name),
            desktop_name: desktop_name.to_string(),
            executable_path: executable_path.into(),
            app_path,
            environment,
            data_directories,
        }
    }

    fn find_installed_entry(&self, executable: &Path) -> io::Result<Option<(String, String)>> {
        for directory in &self.data_directories {
            // Stop on other errors, which would otherwise remove the copy.
            let entry = match fs::read_to_string(
                Path::new(directory)
                    .join("applications")
                    .join(&self.desktop_name),
            ) {
                Ok(entry) => entry,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let program = get_desktop_entry_program(&entry);
            let resolved = program
                .as_deref()
                .and_then(|program| resolve_program(program, self.environment.path.as_deref()));
            let launches_app = resolved.as_deref().is_some_and(|resolved| {
                resolved == executable
                    || self
                        .app_path
                        .as_deref()
                        .is_some_and(|app_path| is_launcher_script(resolved, app_path))
            });
            // The first entry found is the one desktop environments use.
            return Ok(match program {
                Some(program) if launches_app => Some((entry, program)),
                _ => None,
            });
        }
        Ok(None)
    }

    /// `None` when the copy belongs to the user or another installation.
    fn get_own_state(&self) -> io::Result<Option<OwnState>> {
        let current = match fs::read_to_string(&self.target) {
            Ok(current) => Some(current),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        // A symlink to a missing file is the user's too.
        if current.is_none() && fs::symlink_metadata(&self.target).is_ok() {
            return Ok(None);
        }
        let owner = current.as_deref().and_then(get_override_owner);
        // Leave the user's own entry alone, such as one from a menu editor.
        if current.is_some() && owner.is_none() {
            return Ok(None);
        }
        let Ok(executable) = fs::canonicalize(&self.executable_path) else {
            return Ok(None);
        };
        // Apps that share an Electron, such as packages using the system's,
        // differ in their app path.
        let identity = self
            .app_path
            .clone()
            .unwrap_or_else(|| executable.to_string_lossy().into_owned());
        // Leave another installation's copy alone, such as the installed
        // app's while a development build runs. A copy whose executable is
        // gone is stale. Copies made before the app path was recorded name
        // the executable.
        if let Some(owner) = owner {
            if owner != identity && Path::new(owner) != executable && exists(Path::new(owner)) {
                return Ok(None);
            }
        }
        Ok(Some(OwnState {
            current,
            executable,
            identity,
        }))
    }

    /// Applies the icon to show, or `None` for the installed entry's.
    pub fn apply(&self, icon_path: Option<&str>) -> io::Result<()> {
        let Some(state) = self.get_own_state()? else {
            return Ok(());
        };
        let installed = match icon_path {
            Some(_) => self.find_installed_entry(&state.executable)?,
            None => None,
        };
        let (Some(icon_path), Some((entry, program))) = (icon_path, installed) else {
            if state.current.is_some() {
                match fs::remove_file(&self.target) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            return Ok(());
        };
        let override_entry =
            create_desktop_entry_override(&entry, icon_path, &program, &state.identity);
        if state.current.as_deref() != Some(override_entry.as_str()) {
            if let Some(parent) = self.target.parent() {
                fs::create_dir_all(parent)?;
            }
            write_file_atomic(&self.target, &override_entry)?;
        }
        Ok(())
    }

    /// Whether apply can change the icon app menus and taskbars show.
    pub fn is_available(&self) -> bool {
        let Ok(Some(state)) = self.get_own_state() else {
            return false;
        };
        matches!(self.find_installed_entry(&state.executable), Ok(Some(_)))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct Setup {
        root: PathBuf,
        executable: PathBuf,
        installed: PathBuf,
        target: PathBuf,
        desktop_entry: LinuxDesktopEntry,
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn environment(root: &Path) -> DesktopEntryEnvironment {
        DesktopEntryEnvironment {
            xdg_data_home: Some(root.join("home").to_string_lossy().into_owned()),
            xdg_data_dirs: Some(root.join("system").to_string_lossy().into_owned()),
            path: Some(root.join("bin").to_string_lossy().into_owned()),
            home: None,
        }
    }

    fn setup() -> Setup {
        let root = std::env::temp_dir().join(format!(
            "desktop-entry-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let executable = root.join("opt").join("App").join("app");
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, "").unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        symlink(&executable, root.join("bin").join("app")).unwrap();
        fs::create_dir_all(root.join("system").join("applications")).unwrap();
        let installed = root.join("system").join("applications").join("app.desktop");
        let target = root.join("home").join("applications").join("app.desktop");
        let desktop_entry =
            LinuxDesktopEntry::new("app.desktop", executable.clone(), None, environment(&root));
        Setup {
            root,
            executable,
            installed,
            target,
            desktop_entry,
        }
    }

    #[test]
    fn the_installed_desktop_entry_gets_the_app_icon_until_it_is_reset() {
        let s = setup();
        fs::write(
            &s.installed,
            [
                "[Desktop Entry]",
                "Name=App",
                "Exec=app %U",
                "Icon=app",
                "Icon[de]=app",
                "",
                "[Desktop Action new-window]",
                "Exec=app --new-window",
                "Icon=window-new",
            ]
            .join("\n"),
        )
        .unwrap();

        s.desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        let override_entry = fs::read_to_string(&s.target).unwrap();
        let mut groups = override_entry.split("[Desktop Action new-window]");
        let main: Vec<&str> = groups
            .next()
            .unwrap()
            .lines()
            .filter(|l| !l.is_empty())
            .collect();
        let action: Vec<&str> = groups
            .next()
            .unwrap()
            .lines()
            .filter(|l| !l.is_empty())
            .collect();
        let mut main_keys: Vec<&str> = main
            .iter()
            .filter(|line| {
                ["Exec", "Icon", "TryExec"].iter().any(|key| {
                    line.strip_prefix(key)
                        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
                })
            })
            .copied()
            .collect();
        main_keys.sort();
        assert_eq!(
            main_keys,
            ["Exec=app %U", "Icon=/data/app-icon-1.png", "TryExec=app"]
        );
        assert_eq!(action, ["Exec=app --new-window", "Icon=window-new"]);

        s.desktop_entry.apply(None).unwrap();
        assert_eq!(
            fs::read_to_string(&s.target).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn desktop_entries_of_the_user_and_of_other_programs_stay_as_they_are() {
        let s = setup();
        fs::write(
            &s.installed,
            "[Desktop Entry]\nExec=/usr/lib/electron/electron /usr/lib/app\nIcon=app\n",
        )
        .unwrap();
        s.desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        assert_eq!(
            fs::read_to_string(&s.target).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );

        fs::write(&s.installed, "[Desktop Entry]\nExec=app\nIcon=app\n").unwrap();
        fs::create_dir_all(s.target.parent().unwrap()).unwrap();
        let own = "[Desktop Entry]\nExec=app --profile work\nIcon=my-icon\n";
        fs::write(&s.target, own).unwrap();
        s.desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        assert_eq!(fs::read_to_string(&s.target).unwrap(), own);
        s.desktop_entry.apply(None).unwrap();
        assert_eq!(fs::read_to_string(&s.target).unwrap(), own);
    }

    #[test]
    fn another_build_leaves_the_installed_apps_desktop_entry_copy_alone() {
        let s = setup();
        fs::write(&s.installed, "[Desktop Entry]\nExec=app\nIcon=app\n").unwrap();
        s.desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        let override_entry = fs::read_to_string(&s.target).unwrap();

        let other_executable = s.root.join("dev").join("electron");
        fs::create_dir_all(other_executable.parent().unwrap()).unwrap();
        fs::write(&other_executable, "").unwrap();
        let other =
            LinuxDesktopEntry::new("app.desktop", other_executable, None, environment(&s.root));
        other.apply(None).unwrap();
        assert_eq!(fs::read_to_string(&s.target).unwrap(), override_entry);
        other.apply(Some("/data/app-icon-2.png")).unwrap();
        assert_eq!(fs::read_to_string(&s.target).unwrap(), override_entry);
    }

    #[test]
    fn a_launcher_script_that_starts_the_app_with_a_shared_electron_gets_the_app_icon() {
        let s = setup();
        let app_path = s.root.join("lib").join("app").join("app.asar");
        fs::create_dir_all(app_path.parent().unwrap()).unwrap();
        let launcher = s.root.join("bin").join("launcher");
        let app = app_path.to_string_lossy().into_owned();
        fs::write(
            &launcher,
            format!("#!/bin/sh\nexec electron {app} \"$@\"\n"),
        )
        .unwrap();
        fs::write(
            &s.installed,
            "[Desktop Entry]\nExec=launcher %U\nIcon=app\n",
        )
        .unwrap();

        let other_app = LinuxDesktopEntry::new(
            "app.desktop",
            s.executable.clone(),
            Some(
                s.root
                    .join("lib")
                    .join("other.asar")
                    .to_string_lossy()
                    .into_owned(),
            ),
            environment(&s.root),
        );
        assert!(!other_app.is_available());
        other_app.apply(Some("/data/app-icon-1.png")).unwrap();
        assert_eq!(
            fs::read_to_string(&s.target).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );

        let desktop_entry = LinuxDesktopEntry::new(
            "app.desktop",
            s.executable.clone(),
            Some(app.clone()),
            environment(&s.root),
        );
        // A launcher that only mentions the app, or starts a copy next to
        // it, starts another installation.
        for script in [
            format!("#!/bin/sh\n# Moved from {app}\nexec electron {app}.old \"$@\"\n"),
            format!("#!/bin/sh\nexec electron {app}.old \"$@\" # {app}\n"),
            format!("#!/bin/sh\necho {app}\nexec electron {app}.old \"$@\"\n"),
            format!("#!/bin/sh\nexec electron \"{app}\".old \"$@\"\n"),
        ] {
            fs::write(&launcher, script).unwrap();
            assert!(!desktop_entry.is_available());
        }
        fs::write(
            &launcher,
            format!("#!/bin/sh\nexec electron {app} \"$@\"\n"),
        )
        .unwrap();
        assert!(desktop_entry.is_available());
        fs::write(
            &launcher,
            format!("#!/bin/sh\nELECTRON_IS_DEV=0 /usr/bin/electron45 '{app}' \"$@\"\n"),
        )
        .unwrap();
        assert!(desktop_entry.is_available());
        desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        let override_entry = fs::read_to_string(&s.target).unwrap();
        assert!(override_entry
            .lines()
            .any(|line| line == "Icon=/data/app-icon-1.png"));
        assert!(override_entry
            .lines()
            .any(|line| line == "TryExec=launcher"));
        desktop_entry.apply(None).unwrap();
        assert_eq!(
            fs::read_to_string(&s.target).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn apps_that_share_an_electron_leave_each_others_desktop_entry_copies_alone() {
        let s = setup();
        let app_path = s.root.join("lib").join("app").join("app.asar");
        let other_app_path = s.root.join("lib").join("other").join("app.asar");
        fs::create_dir_all(app_path.parent().unwrap()).unwrap();
        fs::create_dir_all(other_app_path.parent().unwrap()).unwrap();
        fs::write(&app_path, "").unwrap();
        fs::write(&other_app_path, "").unwrap();
        fs::write(
            s.root.join("bin").join("launcher"),
            format!(
                "#!/bin/sh\nexec electron {} \"$@\"\n",
                app_path.to_string_lossy()
            ),
        )
        .unwrap();
        fs::write(
            &s.installed,
            "[Desktop Entry]\nExec=launcher %U\nIcon=app\n",
        )
        .unwrap();
        let desktop_entry = LinuxDesktopEntry::new(
            "app.desktop",
            s.executable.clone(),
            Some(app_path.to_string_lossy().into_owned()),
            environment(&s.root),
        );
        desktop_entry.apply(Some("/data/app-icon-1.png")).unwrap();
        let override_entry = fs::read_to_string(&s.target).unwrap();

        let other = LinuxDesktopEntry::new(
            "app.desktop",
            s.executable.clone(),
            Some(other_app_path.to_string_lossy().into_owned()),
            environment(&s.root),
        );
        assert!(!other.is_available());
        other.apply(None).unwrap();
        assert_eq!(fs::read_to_string(&s.target).unwrap(), override_entry);
    }
}
