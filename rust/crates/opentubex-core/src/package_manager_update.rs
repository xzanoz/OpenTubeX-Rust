//! Port of `src/main/packageManagerUpdate.js`.
//!
//! Caller boundary: reading environment variables, files and directories
//! and running package-manager queries stay with the caller, which
//! reports their outcomes here. This module decides which package
//! manager installed the app and the command that updates it. Installs
//! not tied to a repository, such as a manually downloaded `.deb`,
//! return no update because the website download updates them.

/// The package manager that installed the app, and its update command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageManagerUpdate {
    pub package_manager: &'static str,
    pub command: String,
}

fn update(package_manager: &'static str, command: String) -> PackageManagerUpdate {
    PackageManagerUpdate {
        package_manager,
        command,
    }
}

/// What the environment alone decides, before any platform probing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvironmentUpdate {
    /// Neither Flatpak nor Snap; keep probing by platform.
    NotApplicable,
    /// A Snap installed from a file (revision starting with `x`), which
    /// no store refresh can update.
    NoUpdate,
    Update(PackageManagerUpdate),
}

/// Flatpak wins over Snap when both variables are set; empty values are
/// falsy in JS and count as unset.
pub fn environment_update(
    flatpak_id: Option<&str>,
    snap_name: Option<&str>,
    snap_revision: Option<&str>,
) -> EnvironmentUpdate {
    if let Some(id) = flatpak_id.filter(|id| !id.is_empty()) {
        return EnvironmentUpdate::Update(update("Flatpak", format!("flatpak update {id}")));
    }
    if let Some(name) = snap_name.filter(|name| !name.is_empty()) {
        if snap_revision.is_some_and(|revision| revision.starts_with('x')) {
            return EnvironmentUpdate::NoUpdate;
        }
        return EnvironmentUpdate::Update(update("Snap", format!("sudo snap refresh {name}")));
    }
    EnvironmentUpdate::NotApplicable
}

/// The `/nix/store/<hash-name>` prefix of the app path, if it is one.
pub fn nix_store_path(app_path: &str) -> Option<&str> {
    let rest = app_path.strip_prefix("/nix/store/")?;
    let segment = rest.split('/').next().unwrap_or("");
    (!segment.is_empty()).then(|| &app_path[.."/nix/store/".len() + segment.len()])
}

/// The profile element whose store paths include the app's, if any.
/// Declarative Nix installs have none and update through a rebuild.
pub fn nix_profile_name<'a>(elements: &[(&'a str, &[&str])], store_path: &str) -> Option<&'a str> {
    elements
        .iter()
        .find(|(_, paths)| paths.contains(&store_path))
        .map(|(name, _)| *name)
}

pub fn nix_update(profile_name: Option<&str>) -> Option<PackageManagerUpdate> {
    profile_name.map(|name| update("Nix", format!("nix profile upgrade {name}")))
}

/// Homebrew installs live in `/Applications` with a Caskroom entry;
/// prefixes and casks are tried in JS order. `exists` is the caller's
/// filesystem check.
pub fn homebrew_update(
    app_path: &str,
    mut exists: impl FnMut(&str) -> bool,
) -> Option<PackageManagerUpdate> {
    if !app_path.starts_with("/Applications/OpenTubeX.app/") {
        return None;
    }
    for prefix in ["/opt/homebrew", "/usr/local"] {
        for cask in ["opentubex", "opentubex@nightly"] {
            if exists(&format!("{prefix}/Caskroom/{cask}")) {
                return Some(update("Homebrew", format!("brew upgrade --cask {cask}")));
            }
        }
    }
    None
}

/// The Scoop app name in `<root>\apps\<name>\<version>\resources\app.asar`
/// (either separator, any case), preserving the name's own case.
pub fn scoop_app_name(app_path: &str) -> Option<&str> {
    let segments: Vec<&str> = app_path.split(['\\', '/']).collect();
    // The JS regex needs a separator before `apps` and a non-empty
    // version segment.
    if segments.len() < 6 {
        return None;
    }
    let tail = &segments[segments.len() - 5..];
    let (apps, name, version, resources, asar) = (tail[0], tail[1], tail[2], tail[3], tail[4]);
    if version.is_empty()
        || !apps.eq_ignore_ascii_case("apps")
        || !(name.eq_ignore_ascii_case("opentubex")
            || name.eq_ignore_ascii_case("opentubex-nightly"))
        || resources.is_empty()
        || !resources.eq_ignore_ascii_case("resources")
        || !asar.eq_ignore_ascii_case("app.asar")
    {
        return None;
    }
    Some(name)
}

/// Scoop installs from a manifest file or URL have no bucket to update
/// from; `has_bucket` is the caller's `install.json` check.
pub fn scoop_update(name: &str, has_bucket: bool) -> Option<PackageManagerUpdate> {
    has_bucket.then(|| update("Scoop", format!("scoop update {name}")))
}

fn repo_line_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(key)?;
    rest.trim_start().strip_prefix('=')
}

/// Whether one `.repo` file section points at an OpenTubeX repository
/// and is not disabled (`enabled=0`, where JS's regex also matches
/// `enabled=01`).
fn repo_section_matches(section: &str) -> bool {
    let mut has_repository = false;
    let mut disabled = false;
    for line in section.lines() {
        if let Some(value) = repo_line_value(line, "baseurl") {
            has_repository |= value.to_ascii_lowercase().contains("opentubex");
        }
        if let Some(value) = repo_line_value(line, "enabled") {
            disabled |= value.trim_start().starts_with('0');
        }
    }
    has_repository && !disabled
}

/// Whether any `.repo` file has an enabled OpenTubeX section. A disabled
/// section does not block another file's enabled one.
pub fn has_opentubex_repository(repo_files: &[&str]) -> bool {
    repo_files.iter().any(|contents| {
        let mut section_start = 0;
        let mut starts: Vec<usize> = vec![0];
        for (index, line) in contents.split_inclusive('\n').enumerate() {
            if index > 0 && line.trim_start().starts_with('[') {
                starts.push(section_start);
            }
            section_start += line.len();
        }
        starts.push(contents.len());
        starts
            .windows(2)
            .any(|window| repo_section_matches(&contents[window[0]..window[1]]))
    })
}

/// The APT update, when `dpkg-query -S` named a package whose
/// `apt-cache policy` mentions the OpenTubeX repository.
pub fn apt_update(dpkg_stdout: &str, apt_policy: &str) -> Option<PackageManagerUpdate> {
    let name = dpkg_stdout.split(':').next().unwrap_or("").trim();
    apt_policy.contains("opentubex.org").then(|| {
        update(
            "APT",
            format!("sudo apt update && sudo apt install --only-upgrade {name}"),
        )
    })
}

/// The RPM update: Zypper's repository directory wins over DNF's, and
/// with neither there is no repository update.
pub fn rpm_update(
    package_name: &str,
    has_zypp_repository: bool,
    has_yum_repository: bool,
) -> Option<PackageManagerUpdate> {
    let name = package_name.trim();
    if has_zypp_repository {
        Some(update("Zypper", format!("sudo zypper update {name}")))
    } else if has_yum_repository {
        Some(update("DNF", format!("sudo dnf upgrade {name}")))
    } else {
        None
    }
}

/// The pacman update. A package no configured repository provides is
/// foreign and updates through the first AUR helper on `PATH`, helpers
/// tried in JS order; without a helper there is no update.
pub fn pacman_update(
    foreign: bool,
    path_directories: &[&str],
    mut exists: impl FnMut(&str) -> bool,
) -> Option<PackageManagerUpdate> {
    if !foreign {
        return Some(update("pacman", "sudo pacman -Syu".to_string()));
    }
    for (helper, command) in [
        ("paru", "paru -Syu"),
        ("yay", "yay -Syu"),
        ("shelly", "shelly upgrade all"),
    ] {
        for directory in path_directories.iter().filter(|dir| !dir.is_empty()) {
            if exists(&format!("{}/{helper}", directory.trim_end_matches('/'))) {
                return Some(update("AUR", command.to_string()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_and_snap_come_from_the_environment() {
        assert_eq!(
            environment_update(Some("org.opentubex.app"), Some("opentubex"), Some("x1")),
            EnvironmentUpdate::Update(update(
                "Flatpak",
                "flatpak update org.opentubex.app".to_string()
            ))
        );
        assert_eq!(
            environment_update(Some(""), Some("opentubex"), Some("x1")),
            EnvironmentUpdate::NoUpdate
        );
        assert_eq!(
            environment_update(None, Some("opentubex"), Some("42")),
            EnvironmentUpdate::Update(update("Snap", "sudo snap refresh opentubex".to_string()))
        );
        assert_eq!(
            environment_update(None, Some("opentubex"), None),
            EnvironmentUpdate::Update(update("Snap", "sudo snap refresh opentubex".to_string()))
        );
        assert_eq!(
            environment_update(None, None, None),
            EnvironmentUpdate::NotApplicable
        );
    }

    #[test]
    fn nix_profile_installs_update_by_name() {
        assert_eq!(
            nix_store_path("/nix/store/abc-opentubex/share/app.asar"),
            Some("/nix/store/abc-opentubex")
        );
        assert_eq!(nix_store_path("/nix/store/"), None);
        assert_eq!(nix_store_path("/usr/share/app.asar"), None);
        let elements: [(&str, &[&str]); 2] = [
            ("hello", &["/nix/store/xyz-hello"]),
            ("opentubex", &["/nix/store/abc-opentubex"]),
        ];
        assert_eq!(
            nix_profile_name(&elements, "/nix/store/abc-opentubex"),
            Some("opentubex")
        );
        assert_eq!(nix_profile_name(&elements, "/nix/store/other"), None);
        assert_eq!(
            nix_update(Some("opentubex")).unwrap().command,
            "nix profile upgrade opentubex"
        );
        assert_eq!(nix_update(None), None);
    }

    #[test]
    fn homebrew_needs_the_applications_folder_and_a_cask() {
        let found = homebrew_update("/Applications/OpenTubeX.app/Contents/app.asar", |path| {
            path == "/usr/local/Caskroom/opentubex@nightly"
        })
        .unwrap();
        assert_eq!(found.command, "brew upgrade --cask opentubex@nightly");
        assert_eq!(
            homebrew_update("/Users/me/OpenTubeX.app/Contents/app.asar", |_| true),
            None
        );
        assert_eq!(
            homebrew_update("/Applications/OpenTubeX.app/Contents/app.asar", |_| false),
            None
        );
    }

    #[test]
    fn scoop_needs_a_bucket() {
        assert_eq!(
            scoop_app_name(r"C:\Users\me\scoop\apps\OpenTubeX-Nightly\current\resources\app.asar"),
            Some("OpenTubeX-Nightly")
        );
        assert_eq!(
            scoop_app_name("C:/scoop/apps/opentubex/1.0/resources/app.asar"),
            Some("opentubex")
        );
        assert_eq!(
            scoop_app_name(r"C:\scoop\apps\other\1.0\resources\app.asar"),
            None
        );
        assert_eq!(
            scoop_app_name(r"C:\scoop\apps\opentubex\resources\app.asar"),
            None
        );
        assert_eq!(
            scoop_update("opentubex", true).unwrap().command,
            "scoop update opentubex"
        );
        assert_eq!(scoop_update("opentubex", false), None);
    }

    #[test]
    fn repository_sections_must_be_enabled() {
        assert!(has_opentubex_repository(&[
            "[opentubex]\nbaseurl=https://rpm.opentubex.org/\nenabled=1\n"
        ]));
        assert!(!has_opentubex_repository(&[
            "[opentubex]\nbaseurl=https://rpm.opentubex.org/\nenabled = 0\n"
        ]));
        assert!(!has_opentubex_repository(&[
            "[other]\nbaseurl=https://example.org/\n"
        ]));
        // A disabled section in one file does not block another file.
        assert!(has_opentubex_repository(&[
            "[opentubex]\nbaseurl=https://rpm.opentubex.org/\nenabled=01\n",
            "[opentubex]\nbaseurl=https://rpm.opentubex.org/\n",
        ]));
        // Nor does a disabled neighbour section in the same file.
        assert!(has_opentubex_repository(&[
            "[a]\nbaseurl=https://rpm.opentubex.org/\nenabled=0\n[b]\nbaseurl=https://rpm.opentubex.org/\n"
        ]));
    }

    #[test]
    fn apt_rpm_and_pacman_updates() {
        assert_eq!(
            apt_update(
                "opentubex: /usr/lib/app.asar",
                "500 https://deb.opentubex.org stable"
            )
            .unwrap()
            .command,
            "sudo apt update && sudo apt install --only-upgrade opentubex"
        );
        assert_eq!(
            apt_update("opentubex: /x", "500 https://deb.debian.org"),
            None
        );
        assert_eq!(
            rpm_update(" opentubex\n", true, true)
                .unwrap()
                .package_manager,
            "Zypper"
        );
        assert_eq!(
            rpm_update("opentubex", false, true).unwrap().command,
            "sudo dnf upgrade opentubex"
        );
        assert_eq!(rpm_update("opentubex", false, false), None);
        assert_eq!(
            pacman_update(false, &[], |_| false).unwrap().command,
            "sudo pacman -Syu"
        );
        assert_eq!(
            pacman_update(true, &["/usr/bin", ""], |path| path == "/usr/bin/yay")
                .unwrap()
                .command,
            "yay -Syu"
        );
        assert_eq!(pacman_update(true, &["/usr/bin"], |_| false), None);
    }
}
