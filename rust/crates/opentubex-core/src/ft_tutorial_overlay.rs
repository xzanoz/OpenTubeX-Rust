//! Port of the pure step, quality-option, and subpage-stack logic in
//! `src/renderer/components/FtTutorialOverlay/FtTutorialOverlay.vue`
//! (`RESOLUTION_VALUES`, `steps`, `isLastStep`, `primaryButtonLabel`,
//! `qualityValues`/`qualityNames`, the settings-subpage stack behind
//! `provide(settingsSubpageKey, ...)` and `closeSubpagesFrom`, and the
//! `advanceTutorial` decision).
//!
//! Caller boundary: Vue reactivity, i18n (this module returns translation
//! keys), the store, DOM targets and positioning, focus, and timers stay in
//! the caller. The profile step's description comes from
//! `profileMenuDescription(store, t)` in the caller, so its key is `None`
//! here. Platform metadata (`PLATFORM_IDS` and friends) is a plain map over
//! caller data and is not repeated.

/// `RESOLUTION_VALUES`.
pub const RESOLUTION_VALUES: [&str; 8] =
    ["2160", "1440", "1080", "720", "480", "360", "240", "144"];

/// One entry of `steps`, with translation keys instead of translated text.
#[derive(Debug, Clone, PartialEq)]
pub struct TutorialStep {
    pub id: &'static str,
    pub icon: [&'static str; 2],
    pub title_key: &'static str,
    /// `None` only for the profile step, whose description the caller
    /// builds from the store.
    pub description_key: Option<&'static str>,
    /// DOM selectors the caller resolves; empty for no target.
    pub targets: &'static [&'static str],
}

/// `steps`: the platforms step only appears where other platforms play
/// through yt-dlp, the tabs step only on Electron.
pub fn tutorial_steps(supports_yt_dlp: bool, is_electron: bool) -> Vec<TutorialStep> {
    let mut steps = vec![
        TutorialStep {
            id: "welcome",
            icon: ["fas", "play"],
            title_key: "Tutorial.Welcome.Title",
            description_key: Some("Tutorial.Welcome.Description"),
            targets: &[],
        },
        TutorialStep {
            id: "preferences",
            icon: ["fas", "palette"],
            title_key: "Tutorial.Preferences.Title",
            description_key: Some("Tutorial.Preferences.Description"),
            targets: &[],
        },
    ];
    if supports_yt_dlp {
        steps.push(TutorialStep {
            id: "platforms",
            icon: ["fas", "globe"],
            title_key: "Tutorial.Platforms.Title",
            description_key: Some("Tutorial.Platforms.Description"),
            targets: &[],
        });
    }
    steps.extend([
        TutorialStep {
            id: "playback",
            icon: ["fas", "circle-play"],
            title_key: "Tutorial.Playback.Title",
            description_key: Some("Tutorial.Playback.Description"),
            targets: &[],
        },
        TutorialStep {
            id: "navigation",
            icon: ["fas", "rss"],
            title_key: "Tutorial.Navigation.Title",
            description_key: Some("Tutorial.Navigation.Description"),
            targets: &[
                "[data-tutorial=\"navigation\"]",
                "[data-tutorial=\"navigation-toggle\"]",
            ],
        },
        TutorialStep {
            id: "search",
            icon: ["fas", "magnifying-glass"],
            title_key: "Tutorial.Search.Title",
            description_key: Some("Tutorial.Search.Description"),
            targets: &[".searchContainer[data-tutorial=\"search\"] .ft-input, .navSearchButton[data-tutorial=\"search\"]"],
        },
    ]);
    if is_electron {
        steps.push(TutorialStep {
            id: "tabs",
            icon: ["fas", "clone"],
            title_key: "Tutorial.Tabs.Title",
            description_key: Some("Tutorial.Tabs.Description"),
            targets: &["[data-tutorial=\"tabs\"]"],
        });
    }
    steps.push(TutorialStep {
        id: "profile",
        icon: ["fas", "sliders"],
        title_key: "Tutorial.Profile Menu.Title",
        description_key: None,
        targets: &["[data-tutorial=\"quick-settings\"]"],
    });
    steps
}

/// `isLastStep`: strict equality with the last index, so an out-of-range
/// index past the end is not the last step.
pub fn is_last_step(step_index: i64, step_count: i64) -> bool {
    step_index == step_count - 1
}

/// `primaryButtonLabel`'s translation key.
pub fn primary_button_label_key(is_last: bool) -> &'static str {
    if is_last {
        "Tutorial.Finish"
    } else {
        "Tutorial.Next"
    }
}

/// The primary button's icon in the template.
pub fn primary_button_icon(is_last: bool) -> [&'static str; 2] {
    if is_last {
        ["fas", "check"]
    } else {
        ["fas", "arrow-right"]
    }
}

/// What `advanceTutorial` does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TutorialAdvance {
    Finish,
    GoTo(i64),
}

/// `advanceTutorial`: finish on the last step, else move one step on.
pub fn advance_tutorial(step_index: i64, step_count: i64) -> TutorialAdvance {
    if is_last_step(step_index, step_count) {
        TutorialAdvance::Finish
    } else {
        TutorialAdvance::GoTo(step_index + 1)
    }
}

/// `qualityValues`: the resolutions, plus `auto` when the playback engine
/// supports it.
pub fn quality_values(auto_quality_available: bool) -> Vec<&'static str> {
    let mut values = RESOLUTION_VALUES.to_vec();
    if auto_quality_available {
        values.push("auto");
    }
    values
}

/// `qualityNames` as translation keys, parallel to [`quality_values`].
pub fn quality_name_keys(auto_quality_available: bool) -> Vec<&'static str> {
    let mut keys = vec![
        "Settings.Player Settings.Default Quality.4k",
        "Settings.Player Settings.Default Quality.1440p",
        "Settings.Player Settings.Default Quality.1080p",
        "Settings.Player Settings.Default Quality.720p",
        "Settings.Player Settings.Default Quality.480p",
        "Settings.Player Settings.Default Quality.360p",
        "Settings.Player Settings.Default Quality.240p",
        "Settings.Player Settings.Default Quality.144p",
    ];
    if auto_quality_available {
        keys.push("Settings.Player Settings.Default Quality.Auto");
    }
    keys
}

/// One settings-subpage stack entry. `close_id` stands in for the `close`
/// callback identity the component compares with `===`.
#[derive(Debug, Clone, PartialEq)]
pub struct SubpageEntry {
    pub title: String,
    pub icon: Option<String>,
    pub flush: bool,
    pub close_id: u64,
    pub scroll_top: f64,
}

/// `currentSubpage`: the top of the stack.
pub fn current_subpage(stack: &[SubpageEntry]) -> Option<&SubpageEntry> {
    stack.last()
}

/// What opening a subpage does to the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubpageOpen {
    /// An entry with the same close callback existed; it was updated in
    /// place at this index (title, icon, flush only).
    Updated(usize),
    /// A new entry was pushed; the caller shows it from scroll top 0.
    Pushed,
}

/// The `open` in `provide(settingsSubpageKey, ...)`: re-opening an already
/// open subpage updates its entry instead of stacking a second copy.
pub fn open_subpage(stack: &mut Vec<SubpageEntry>, entry: SubpageEntry) -> SubpageOpen {
    match stack.iter().position(|e| e.close_id == entry.close_id) {
        Some(index) => {
            stack[index].title = entry.title;
            stack[index].icon = entry.icon;
            stack[index].flush = entry.flush;
            SubpageOpen::Updated(index)
        }
        None => {
            stack.push(entry);
            SubpageOpen::Pushed
        }
    }
}

/// The result of `closeSubpagesFrom`: which entries to close (innermost
/// first) and the scroll top to restore.
#[derive(Debug, Clone, PartialEq)]
pub struct SubpageClose {
    /// Close callbacks to invoke, in order.
    pub closing_close_ids: Vec<u64>,
    pub scroll_top: f64,
}

/// `closeSubpagesFrom`: removes the entries from `depth` on and asks them
/// to close, innermost first. `closed_self` skips the entry at `depth`,
/// which is already closing. Out-of-range depths do nothing (`None`).
/// The caller then shows the revealed view at `scroll_top`.
pub fn close_subpages_from(
    stack: &mut Vec<SubpageEntry>,
    depth: i64,
    closed_self: bool,
) -> Option<SubpageClose> {
    if depth < 0 || depth as usize >= stack.len() {
        return None;
    }
    let depth = depth as usize;
    let scroll_top = stack[depth].scroll_top;
    let closing_start = depth + usize::from(closed_self);
    let mut closing_close_ids: Vec<u64> = stack[closing_start..]
        .iter()
        .map(|entry| entry.close_id)
        .collect();
    closing_close_ids.reverse();
    stack.truncate(depth);
    Some(SubpageClose {
        closing_close_ids,
        scroll_top,
    })
}

/// The `close` in `provide(settingsSubpageKey, ...)`: close from the entry
/// with this callback, marking it as already closing.
pub fn close_subpage(stack: &mut Vec<SubpageEntry>, close_id: u64) -> Option<SubpageClose> {
    let index = stack.iter().position(|e| e.close_id == close_id)?;
    close_subpages_from(stack, index as i64, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(close_id: u64, scroll_top: f64) -> SubpageEntry {
        SubpageEntry {
            title: format!("Page {close_id}"),
            icon: None,
            flush: false,
            close_id,
            scroll_top,
        }
    }

    #[test]
    fn steps_depend_on_platform_and_electron() {
        let ids = |steps: Vec<TutorialStep>| steps.iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(
            ids(tutorial_steps(false, false)),
            vec![
                "welcome",
                "preferences",
                "playback",
                "navigation",
                "search",
                "profile"
            ]
        );
        assert_eq!(
            ids(tutorial_steps(true, true)),
            vec![
                "welcome",
                "preferences",
                "platforms",
                "playback",
                "navigation",
                "search",
                "tabs",
                "profile"
            ]
        );
        let steps = tutorial_steps(true, false);
        assert_eq!(steps.last().unwrap().description_key, None);
        assert_eq!(steps[4].targets.len(), 2);
    }

    #[test]
    fn last_step_and_advance() {
        assert!(is_last_step(5, 6));
        assert!(!is_last_step(4, 6));
        assert!(!is_last_step(6, 6));
        assert_eq!(advance_tutorial(4, 6), TutorialAdvance::GoTo(5));
        assert_eq!(advance_tutorial(5, 6), TutorialAdvance::Finish);
        assert_eq!(primary_button_label_key(true), "Tutorial.Finish");
        assert_eq!(primary_button_label_key(false), "Tutorial.Next");
        assert_eq!(primary_button_icon(true), ["fas", "check"]);
        assert_eq!(primary_button_icon(false), ["fas", "arrow-right"]);
    }

    #[test]
    fn quality_options_gain_auto_together() {
        assert_eq!(quality_values(false).len(), 8);
        assert_eq!(quality_values(true).last(), Some(&"auto"));
        assert_eq!(quality_name_keys(false).len(), quality_values(false).len());
        assert_eq!(quality_name_keys(true).len(), quality_values(true).len());
        assert!(quality_name_keys(true).last().unwrap().ends_with(".Auto"));
    }

    #[test]
    fn opening_existing_subpage_updates_in_place() {
        let mut stack = vec![entry(1, 10.0), entry(2, 20.0)];
        let mut reopened = entry(1, 99.0);
        reopened.title = "Renamed".to_string();
        reopened.flush = true;
        assert_eq!(open_subpage(&mut stack, reopened), SubpageOpen::Updated(0));
        assert_eq!(stack.len(), 2);
        assert_eq!(stack[0].title, "Renamed");
        assert!(stack[0].flush);
        // Scroll top is not part of the update.
        assert_eq!(stack[0].scroll_top, 10.0);
        assert_eq!(open_subpage(&mut stack, entry(3, 0.0)), SubpageOpen::Pushed);
        assert_eq!(current_subpage(&stack).unwrap().close_id, 3);
    }

    #[test]
    fn closing_from_depth_closes_innermost_first() {
        let mut stack = vec![entry(1, 10.0), entry(2, 20.0), entry(3, 30.0)];
        let closed = close_subpages_from(&mut stack, 1, false).unwrap();
        assert_eq!(closed.closing_close_ids, vec![3, 2]);
        assert_eq!(closed.scroll_top, 20.0);
        assert_eq!(stack.len(), 1);
    }

    #[test]
    fn closing_self_skips_its_own_callback() {
        let mut stack = vec![entry(1, 10.0), entry(2, 20.0), entry(3, 30.0)];
        let closed = close_subpage(&mut stack, 2).unwrap();
        assert_eq!(closed.closing_close_ids, vec![3]);
        assert_eq!(stack.len(), 1);
        assert_eq!(close_subpage(&mut stack, 99), None);
        assert_eq!(close_subpages_from(&mut stack, -1, false), None);
        assert_eq!(close_subpages_from(&mut stack, 5, false), None);
        assert_eq!(stack.len(), 1);
    }
}
