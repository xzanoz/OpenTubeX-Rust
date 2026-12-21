//! Port of `src/renderer/helpers/homeSections.js`.
//! The unit tests below mirror the layout/candidate cases in
//! `tests/unit/home-sections.test.mjs`.

pub const HOME_SECTION_IDS: [&str; 9] = [
    "continueWatching",
    "recommendations",
    "youtubeRecommendations",
    "newSinceLastVisit",
    "watchQueue",
    "playlists",
    "recentDownloads",
    "reminders",
    "watchStats",
];

/// Feeds that have a tab of their own, unless shown in full on the overview.
pub const HOME_FEED_SECTION_IDS: [&str; 2] = ["recommendations", "youtubeRecommendations"];

/// One layout entry. `full: false` stands in for the absent JavaScript
/// property; only feeds ever carry `full: true` after normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeSection<'a> {
    pub id: &'a str,
    pub visible: bool,
    pub full: bool,
}

/// A stored layout entry before normalization. `visible: None` stands in for
/// a missing property, which JavaScript treats as visible (`!== false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeSectionInput<'a> {
    pub id: &'a str,
    pub visible: Option<bool>,
    pub full: bool,
}

pub fn default_home_section_layout() -> Vec<HomeSection<'static>> {
    HOME_SECTION_IDS
        .iter()
        .map(|id| HomeSection {
            id,
            visible: true,
            full: false,
        })
        .collect()
}

/// Preserves existing Home customization and appends newly available
/// sections. `None` stands in for a non-array stored layout.
pub fn normalize_home_section_layout<'a>(
    layout: Option<&[HomeSectionInput<'a>]>,
) -> Vec<HomeSection<'a>> {
    let Some(layout) = layout else {
        return default_home_section_layout();
    };
    let ids: Vec<&str> = layout.iter().map(|entry| entry.id).collect();
    let has_duplicate = ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id));
    if has_duplicate || ids.iter().any(|id| !HOME_SECTION_IDS.contains(id)) {
        return default_home_section_layout();
    }
    let mut normalized: Vec<HomeSection<'a>> = layout
        .iter()
        .map(|entry| HomeSection {
            id: entry.id,
            visible: entry.visible != Some(false),
            full: entry.full && HOME_FEED_SECTION_IDS.contains(&entry.id),
        })
        .collect();
    normalized.extend(
        default_home_section_layout()
            .into_iter()
            .filter(|section| !ids.contains(&section.id)),
    );
    normalized
}

const RECENT_DOWNLOAD_STATUSES: [&str; 6] = [
    "queued",
    "downloading",
    "processing",
    "pausing",
    "paused",
    "completed",
];

/// The fields `get_recent_downloads` reads. `status: None` is a missing
/// JavaScript property, which never matches a recent status.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecentDownload<'a> {
    pub id: f64,
    pub status: Option<&'a str>,
}

/// Recent downloads, newest first. JavaScript also accepts a record of
/// downloads; callers pass its values as a slice here.
pub fn get_recent_downloads<'a>(
    downloads: &'a [RecentDownload<'a>],
) -> Vec<&'a RecentDownload<'a>> {
    let mut recent: Vec<&RecentDownload<'a>> = downloads
        .iter()
        .filter(|download| {
            download
                .status
                .is_some_and(|status| RECENT_DOWNLOAD_STATUSES.contains(&status))
        })
        .collect();
    // JavaScript's `toSorted` is stable; so is `sort_by`.
    recent.sort_by(|a, b| b.id.total_cmp(&a.id));
    recent
}

/// The fields `get_continue_watching_candidates` reads. A missing numeric
/// property is `f64::NAN`, as `Number(undefined)` is in JavaScript.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryEntry {
    pub watch_progress: f64,
    pub length_seconds: f64,
    pub is_watched: bool,
}

impl Default for HistoryEntry {
    fn default() -> Self {
        Self {
            watch_progress: f64::NAN,
            length_seconds: f64::NAN,
            is_watched: false,
        }
    }
}

/// Cache the stable progress/duration checks separately from premiere timing.
pub fn get_continue_watching_candidates(history: &[HistoryEntry]) -> Vec<&HistoryEntry> {
    history
        .iter()
        .filter(|entry| {
            let progress = entry.watch_progress;
            if !progress.is_finite() || progress <= 0.0 || entry.is_watched {
                return false;
            }
            let duration = entry.length_seconds;
            !duration.is_finite() || duration <= 0.0 || progress < duration
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(layout: &[HomeSection<'a>]) -> Vec<HomeSectionInput<'a>> {
        layout
            .iter()
            .map(|section| HomeSectionInput {
                id: section.id,
                visible: Some(section.visible),
                full: section.full,
            })
            .collect()
    }

    // Mirrors tests/unit/home-sections.test.mjs.
    #[test]
    fn normalizes_a_complete_current_home_layout() {
        let mut reversed = default_home_section_layout();
        reversed.reverse();
        for (index, section) in reversed.iter_mut().enumerate() {
            section.visible = index != 0;
        }
        assert_eq!(
            normalize_home_section_layout(Some(&input(&reversed))),
            reversed
        );
    }

    #[test]
    fn keeps_feeds_shown_in_full_on_the_overview_and_only_feeds() {
        let mut layout = default_home_section_layout();
        for section in &mut layout {
            if ["recommendations", "continueWatching"].contains(&section.id) {
                section.full = true;
            }
        }
        let mut expected = default_home_section_layout();
        expected[1].full = true; // recommendations
        assert_eq!(
            normalize_home_section_layout(Some(&input(&layout))),
            expected
        );
    }

    #[test]
    fn adds_recommendations_without_resetting_existing_home_order_or_visibility() {
        let previous: Vec<HomeSection> = default_home_section_layout()
            .into_iter()
            .filter(|section| section.id != "recommendations")
            .rev()
            .map(|section| HomeSection {
                visible: false,
                ..section
            })
            .collect();
        let mut expected = previous.clone();
        expected.push(HomeSection {
            id: "recommendations",
            visible: true,
            full: false,
        });
        assert_eq!(
            normalize_home_section_layout(Some(&input(&previous))),
            expected
        );
    }

    #[test]
    fn continue_watching_candidates_are_started_unfinished_videos() {
        // The JavaScript test additionally filters live/upcoming entries with
        // `canMarkHistoryEntryAsWatched` from `src/history.js`; this module
        // alone keeps them, as its duration check passes without a duration.
        let entries = [
            HistoryEntry {
                watch_progress: 20.0,
                length_seconds: 100.0,
                ..Default::default()
            },
            HistoryEntry {
                watch_progress: 0.0,
                length_seconds: 100.0,
                ..Default::default()
            },
            HistoryEntry {
                watch_progress: 20.0,
                length_seconds: 100.0,
                is_watched: true,
            },
            HistoryEntry {
                watch_progress: 100.0,
                length_seconds: 100.0,
                ..Default::default()
            },
            HistoryEntry {
                watch_progress: 20.0,
                ..Default::default()
            },
        ];
        // Compared by identity: the NaN duration never equals itself.
        let candidates = get_continue_watching_candidates(&entries);
        assert_eq!(candidates.len(), 2);
        assert!(std::ptr::eq(candidates[0], &entries[0]));
        assert!(std::ptr::eq(candidates[1], &entries[4]));
    }
}
