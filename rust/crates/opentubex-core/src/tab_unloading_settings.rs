//! Port of the pure settings logic of
//! `src/renderer/components/Settings/General/TabUnloadingSettings.vue`.
//! There is no JavaScript unit test for this component; the tests below
//! cover the branches of its template.
//!
//! The caller owns Vue, localization, the store, and the setting
//! components: it renders the rows described here and dispatches the
//! returned action names with the value the select emitted.

/// Translation key of the section and switch title.
pub const TITLE_KEY: &str = "Settings.Tab Unloading.Automatically unload tabs";
/// Translation key of the switch description.
pub const SWITCH_DESCRIPTION_KEY: &str = "Settings.Tab Unloading.Automatic unloading help";
/// Translation key of the memory threshold row title and placeholder.
pub const MEMORY_THRESHOLD_KEY: &str = "Settings.Tab Unloading.Memory threshold";
/// Translation key of the memory threshold row description.
pub const MEMORY_THRESHOLD_DESCRIPTION_KEY: &str = "Settings.Tab Unloading.Memory threshold help";
/// Translation key of the tabs-to-unload row title and placeholder.
pub const TAB_PERCENTAGE_KEY: &str = "Settings.Tab Unloading.Tabs to unload";

/// Icon of the section and the switch row.
pub const SECTION_ICON: [&str; 2] = ["fas", "memory"];
/// Icon of the memory threshold row.
pub const MEMORY_THRESHOLD_ICON: [&str; 2] = ["fas", "gauge"];
/// Icon of the tabs-to-unload row.
pub const TAB_PERCENTAGE_ICON: [&str; 2] = ["fas", "horizontal-tabs"];

/// Setting key of the switch row.
pub const SWITCH_SETTING: &str = "autoUnloadTabs";
/// Setting key of the memory threshold select.
pub const MEMORY_THRESHOLD_SETTING: &str = "autoUnloadMemoryThreshold";
/// Setting key of the tabs-to-unload select.
pub const TAB_PERCENTAGE_SETTING: &str = "autoUnloadTabPercentage";

/// Store action dispatched when the memory threshold changes.
pub const MEMORY_THRESHOLD_ACTION: &str = "updateAutoUnloadMemoryThreshold";
/// Store action dispatched when the tabs-to-unload percentage changes.
pub const TAB_PERCENTAGE_ACTION: &str = "updateAutoUnloadTabPercentage";

/// One select option: the numeric value and its percent label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PercentOption {
    pub value: u32,
    pub name: &'static str,
}

/// The memory threshold options, in template order.
pub const MEMORY_THRESHOLD_OPTIONS: [PercentOption; 9] = [
    PercentOption {
        value: 10,
        name: "10%",
    },
    PercentOption {
        value: 20,
        name: "20%",
    },
    PercentOption {
        value: 30,
        name: "30%",
    },
    PercentOption {
        value: 40,
        name: "40%",
    },
    PercentOption {
        value: 50,
        name: "50%",
    },
    PercentOption {
        value: 60,
        name: "60%",
    },
    PercentOption {
        value: 70,
        name: "70%",
    },
    PercentOption {
        value: 80,
        name: "80%",
    },
    PercentOption {
        value: 90,
        name: "90%",
    },
];

/// The tabs-to-unload options, in template order.
pub const TAB_PERCENTAGE_OPTIONS: [PercentOption; 5] = [
    PercentOption {
        value: 10,
        name: "10%",
    },
    PercentOption {
        value: 25,
        name: "25%",
    },
    PercentOption {
        value: 50,
        name: "50%",
    },
    PercentOption {
        value: 75,
        name: "75%",
    },
    PercentOption {
        value: 100,
        name: "100%",
    },
];

/// Which rows the section renders. The switch row always renders;
/// both selects render only while automatic unloading is on, exactly
/// the template's two `v-if="store.getters.getAutoUnloadTabs"` checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabUnloadingRows {
    pub switch: bool,
    pub memory_threshold: bool,
    pub tab_percentage: bool,
}

pub fn rows(auto_unload_tabs: bool) -> TabUnloadingRows {
    TabUnloadingRows {
        switch: true,
        memory_threshold: auto_unload_tabs,
        tab_percentage: auto_unload_tabs,
    }
}

/// Index of the option matching a stored value, by the strict
/// equality the select applies. JavaScript numbers are doubles, so
/// `10.0` matches the `10` option while `10.5`, `NaN`, and values
/// outside the list match nothing.
pub fn selected_index(options: &[PercentOption], value: f64) -> Option<usize> {
    options
        .iter()
        .position(|option| f64::from(option.value) == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_hide_while_unloading_is_off() {
        assert_eq!(
            rows(false),
            TabUnloadingRows {
                switch: true,
                memory_threshold: false,
                tab_percentage: false,
            }
        );
    }

    #[test]
    fn selects_show_while_unloading_is_on() {
        assert_eq!(
            rows(true),
            TabUnloadingRows {
                switch: true,
                memory_threshold: true,
                tab_percentage: true,
            }
        );
    }

    #[test]
    fn memory_threshold_options_match_the_template() {
        let values: Vec<u32> = MEMORY_THRESHOLD_OPTIONS.iter().map(|o| o.value).collect();
        assert_eq!(values, [10, 20, 30, 40, 50, 60, 70, 80, 90]);
        assert_eq!(MEMORY_THRESHOLD_OPTIONS[0].name, "10%");
        assert_eq!(MEMORY_THRESHOLD_OPTIONS[8].name, "90%");
    }

    #[test]
    fn tab_percentage_options_match_the_template() {
        let values: Vec<u32> = TAB_PERCENTAGE_OPTIONS.iter().map(|o| o.value).collect();
        assert_eq!(values, [10, 25, 50, 75, 100]);
        assert_eq!(TAB_PERCENTAGE_OPTIONS[4].name, "100%");
    }

    #[test]
    fn option_names_are_the_value_with_a_percent_sign() {
        for option in MEMORY_THRESHOLD_OPTIONS
            .iter()
            .chain(TAB_PERCENTAGE_OPTIONS.iter())
        {
            assert_eq!(option.name, format!("{}%", option.value));
        }
    }

    #[test]
    fn selected_index_matches_exact_values() {
        assert_eq!(selected_index(&MEMORY_THRESHOLD_OPTIONS, 10.0), Some(0));
        assert_eq!(selected_index(&MEMORY_THRESHOLD_OPTIONS, 90.0), Some(8));
        assert_eq!(selected_index(&TAB_PERCENTAGE_OPTIONS, 25.0), Some(1));
        assert_eq!(selected_index(&TAB_PERCENTAGE_OPTIONS, 100.0), Some(4));
    }

    #[test]
    fn selected_index_rejects_unlisted_and_fractional_values() {
        // 25 is a tab percentage but not a memory threshold.
        assert_eq!(selected_index(&MEMORY_THRESHOLD_OPTIONS, 25.0), None);
        assert_eq!(selected_index(&TAB_PERCENTAGE_OPTIONS, 10.5), None);
        assert_eq!(selected_index(&TAB_PERCENTAGE_OPTIONS, 0.0), None);
        assert_eq!(selected_index(&TAB_PERCENTAGE_OPTIONS, -10.0), None);
    }

    #[test]
    fn selected_index_rejects_nan_and_infinity() {
        assert_eq!(selected_index(&MEMORY_THRESHOLD_OPTIONS, f64::NAN), None);
        assert_eq!(
            selected_index(&MEMORY_THRESHOLD_OPTIONS, f64::INFINITY),
            None
        );
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(SECTION_ICON, ["fas", "memory"]);
        assert_eq!(MEMORY_THRESHOLD_ICON, ["fas", "gauge"]);
        assert_eq!(TAB_PERCENTAGE_ICON, ["fas", "horizontal-tabs"]);
        assert_eq!(SWITCH_SETTING, "autoUnloadTabs");
        assert_eq!(MEMORY_THRESHOLD_ACTION, "updateAutoUnloadMemoryThreshold");
        assert_eq!(TAB_PERCENTAGE_ACTION, "updateAutoUnloadTabPercentage");
    }
}
