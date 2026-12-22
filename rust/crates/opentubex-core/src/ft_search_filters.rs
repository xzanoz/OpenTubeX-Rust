//! Port of the pure decisions in
//! `src/renderer/components/FtSearchFilters/FtSearchFilters.vue`.
//!
//! Caller boundary: the store (reading the tab's search settings and
//! applying the commits returned here), Vue's watcher scheduling, the
//! tab id lookup, translating the labels, and rendering stay with the
//! caller. Each `set_*` method is one watcher body run synchronously:
//! it updates the state and returns the commits in the order the
//! watchers would run them, the changed watcher last. Setting a scalar
//! to the value it already holds fires no watcher, as in Vue; assigning
//! the features list always fires, because the original assigns a fresh
//! array. There is no JavaScript unit test for this component; the tests
//! follow the source branches.

/// The prioritize values, in chip order; the first is the default.
pub const PRIORITIZE_VALUES: [&str; 2] = ["relevance", "popularity"];
/// The prioritize label translation keys, aligned with the values.
pub const PRIORITIZE_LABEL_KEYS: [&str; 2] = [
    "Search Filters.Prioritize.Most Relevant",
    "Search Filters.Prioritize.Popularity",
];
/// The prioritize icons, aligned with the values.
pub const PRIORITIZE_ICONS: [[&str; 2]; 2] = [["fas", "bullseye"], ["fas", "fire"]];

/// The upload-time values; the empty string is any time, the default.
pub const TIME_VALUES: [&str; 5] = ["", "today", "week", "month", "year"];
/// The upload-time label translation keys, aligned with the values.
pub const TIME_LABEL_KEYS: [&str; 5] = [
    "Search Filters.Time.Any Time",
    "Search Filters.Time.Today",
    "Search Filters.Time.This Week",
    "Search Filters.Time.This Month",
    "Search Filters.Time.This Year",
];

/// The result-type values; the first is the default.
pub const TYPE_VALUES: [&str; 6] = ["all", "video", "shorts", "channel", "playlist", "movie"];
/// The result-type label translation keys, aligned with the values.
pub const TYPE_LABEL_KEYS: [&str; 6] = [
    "Search Filters.Type.All Types",
    "Search Filters.Type.Videos",
    "Global.Shorts",
    "Search Filters.Type.Channels",
    "Playlists",
    "Search Filters.Type.Movies",
];
/// The result-type icons, aligned with the values.
pub const TYPE_ICONS: [[&str; 2]; 6] = [
    ["fas", "layer-group"],
    ["fas", "video"],
    ["fas", "smartphone"],
    ["fas", "circle-user"],
    ["fas", "list"],
    ["fas", "film"],
];

/// The duration values; the empty string is any duration, the default.
pub const DURATION_VALUES: [&str; 4] = [
    "",
    "under_three_mins",
    "three_to_twenty_mins",
    "over_twenty_mins",
];
/// The duration label translation keys, aligned with the values.
pub const DURATION_LABEL_KEYS: [&str; 4] = [
    "Search Filters.Duration.All Durations",
    "Search Filters.Duration.< 3 minutes",
    "Search Filters.Duration.3 - 20 minutes",
    "Search Filters.Duration.> 20 minutes",
];

/// The feature values, in chip order.
pub const FEATURE_VALUES: [&str; 10] = [
    "live",
    "4k",
    "hd",
    "subtitles",
    "creative_commons",
    "360",
    "vr180",
    "3d",
    "hdr",
    "location",
];
/// The feature label translation keys, aligned with the values.
pub const FEATURE_LABEL_KEYS: [&str; 10] = [
    "Search Filters.Features.Live",
    "Search Filters.Features.4K",
    "Search Filters.Features.HD",
    "Search Filters.Features.Subtitles",
    "Search Filters.Features.Creative Commons",
    "Search Filters.Features.360 Video",
    "Search Filters.Features.VR180",
    "Search Filters.Features.3D",
    "Search Filters.Features.HDR",
    "Search Filters.Features.Location",
];
/// The feature icons, aligned with the values.
pub const FEATURE_ICONS: [[&str; 2]; 10] = [
    ["fas", "tower-broadcast"],
    ["fas", "4k"],
    ["fas", "hd"],
    ["fas", "closed-captioning"],
    ["fas", "creative-commons"],
    ["fas", "360"],
    ["fas", "vr180"],
    ["fas", "3d"],
    ["fas", "hdr"],
    ["fas", "location-dot"],
];

/// Features a movie search cannot use; choosing Movies drops them, and
/// choosing one of them leaves the Movies type.
pub const NOT_ALLOWED_FOR_MOVIES_FEATURES: [&str; 4] =
    ["live", "subtitles", "3d", "creative_commons"];

/// Yattee servers ignore the feature filters, so their chips are hidden.
pub fn supports_feature_filters(backend_preference: &str) -> bool {
    backend_preference != "yattee"
}

/// Whether a result type can carry time, duration, and feature filters.
/// Shorts cannot, despite being videos.
pub fn is_video_or_movie_or_all(search_type: &str) -> bool {
    matches!(search_type, "video" | "movie" | "all")
}

/// One store commit a watcher makes, named after the original mutation.
/// The caller adds the tab id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchCommit {
    SetPrioritize(String),
    SetTime(String),
    SetType(String),
    SetDuration(String),
    SetFeatures(Vec<String>),
    SetFilterValueChanged(bool),
}

/// The five filter values, as the component's refs hold them. Values are
/// kept as the strings the store holds, so an unrecognized stored value
/// round-trips the way it does in the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchFilters {
    pub prioritize: String,
    pub time: String,
    pub search_type: String,
    pub duration: String,
    pub features: Vec<String>,
}

impl Default for SearchFilters {
    fn default() -> Self {
        Self {
            prioritize: PRIORITIZE_VALUES[0].to_string(),
            time: TIME_VALUES[0].to_string(),
            search_type: TYPE_VALUES[0].to_string(),
            duration: DURATION_VALUES[0].to_string(),
            features: Vec::new(),
        }
    }
}

impl SearchFilters {
    /// `searchFilterValueChanged`: anything away from the defaults. This
    /// also enables the Clear Filters button.
    pub fn value_changed(&self) -> bool {
        self.prioritize != PRIORITIZE_VALUES[0]
            || self.time != TIME_VALUES[0]
            || self.search_type != TYPE_VALUES[0]
            || self.duration != DURATION_VALUES[0]
            || !self.features.is_empty()
    }

    pub fn set_prioritize(&mut self, value: &str) -> Vec<SearchCommit> {
        let before = self.value_changed();
        if self.prioritize == value {
            return Vec::new();
        }
        self.prioritize = value.to_string();
        self.finish(before, vec![SearchCommit::SetPrioritize(value.to_string())])
    }

    /// A time filter only applies to videos, movies, and all results, so
    /// picking one under another type resets the type to all.
    pub fn set_time(&mut self, value: &str) -> Vec<SearchCommit> {
        let before = self.value_changed();
        if self.time == value {
            return Vec::new();
        }
        self.time = value.to_string();
        let mut commits = vec![SearchCommit::SetTime(value.to_string())];
        if !value.is_empty() && !is_video_or_movie_or_all(&self.search_type) {
            self.search_type = TYPE_VALUES[0].to_string();
            commits.push(SearchCommit::SetType(self.search_type.clone()));
        }
        self.finish(before, commits)
    }

    /// Shorts drop the duration; channels and playlists drop time,
    /// duration, and features; movies drop the features they cannot use.
    /// The type commit runs before the cascaded watchers' commits.
    pub fn set_type(&mut self, value: &str) -> Vec<SearchCommit> {
        let before = self.value_changed();
        if self.search_type == value {
            return Vec::new();
        }
        self.search_type = value.to_string();
        let mut commits = vec![SearchCommit::SetType(value.to_string())];
        match value {
            "shorts" => self.reset_duration(&mut commits),
            "channel" | "playlist" => {
                self.reset_time(&mut commits);
                self.reset_duration(&mut commits);
                if !self.features.is_empty() {
                    self.features = Vec::new();
                    commits.push(SearchCommit::SetFeatures(Vec::new()));
                }
            }
            "movie" => {
                if !self.features.is_empty() {
                    self.features.retain(|feature| {
                        !NOT_ALLOWED_FOR_MOVIES_FEATURES.contains(&feature.as_str())
                    });
                    commits.push(SearchCommit::SetFeatures(self.features.clone()));
                }
            }
            _ => {}
        }
        self.finish(before, commits)
    }

    /// A duration filter resets a type that cannot carry it, like time.
    pub fn set_duration(&mut self, value: &str) -> Vec<SearchCommit> {
        let before = self.value_changed();
        if self.duration == value {
            return Vec::new();
        }
        self.duration = value.to_string();
        let mut commits = vec![SearchCommit::SetDuration(value.to_string())];
        if !value.is_empty() && !is_video_or_movie_or_all(&self.search_type) {
            self.search_type = TYPE_VALUES[0].to_string();
            commits.push(SearchCommit::SetType(self.search_type.clone()));
        }
        self.finish(before, commits)
    }

    /// Features reset the type to all when the type cannot carry them, or
    /// when a movie search gains a feature movies cannot use.
    pub fn set_features(&mut self, values: Vec<String>) -> Vec<SearchCommit> {
        let before = self.value_changed();
        let resets_type = !values.is_empty()
            && (!is_video_or_movie_or_all(&self.search_type)
                || values
                    .iter()
                    .any(|value| NOT_ALLOWED_FOR_MOVIES_FEATURES.contains(&value.as_str())));
        self.features = values;
        let mut commits = vec![SearchCommit::SetFeatures(self.features.clone())];
        if resets_type {
            self.search_type = TYPE_VALUES[0].to_string();
            commits.push(SearchCommit::SetType(self.search_type.clone()));
        }
        self.finish(before, commits)
    }

    /// Clear Filters: every value back to its default, in the original's
    /// assignment order. The features assignment fires its watcher even
    /// when already empty, as a fresh array does.
    pub fn clear(&mut self) -> Vec<SearchCommit> {
        let before = self.value_changed();
        let mut commits = self.set_prioritize(PRIORITIZE_VALUES[0]);
        commits.extend(self.set_time(TIME_VALUES[0]));
        commits.extend(self.set_type(TYPE_VALUES[0]));
        commits.extend(self.set_duration(DURATION_VALUES[0]));
        commits.extend(self.set_features(Vec::new()));
        // The changed watcher was created last, so its commit comes after
        // every value watcher, not where the flip happened mid-clear.
        commits.retain(|commit| !matches!(commit, SearchCommit::SetFilterValueChanged(_)));
        self.finish(before, commits)
    }

    fn reset_time(&mut self, commits: &mut Vec<SearchCommit>) {
        if self.time != TIME_VALUES[0] {
            self.time = TIME_VALUES[0].to_string();
            commits.push(SearchCommit::SetTime(self.time.clone()));
        }
    }

    fn reset_duration(&mut self, commits: &mut Vec<SearchCommit>) {
        if self.duration != DURATION_VALUES[0] {
            self.duration = DURATION_VALUES[0].to_string();
            commits.push(SearchCommit::SetDuration(self.duration.clone()));
        }
    }

    /// The changed watcher runs after the value watchers and commits only
    /// when the computed value flipped.
    fn finish(&self, before: bool, mut commits: Vec<SearchCommit>) -> Vec<SearchCommit> {
        let after = self.value_changed();
        if after != before {
            commits.push(SearchCommit::SetFilterValueChanged(after));
        }
        commits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filters(search_type: &str) -> SearchFilters {
        SearchFilters {
            search_type: search_type.to_string(),
            ..SearchFilters::default()
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn defaults_are_unchanged_and_clearing_them_only_commits_features() {
        let mut state = SearchFilters::default();
        assert!(!state.value_changed());
        // The fresh empty features array still fires its watcher.
        assert_eq!(state.clear(), [SearchCommit::SetFeatures(Vec::new())]);
        assert_eq!(state, SearchFilters::default());
    }

    #[test]
    fn setting_the_same_scalar_fires_no_watcher() {
        let mut state = filters("channel");
        assert!(state.set_type("channel").is_empty());
        assert!(state.set_time("").is_empty());
        assert!(state.set_prioritize("relevance").is_empty());
        assert!(state.set_duration("").is_empty());
    }

    #[test]
    fn prioritize_commits_and_flips_changed() {
        let mut state = SearchFilters::default();
        assert_eq!(
            state.set_prioritize("popularity"),
            [
                SearchCommit::SetPrioritize("popularity".to_string()),
                SearchCommit::SetFilterValueChanged(true),
            ]
        );
        assert_eq!(
            state.set_prioritize("relevance"),
            [
                SearchCommit::SetPrioritize("relevance".to_string()),
                SearchCommit::SetFilterValueChanged(false),
            ]
        );
    }

    #[test]
    fn time_under_a_channel_resets_the_type_to_all() {
        let mut state = filters("channel");
        assert_eq!(
            state.set_time("week"),
            [
                SearchCommit::SetTime("week".to_string()),
                SearchCommit::SetType("all".to_string()),
            ]
        );
        assert_eq!(state.search_type, "all");
        // Clearing the time again leaves the type alone.
        assert_eq!(
            state.set_time(""),
            [
                SearchCommit::SetTime(String::new()),
                SearchCommit::SetFilterValueChanged(false),
            ]
        );
    }

    #[test]
    fn time_and_duration_stay_under_video_movie_and_all() {
        for search_type in ["video", "movie", "all"] {
            let mut state = filters(search_type);
            state.set_time("today");
            state.set_duration("over_twenty_mins");
            assert_eq!(state.search_type, search_type);
        }
        // Shorts cannot carry either filter.
        let mut state = filters("shorts");
        state.set_duration("under_three_mins");
        assert_eq!(state.search_type, "all");
    }

    #[test]
    fn shorts_drop_only_the_duration() {
        let mut state = SearchFilters {
            time: "month".to_string(),
            duration: "over_twenty_mins".to_string(),
            features: strings(&["hd"]),
            ..filters("video")
        };
        assert_eq!(
            state.set_type("shorts"),
            [
                SearchCommit::SetType("shorts".to_string()),
                SearchCommit::SetDuration(String::new()),
            ]
        );
        assert_eq!(state.time, "month");
        assert_eq!(state.features, strings(&["hd"]));
    }

    #[test]
    fn channels_and_playlists_drop_time_duration_and_features() {
        for search_type in ["channel", "playlist"] {
            let mut state = SearchFilters {
                time: "year".to_string(),
                duration: "under_three_mins".to_string(),
                features: strings(&["live", "hd"]),
                ..filters("video")
            };
            assert_eq!(
                state.set_type(search_type),
                [
                    SearchCommit::SetType(search_type.to_string()),
                    SearchCommit::SetTime(String::new()),
                    SearchCommit::SetDuration(String::new()),
                    SearchCommit::SetFeatures(Vec::new()),
                ]
            );
            assert!(state.value_changed());
        }
    }

    #[test]
    fn channel_with_nothing_to_drop_commits_only_the_type() {
        let mut state = filters("all");
        assert_eq!(
            state.set_type("channel"),
            [
                SearchCommit::SetType("channel".to_string()),
                SearchCommit::SetFilterValueChanged(true),
            ]
        );
    }

    #[test]
    fn movies_drop_only_the_features_they_cannot_use() {
        let mut state = SearchFilters {
            features: strings(&["live", "hd", "3d", "4k", "subtitles", "creative_commons"]),
            ..filters("video")
        };
        assert_eq!(
            state.set_type("movie"),
            [
                SearchCommit::SetType("movie".to_string()),
                SearchCommit::SetFeatures(strings(&["hd", "4k"])),
            ]
        );
        // With no features, the movie watcher commits no feature list.
        let mut state = filters("all");
        assert_eq!(
            state.set_type("movie"),
            [
                SearchCommit::SetType("movie".to_string()),
                SearchCommit::SetFilterValueChanged(true),
            ]
        );
    }

    #[test]
    fn features_reset_types_that_cannot_carry_them() {
        let mut state = filters("playlist");
        assert_eq!(
            state.set_features(strings(&["hd"])),
            [
                SearchCommit::SetFeatures(strings(&["hd"])),
                SearchCommit::SetType("all".to_string()),
            ]
        );
        // Emptying the features never resets the type.
        let mut state = filters("channel");
        assert_eq!(
            state.set_features(Vec::new()),
            [SearchCommit::SetFeatures(Vec::new())]
        );
        assert_eq!(state.search_type, "channel");
    }

    #[test]
    fn a_movie_feature_under_movies_resets_to_all() {
        let mut state = filters("movie");
        state.set_features(strings(&["hd", "live"]));
        assert_eq!(state.search_type, "all");
        assert_eq!(state.features, strings(&["hd", "live"]));

        let mut state = filters("movie");
        state.set_features(strings(&["hd", "4k"]));
        assert_eq!(state.search_type, "movie");
    }

    #[test]
    fn clear_restores_defaults_in_assignment_order() {
        let mut state = SearchFilters {
            prioritize: "popularity".to_string(),
            time: "week".to_string(),
            search_type: "video".to_string(),
            duration: "over_twenty_mins".to_string(),
            features: strings(&["hd"]),
        };
        assert_eq!(
            state.clear(),
            [
                SearchCommit::SetPrioritize("relevance".to_string()),
                SearchCommit::SetTime(String::new()),
                SearchCommit::SetType("all".to_string()),
                SearchCommit::SetDuration(String::new()),
                SearchCommit::SetFeatures(Vec::new()),
                SearchCommit::SetFilterValueChanged(false),
            ]
        );
        assert_eq!(state, SearchFilters::default());

        // Even when the first assignment flips `changed`, its commit
        // still follows the features watcher.
        let mut state = SearchFilters {
            prioritize: "popularity".to_string(),
            ..SearchFilters::default()
        };
        assert_eq!(
            state.clear(),
            [
                SearchCommit::SetPrioritize("relevance".to_string()),
                SearchCommit::SetFeatures(Vec::new()),
                SearchCommit::SetFilterValueChanged(false),
            ]
        );
    }

    #[test]
    fn yattee_hides_the_feature_filters() {
        assert!(!supports_feature_filters("yattee"));
        assert!(supports_feature_filters("invidious"));
        assert!(supports_feature_filters("local"));
        assert!(supports_feature_filters(""));
    }

    #[test]
    fn value_label_and_icon_tables_align() {
        // Every value has a label, and the icon tables cover their values.
        for (values, labels) in [
            (
                PRIORITIZE_VALUES.as_slice(),
                PRIORITIZE_LABEL_KEYS.as_slice(),
            ),
            (TIME_VALUES.as_slice(), TIME_LABEL_KEYS.as_slice()),
            (TYPE_VALUES.as_slice(), TYPE_LABEL_KEYS.as_slice()),
            (DURATION_VALUES.as_slice(), DURATION_LABEL_KEYS.as_slice()),
            (FEATURE_VALUES.as_slice(), FEATURE_LABEL_KEYS.as_slice()),
        ] {
            assert_eq!(values.len(), labels.len());
            assert!(labels.iter().all(|label| !label.is_empty()));
        }
        assert_eq!(TYPE_ICONS.len(), TYPE_VALUES.len());
        assert_eq!(FEATURE_ICONS.len(), FEATURE_VALUES.len());
        assert_eq!(
            PRIORITIZE_ICONS.iter().count(),
            PRIORITIZE_VALUES.iter().count()
        );
        for feature in NOT_ALLOWED_FOR_MOVIES_FEATURES {
            assert!(FEATURE_VALUES.contains(&feature));
        }
    }
}
