//! Port of `src/renderer/helpers/releaseNotePlatforms.js`.
//! Tests mirror the filtering cases of `tests/unit/release-note-platforms.test.mjs`
//! (the changelog case belongs to `releaseUpdates.js`).

/// Platforms a release note can be limited to, with the names shown in its label.
pub const RELEASE_NOTE_PLATFORMS: [(&str, &str); 7] = [
    ("android", "Android"),
    ("ios", "iOS"),
    ("tvos", "Apple TV"),
    ("linux", "Linux"),
    ("macos", "macOS"),
    ("windows", "Windows"),
    ("web", "Web"),
];

// The Apple TV app shares little of the other apps' interface, so notes reach
// it only when they name it.
const APPLE_TV: &str = "tvos";

/// The platforms of release notes that name none.
pub const DEFAULT_RELEASE_NOTE_PLATFORMS: [&str; 6] =
    ["android", "ios", "linux", "macos", "windows", "web"];

const DESKTOP_PLATFORMS: [&str; 3] = ["linux", "macos", "windows"];
const DESKTOP_LABEL: &str = "Desktop";
// Marks notes for every platform including Apple TV, as unlabeled notes skip it.
const EVERY_PLATFORM_LABEL: &str = "Also on Apple TV";

/// Formats the label of a release note for some platforms. All three desktop
/// platforms share one "Desktop" label, and notes for the default platforms get
/// none.
pub fn format_platform_label(platforms: &[&str]) -> String {
    if DEFAULT_RELEASE_NOTE_PLATFORMS
        .iter()
        .all(|platform| platforms.contains(platform))
    {
        return if platforms.contains(&APPLE_TV) {
            EVERY_PLATFORM_LABEL.to_string()
        } else {
            String::new()
        };
    }

    let mut names: Vec<&str> = Vec::new();
    let is_desktop = DESKTOP_PLATFORMS
        .iter()
        .all(|platform| platforms.contains(platform));

    for (platform, name) in RELEASE_NOTE_PLATFORMS {
        if !platforms.contains(&platform) {
            continue;
        }
        if !is_desktop || !DESKTOP_PLATFORMS.contains(&platform) {
            names.push(name);
        } else if !names.contains(&DESKTOP_LABEL) {
            names.push(DESKTOP_LABEL);
        }
    }

    names.join(", ")
}

/// Splits a release note item into its platforms and text. Items without a
/// label apply to the default platforms and return `None` platforms.
pub fn parse_platform_label(item: &str) -> (Option<Vec<&'static str>>, &str) {
    // Release notes render the label in bold, and plain-text store notes keep
    // it without: `**Label:** text` or `Label: text`.
    let (bold, rest) = match item.strip_prefix("**") {
        Some(rest) => (true, rest),
        None => (false, item),
    };
    let Some(colon) = rest.find(':') else {
        return (None, item);
    };
    let label = &rest[..colon];
    let after_colon = &rest[colon + 1..];
    let after = if bold {
        match after_colon.strip_prefix("** ") {
            Some(after) => after,
            None => return (None, item),
        }
    } else {
        match after_colon.strip_prefix(' ') {
            Some(after) => after,
            None => return (None, item),
        }
    };

    if label == EVERY_PLATFORM_LABEL {
        return (
            Some(RELEASE_NOTE_PLATFORMS.iter().map(|(p, _)| *p).collect()),
            after,
        );
    }

    let mut platforms = Vec::new();
    for name in label.split(", ") {
        if name == DESKTOP_LABEL {
            platforms.extend(DESKTOP_PLATFORMS);
        } else {
            match RELEASE_NOTE_PLATFORMS
                .iter()
                .find(|(_, platform_name)| *platform_name == name)
            {
                Some((platform, _)) => platforms.push(*platform),
                None => return (None, item),
            }
        }
    }
    (Some(platforms), after)
}

/// Whether a release note item applies to any of the given platforms.
pub fn release_note_applies_to(item: &str, platforms: &[&str]) -> bool {
    let (labeled, _) = parse_platform_label(item);
    match labeled {
        Some(labeled) => labeled.iter().any(|platform| platforms.contains(platform)),
        None => DEFAULT_RELEASE_NOTE_PLATFORMS
            .iter()
            .any(|platform| platforms.contains(platform)),
    }
}

fn is_list_item(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(item) = line.strip_prefix(marker) {
            return Some(item);
        }
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &line[digits..];
        if let Some(item) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(item);
        }
    }
    None
}

fn heading_level(line: Option<&str>) -> Option<usize> {
    let line = line?;
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace) {
        Some(hashes)
    } else {
        None
    }
}

/// Removes release note items that are labeled only for other platforms, along
/// with their indented images and any headings left without content.
/// `None` platforms keeps every item.
pub fn filter_release_notes_for_platforms(markdown: &str, platforms: Option<&[&str]>) -> String {
    let Some(platforms) = platforms else {
        return markdown.to_string();
    };

    let mut lines: Vec<&str> = Vec::new();
    let mut skipping_item = false;

    for line in markdown.split('\n') {
        if let Some(item) = is_list_item(line) {
            skipping_item = !release_note_applies_to(item, platforms);
        } else if line.starts_with(|c: char| !c.is_whitespace()) {
            skipping_item = false;
        }

        // Blank lines can separate an item from its indented images, so they do not end it.
        if !skipping_item || line.trim().is_empty() {
            lines.push(line);
        }
    }

    let kept: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(index, line)| {
            let Some(level) = heading_level(Some(line)) else {
                return true;
            };
            let next = lines[index + 1..]
                .iter()
                .find(|next_line| !next_line.trim().is_empty())
                .copied();
            let next_level = heading_level(next);

            // A closing tag such as </details> ends the section like the end of the notes does.
            next.is_some_and(|next| !next.starts_with("</"))
                && next_level.is_none_or(|next_level| next_level > level)
        })
        .map(|(_, line)| *line)
        .collect();

    let joined = kept.join("\n");
    let mut collapsed = String::with_capacity(joined.len());
    let mut newlines = 0;
    for c in joined.chars() {
        if c == '\n' {
            newlines += 1;
            if newlines <= 2 {
                collapsed.push(c);
            }
        } else {
            newlines = 0;
            collapsed.push(c);
        }
    }
    collapsed.trim_start_matches('\n').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "## Highlights\n\n- **Android:** Shared links open in the app. (#2)\n  <img src=\"https://github.com/user-attachments/assets/android\" alt=\"Share sheet\">\n\n## Improvements\n\n- Works everywhere. (#1)\n- **Desktop:** Adds a tray icon. (#4)\n  <picture>\n    <img src=\"https://github.com/user-attachments/assets/tray\" alt=\"Tray\">\n  </picture>\n- **Android, iOS:** Adds a mini player. (#5)\n";

    #[test]
    fn filtering_removes_items_for_other_platforms_with_their_images_and_empty_headings() {
        assert_eq!(
            filter_release_notes_for_platforms(NOTES, Some(&["linux"])),
            "## Improvements\n\n- Works everywhere. (#1)\n- **Desktop:** Adds a tray icon. (#4)\n  <picture>\n    <img src=\"https://github.com/user-attachments/assets/tray\" alt=\"Tray\">\n  </picture>\n"
        );
        assert_eq!(
            filter_release_notes_for_platforms(NOTES, Some(&["ios"])),
            "## Improvements\n\n- Works everywhere. (#1)\n- **Android, iOS:** Adds a mini player. (#5)\n"
        );
        assert_eq!(filter_release_notes_for_platforms(NOTES, None), NOTES);
    }

    #[test]
    fn apple_tv_keeps_only_the_notes_that_name_it() {
        let apple_tv_notes =
            "- Works everywhere else.\n- **Also on Apple TV:** Works everywhere.\n- **iOS, Apple TV:** Adds AirPlay.\n";

        assert_eq!(
            filter_release_notes_for_platforms(apple_tv_notes, Some(&["tvos"])),
            "- **Also on Apple TV:** Works everywhere.\n- **iOS, Apple TV:** Adds AirPlay.\n"
        );
        assert_eq!(
            filter_release_notes_for_platforms(apple_tv_notes, Some(&["linux"])),
            "- Works everywhere else.\n- **Also on Apple TV:** Works everywhere.\n"
        );
    }

    #[test]
    fn filtering_keeps_nightly_wrappers_and_removes_headings_emptied_inside_them() {
        let nightly = "> [!WARNING]\n> Nightly.\n\n<details>\n<summary>Changelog since the latest release</summary>\n\n## Highlights\n\n- Works everywhere. (#1)\n\n## Improvements\n\n- **Windows:** Adds jump lists. (#3)\n\n</details>\n";

        assert_eq!(
            filter_release_notes_for_platforms(nightly, Some(&["android"])),
            "> [!WARNING]\n> Nightly.\n\n<details>\n<summary>Changelog since the latest release</summary>\n\n## Highlights\n\n- Works everywhere. (#1)\n\n</details>\n"
        );
    }

    #[test]
    fn labels_round_trip() {
        assert_eq!(format_platform_label(&DEFAULT_RELEASE_NOTE_PLATFORMS), "");
        let all: Vec<&str> = RELEASE_NOTE_PLATFORMS.iter().map(|(p, _)| *p).collect();
        assert_eq!(format_platform_label(&all), "Also on Apple TV");
        assert_eq!(
            format_platform_label(&["linux", "macos", "windows", "android"]),
            "Android, Desktop"
        );
        assert_eq!(format_platform_label(&["ios", "tvos"]), "iOS, Apple TV");
        assert_eq!(
            parse_platform_label("**Desktop:** Adds a tray icon."),
            (Some(vec!["linux", "macos", "windows"]), "Adds a tray icon.")
        );
        assert_eq!(
            parse_platform_label("Android: Shared links."),
            (Some(vec!["android"]), "Shared links.")
        );
        assert_eq!(
            parse_platform_label("Works everywhere."),
            (None, "Works everywhere.")
        );
        assert_eq!(
            parse_platform_label("**Note:** Not a platform."),
            (None, "**Note:** Not a platform.")
        );
    }
}
