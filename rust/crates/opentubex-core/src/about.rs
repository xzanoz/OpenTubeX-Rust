//! Port of the pure decisions in `src/renderer/views/About/About.vue`.
//!
//! Caller boundary: rendering, resolving the translation keys, reading
//! `package.json` and `process.env`, `getNightlyCommit` (see
//! `version_display`), the tutorial store calls, and the runtime version
//! values stay with the caller. This module holds the version and commit
//! strings, the runtime-version rows, and the link chunks as data.

/// Translation key of the beta marker beside the version.
pub const BETA_KEY: &str = "About.Beta";
/// Translation key of the commit label; a colon follows it.
pub const COMMIT_KEY: &str = "About.Commit";

/// The version as shown, `v` before the package version.
pub fn version_number(package_version: &str) -> String {
    format!("v{package_version}")
}

/// Whether the commit row shows: `v-if="commitId"`, so an empty ID hides
/// it like `null` does.
pub fn shows_commit(commit_id: Option<&str>) -> bool {
    matches!(commit_id, Some(id) if !id.is_empty())
}

/// The commit link target. JavaScript interpolates a missing
/// `BUILD_COMMIT` as the literal text `undefined`.
pub fn commit_url(build_commit: Option<&str>) -> String {
    format!(
        "https://github.com/OpenTubeX/OpenTubeX/commit/{}",
        build_commit.unwrap_or("undefined")
    )
}

/// One runtime-version row; the caller supplies the version value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeVersion {
    pub name: &'static str,
    pub version: String,
}

/// The runtime versions shown under Electron, in source order, or `None`
/// outside Electron (`v-if="runtimeVersions"`).
pub fn runtime_versions(
    is_electron: bool,
    electron: &str,
    chromium: &str,
    node: &str,
    v8: &str,
) -> Option<Vec<RuntimeVersion>> {
    if !is_electron {
        return None;
    }
    Some(
        [
            ("Electron", electron),
            ("Chromium", chromium),
            ("Node.js", node),
            ("V8", v8),
        ]
        .into_iter()
        .map(|(name, version)| RuntimeVersion {
            name,
            version: version.to_string(),
        })
        .collect(),
    )
}

/// What the tutorial link does, in order: dispatch `hideSettingsWindow`,
/// then commit `setTutorialStep` with step 0.
pub const TUTORIAL_DISPATCH: &str = "hideSettingsWindow";
pub const TUTORIAL_COMMIT: &str = "setTutorialStep";
pub const TUTORIAL_STEP: u32 = 0;

/// A license link beside a chunk item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct License {
    pub href: &'static str,
    pub label: &'static str,
}

/// One link or action in a chunk. `action` items render as a button
/// (only the tutorial one), the rest as anchors with `href`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkItem {
    pub icon: [&'static str; 2],
    pub label_key: &'static str,
    pub href: Option<&'static str>,
    pub action: bool,
    pub lang: Option<&'static str>,
    pub license: Option<License>,
}

/// One titled group of link lines, with an optional note below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub title_key: &'static str,
    pub icon: [&'static str; 2],
    pub lines: &'static [&'static [ChunkItem]],
    pub note_key: Option<&'static str>,
}

const fn link(icon: [&'static str; 2], label_key: &'static str, href: &'static str) -> ChunkItem {
    ChunkItem {
        icon,
        label_key,
        href: Some(href),
        action: false,
        lang: None,
        license: None,
    }
}

const PROJECT_LINES: &[&[ChunkItem]] = &[
    &[
        link(["fas", "globe"], "About.Website", "https://opentubex.org/"),
        link(
            ["fas", "file-arrow-down"],
            "About.Downloads",
            "https://opentubex.org/downloads/",
        ),
        link(
            ["fas", "file-lines"],
            "About.Changelog",
            "https://opentubex.org/changelog/",
        ),
    ],
    &[link(
        ["fab", "github"],
        "About.GitHub releases",
        "https://github.com/OpenTubeX/OpenTubeX/releases",
    )],
];

const HELP_LINES: &[&[ChunkItem]] = &[
    &[
        link(
            ["fas", "book-open"],
            "About.Documentation",
            "https://opentubex.org/docs/",
        ),
        link(
            ["fas", "comment"],
            "About.Discussions",
            "https://github.com/OpenTubeX/OpenTubeX/discussions/",
        ),
    ],
    &[ChunkItem {
        icon: ["fas", "graduation-cap"],
        label_key: "About.Show tutorial",
        href: None,
        action: true,
        lang: None,
        license: None,
    }],
    &[link(
        ["fas", "circle-exclamation"],
        "About.Report a problem",
        "https://github.com/OpenTubeX/OpenTubeX/issues",
    )],
];

const COMMUNITY_LINES: &[&[ChunkItem]] = &[&[
    ChunkItem {
        icon: ["fab", "fluxer"],
        label_key: "About.Fluxer",
        href: Some("https://fluxer.opentubex.org"),
        action: false,
        lang: Some("en"),
        license: None,
    },
    ChunkItem {
        icon: ["fab", "matrix"],
        label_key: "About.Matrix",
        href: Some("https://matrix.opentubex.org"),
        action: false,
        lang: Some("en"),
        license: None,
    },
]];

const CONTRIBUTE_LINES: &[&[ChunkItem]] = &[
    &[ChunkItem {
        icon: ["fab", "github"],
        label_key: "About.Source code",
        href: Some("https://github.com/OpenTubeX/OpenTubeX"),
        action: false,
        lang: None,
        license: Some(License {
            href: "https://www.gnu.org/licenses/agpl-3.0.en.html",
            label: "About.AGPLv3",
        }),
    }],
    &[
        link(
            ["fas", "language"],
            "About.Translate",
            "https://translate.opentubex.org",
        ),
        link(
            ["fas", "heart"],
            "About.Donate",
            "https://opentubex.org/donate/",
        ),
    ],
];

/// The four link chunks, in source order.
pub const CHUNKS: [Chunk; 4] = [
    Chunk {
        title_key: "About.Project",
        icon: ["fas", "cube"],
        lines: PROJECT_LINES,
        note_key: None,
    },
    Chunk {
        title_key: "About.Help",
        icon: ["fas", "circle-question"],
        lines: HELP_LINES,
        note_key: Some("About.Please check for duplicates before posting"),
    },
    Chunk {
        title_key: "About.Community",
        icon: ["fas", "users"],
        lines: COMMUNITY_LINES,
        note_key: None,
    },
    Chunk {
        title_key: "About.Contribute",
        icon: ["fas", "puzzle-piece"],
        lines: CONTRIBUTE_LINES,
        note_key: None,
    },
];

/// The list key of an item, `item.href ?? item.label`: the href when
/// present, otherwise the (translated) label the caller passes in.
pub fn item_key<'a>(item: &ChunkItem, translated_label: &'a str) -> &'a str {
    item.href.unwrap_or(translated_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_and_commit_strings() {
        assert_eq!(version_number("1.2.3"), "v1.2.3");
        assert_eq!(version_number(""), "v");
        assert_eq!(
            commit_url(Some("abc123")),
            "https://github.com/OpenTubeX/OpenTubeX/commit/abc123"
        );
        // A missing BUILD_COMMIT interpolates as `undefined` in JS.
        assert_eq!(
            commit_url(None),
            "https://github.com/OpenTubeX/OpenTubeX/commit/undefined"
        );
    }

    #[test]
    fn commit_row_needs_a_non_empty_id() {
        assert!(shows_commit(Some("abc123")));
        assert!(!shows_commit(Some("")));
        assert!(!shows_commit(None));
    }

    #[test]
    fn runtime_versions_only_under_electron() {
        assert_eq!(runtime_versions(false, "1", "2", "3", "4"), None);
        let rows = runtime_versions(true, "31", "126", "20", "12").expect("electron rows");
        let names: Vec<&str> = rows.iter().map(|row| row.name).collect();
        assert_eq!(names, ["Electron", "Chromium", "Node.js", "V8"]);
        assert_eq!(rows[2].version, "20");
    }

    #[test]
    fn chunks_keep_source_shape() {
        let titles: Vec<&str> = CHUNKS.iter().map(|chunk| chunk.title_key).collect();
        assert_eq!(
            titles,
            [
                "About.Project",
                "About.Help",
                "About.Community",
                "About.Contribute"
            ]
        );
        // Only Help carries a note, and only the tutorial item is an action.
        let notes = CHUNKS
            .iter()
            .filter(|chunk| chunk.note_key.is_some())
            .count();
        assert_eq!(notes, 1);
        let actions: Vec<&ChunkItem> = CHUNKS
            .iter()
            .flat_map(|chunk| chunk.lines.iter().copied().flatten())
            .filter(|item| item.action)
            .collect();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].label_key, "About.Show tutorial");
        assert_eq!(actions[0].href, None);
        // Every other item links somewhere; community links are English.
        for item in CHUNKS
            .iter()
            .flat_map(|chunk| chunk.lines.iter().copied().flatten())
            .filter(|item| !item.action)
        {
            assert!(item.href.is_some(), "{}", item.label_key);
        }
        assert!(COMMUNITY_LINES[0]
            .iter()
            .all(|item| item.lang == Some("en")));
        // The source-code item is the only one with a license.
        let licensed: Vec<&ChunkItem> = CHUNKS
            .iter()
            .flat_map(|chunk| chunk.lines.iter().copied().flatten())
            .filter(|item| item.license.is_some())
            .collect();
        assert_eq!(licensed.len(), 1);
        assert_eq!(licensed[0].label_key, "About.Source code");
    }

    #[test]
    fn item_key_falls_back_to_the_label() {
        let tutorial = &HELP_LINES[1][0];
        assert_eq!(item_key(tutorial, "Show tutorial"), "Show tutorial");
        let website = &PROJECT_LINES[0][0];
        assert_eq!(item_key(website, "Website"), "https://opentubex.org/");
    }
}
