//! Linux distribution detection, ported from
//! `src/main/linuxDistribution.js`.
//!
//! Caller boundary: running `lsb_release`, reading files and listing
//! `/etc` stay with the caller, which reports each failure as `None`
//! (the JS catches and moves on) and passes `FLATPAK_ID` presence as
//! `is_flatpak`. This module parses the outputs and decides the order
//! they are tried in. No JS unit test covers this module directly; the
//! tests below cover the branches of its source.

/// A distribution name and, when it adds anything, its release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxDistribution {
    pub platform: String,
    pub release: String,
}

const UNKNOWN_VALUES: [&str; 3] = ["", "n/a", "unknown"];

/// JavaScript `String.prototype.trim`: WhiteSpace plus line
/// terminators, which is wider than Rust's `char::is_whitespace`.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

fn clean_value(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let trimmed = js_trim(value);
    let unquoted = if (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
    {
        // JavaScript `slice(1, -1)` of a lone quote is empty.
        let chars: Vec<char> = trimmed.chars().collect();
        if chars.len() <= 2 {
            String::new()
        } else {
            chars[1..chars.len() - 1].iter().collect()
        }
    } else {
        trimmed.to_string()
    };

    let mut cleaned = String::new();
    let mut chars = unquoted.chars().peekable();
    let mut in_control_run = false;
    while let Some(c) = chars.next() {
        // `\\(["'\\$`])` unescapes only those characters.
        let c = if c == '\\' && matches!(chars.peek(), Some('"' | '\'' | '\\' | '$' | '`')) {
            chars.next().unwrap()
        } else {
            c
        };
        // Runs of Cc, Zl and Zp collapse to one space.
        if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
            if !in_control_run {
                cleaned.push(' ');
                in_control_run = true;
            }
        } else {
            cleaned.push(c);
            in_control_run = false;
        }
    }
    js_trim(&cleaned).to_string()
}

fn distribution(name: Option<&str>, version: Option<&str>) -> Option<LinuxDistribution> {
    let platform = clean_value(name);
    let mut release = clean_value(version);
    if UNKNOWN_VALUES.contains(&platform.to_lowercase().as_str()) {
        return None;
    }
    if UNKNOWN_VALUES.contains(&release.to_lowercase().as_str())
        || platform.to_lowercase().contains(&release.to_lowercase())
    {
        release = String::new();
    }
    Some(LinuxDistribution { platform, release })
}

/// Splits as the JS `/\r?\n/` does: a lone `\r` stays in the line.
fn js_lines(contents: &str) -> Vec<&str> {
    contents
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// The first present, non-empty raw value, as the JS `||` chain picks.
fn first_truthy<'a>(values: &[Option<&'a str>]) -> Option<&'a str> {
    values
        .iter()
        .copied()
        .flatten()
        .find(|value| !value.is_empty())
}

pub fn parse_lsb_release(output: &str) -> Option<LinuxDistribution> {
    let mut values: Vec<(String, &str)> = Vec::new();
    for line in js_lines(output) {
        let Some(separator) = line.find(':') else {
            continue;
        };
        let key = js_trim(&line[..separator]).to_lowercase();
        let value = &line[separator + 1..];
        match values.iter_mut().find(|(known, _)| *known == key) {
            Some((_, known_value)) => *known_value = value,
            None => values.push((key, value)),
        }
    }
    let get = |key: &str| {
        values
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| *value)
    };
    distribution(
        first_truthy(&[get("description"), get("distributor id")]),
        get("release"),
    )
}

pub fn parse_release_file(contents: &str) -> Option<LinuxDistribution> {
    let lines = js_lines(contents);
    let mut values: Vec<(&str, String)> = Vec::new();
    for line in &lines {
        let Some(separator) = line.find('=') else {
            continue;
        };
        let key = &line[..separator];
        let mut key_chars = key.chars();
        let valid_key = matches!(key_chars.next(), Some(c) if c.is_ascii_uppercase())
            && key_chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if !valid_key {
            continue;
        }
        let value = clean_value(Some(&line[separator + 1..]));
        match values.iter_mut().find(|(known, _)| *known == key) {
            Some((_, known_value)) => *known_value = value,
            None => values.push((key, value)),
        }
    }
    if values.is_empty() {
        return distribution(lines.first().copied(), Some(""));
    }
    let get = |key: &str| {
        values
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, value)| value.as_str())
    };
    distribution(
        first_truthy(&[
            get("PRETTY_NAME"),
            get("DISTRIB_DESCRIPTION"),
            get("NAME"),
            get("DISTRIB_ID"),
        ]),
        first_truthy(&[
            get("VERSION_ID"),
            get("DISTRIB_RELEASE"),
            get("VERSION"),
            get("BUILD_ID"),
        ]),
    )
}

/// The `*-release` files in `/etc` besides `os-release`, sorted, as
/// full paths. Sorting is by bytes; the JS sorts by UTF-16 code
/// units, which only differs for non-ASCII names.
pub fn release_file_paths(names: &[String]) -> Vec<String> {
    let mut names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| name.ends_with("-release") && *name != "os-release")
        .collect();
    names.sort_unstable();
    names.iter().map(|name| format!("/etc/{name}")).collect()
}

/// Tries the sources in the JS order: `lsb_release` first outside
/// Flatpak, then the release files (the host's first inside Flatpak),
/// then `lsb_release` last inside Flatpak. Each callback returns
/// `None` when its command or read fails.
pub fn linux_distribution_info(
    is_flatpak: bool,
    mut get_lsb_release: impl FnMut() -> Option<String>,
    mut list_etc_files: impl FnMut() -> Option<Vec<String>>,
    mut read_release_file: impl FnMut(&str) -> Option<String>,
) -> Option<LinuxDistribution> {
    let mut file_paths: Vec<String> = Vec::new();
    if is_flatpak {
        file_paths.push("/run/host/os-release".to_string());
    }
    file_paths.push("/etc/os-release".to_string());
    file_paths.push("/usr/lib/os-release".to_string());

    if !is_flatpak {
        if let Some(info) = get_lsb_release().and_then(|output| parse_lsb_release(&output)) {
            return Some(info);
        }
    }

    if let Some(names) = list_etc_files() {
        file_paths.extend(release_file_paths(&names));
    }

    let mut seen: Vec<String> = Vec::new();
    for file_path in file_paths {
        if seen.contains(&file_path) {
            continue;
        }
        seen.push(file_path.clone());
        if let Some(info) =
            read_release_file(&file_path).and_then(|contents| parse_release_file(&contents))
        {
            return Some(info);
        }
    }

    if is_flatpak {
        return get_lsb_release().and_then(|output| parse_lsb_release(&output));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(platform: &str, release: &str) -> Option<LinuxDistribution> {
        Some(LinuxDistribution {
            platform: platform.to_string(),
            release: release.to_string(),
        })
    }

    #[test]
    fn lsb_release_parsing() {
        let output = "Distributor ID:\tDebian\nDescription:\tDebian GNU/Linux 12 (bookworm)\nRelease:\t12\nCodename:\tbookworm\nno separator here\n";
        // The release is already in the description, so it is dropped.
        assert_eq!(
            parse_lsb_release(output),
            dist("Debian GNU/Linux 12 (bookworm)", "")
        );
        assert_eq!(
            parse_lsb_release("Distributor ID: Fedora\nRelease: 40\n"),
            dist("Fedora", "40")
        );
        // An empty description falls back, a blank one does not.
        assert_eq!(
            parse_lsb_release("Description:\nDistributor ID: Arch\n"),
            dist("Arch", "")
        );
        assert_eq!(
            parse_lsb_release("Description:   \nDistributor ID: Arch\n"),
            None
        );
        assert_eq!(parse_lsb_release("Description: n/a\n"), None);
        assert_eq!(parse_lsb_release("Description: Unknown\n"), None);
        assert_eq!(parse_lsb_release(""), None);
        // Later lines overwrite earlier ones.
        assert_eq!(
            parse_lsb_release("Description: First\nDescription: Second\nRelease: unknown\n"),
            dist("Second", "")
        );
    }

    #[test]
    fn release_file_parsing() {
        let os_release =
            "PRETTY_NAME=\"Debian GNU/Linux 12\"\nNAME=\"Debian GNU/Linux\"\nVERSION_ID=\"12\"\n";
        assert_eq!(
            parse_release_file(os_release),
            dist("Debian GNU/Linux 12", "")
        );
        assert_eq!(
            parse_release_file("NAME=Fedora Linux\nVERSION=\"40 (Workstation)\"\n"),
            dist("Fedora Linux", "40 (Workstation)")
        );
        // Empty values fall through the chain.
        assert_eq!(
            parse_release_file("PRETTY_NAME=\nDISTRIB_ID=Ubuntu\nDISTRIB_RELEASE=24.04\n"),
            dist("Ubuntu", "24.04")
        );
        // Lowercase keys are not assignments; a bare first line is the name.
        assert_eq!(
            parse_release_file("name=ignored\n"),
            dist("name=ignored", "")
        );
        assert_eq!(
            parse_release_file("Some Distro 1.0\n"),
            dist("Some Distro 1.0", "")
        );
        assert_eq!(parse_release_file(""), None);
        assert_eq!(parse_release_file("NAME=unknown\n"), None);
    }

    #[test]
    fn clean_value_unquotes_unescapes_and_collapses_controls() {
        assert_eq!(
            parse_release_file("NAME='A\\$B \\\"C\\\"'\nVERSION_ID=1\n"),
            dist("A$B \"C\"", "1")
        );
        assert_eq!(
            parse_release_file("NAME=\"A\u{1}\u{2}B\u{2028}C\"\n"),
            dist("A B C", "")
        );
        // A backslash before other characters stays.
        assert_eq!(parse_release_file("NAME=A\\nB\n"), dist("A\\nB", ""));
    }

    #[test]
    fn release_paths_are_sorted_and_skip_os_release() {
        let names = vec![
            "os-release".to_string(),
            "lsb-release".to_string(),
            "passwd".to_string(),
            "arch-release".to_string(),
        ];
        assert_eq!(
            release_file_paths(&names),
            vec!["/etc/arch-release", "/etc/lsb-release"]
        );
    }

    #[test]
    fn source_order_outside_flatpak() {
        // lsb_release wins and no file is read.
        let info = linux_distribution_info(
            false,
            || Some("Description: From Lsb\n".to_string()),
            || panic!("etc must not be listed"),
            |_| panic!("no file must be read"),
        );
        assert_eq!(info, dist("From Lsb", ""));

        // Failing lsb_release falls to the files, deduped, in order.
        let mut read = Vec::new();
        let info = linux_distribution_info(
            false,
            || None,
            || Some(vec!["os-release".to_string(), "custom-release".to_string()]),
            |path| {
                read.push(path.to_string());
                match path {
                    "/etc/custom-release" => Some("NAME=Custom\n".to_string()),
                    _ => None,
                }
            },
        );
        assert_eq!(info, dist("Custom", ""));
        assert_eq!(
            read,
            vec![
                "/etc/os-release",
                "/usr/lib/os-release",
                "/etc/custom-release"
            ]
        );

        // Listing failure is ignored; nothing found is None.
        let info = linux_distribution_info(false, || None, || None, |_| None);
        assert_eq!(info, None);
    }

    #[test]
    fn source_order_inside_flatpak() {
        // The host file is tried first; lsb_release only at the end.
        let mut read = Vec::new();
        let info = linux_distribution_info(
            true,
            || Some("Description: From Lsb\n".to_string()),
            || None,
            |path| {
                read.push(path.to_string());
                None
            },
        );
        assert_eq!(info, dist("From Lsb", ""));
        assert_eq!(
            read,
            vec![
                "/run/host/os-release",
                "/etc/os-release",
                "/usr/lib/os-release"
            ]
        );
    }
}
