//! The row metadata of `LayoutSettings.vue`
//! (`src/renderer/components/Settings/Appearance/LayoutSettings.vue`)
//! that `layout_settings` left in the template: each row's section,
//! title and tooltip keys, icon, setting key, change dispatch, and
//! slider value extension, plus the select option icons and the
//! restart prompt's labels. Which rows render is
//! `layout_settings::visible_rows`; the select values and slider
//! bounds are there too.
//!
//! Caller boundary: Vue rendering, i18n translation of the keys,
//! the store getters and dispatch, and the slider and switch
//! components stay with the caller. `None` is an attribute the
//! template does not set on that row.

/// One settings row, in template order within its section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutRow {
    pub key: &'static str,
    /// `"interface"` or `"scrolling"`, the two sections.
    pub section: &'static str,
    pub title_key: &'static str,
    pub tooltip_key: Option<&'static str>,
    pub icon: [&'static str; 2],
    /// The `setting-key` attribute, when the control carries one.
    pub setting_key: Option<&'static str>,
    /// The store action a change dispatches directly, when it does
    /// not go through `useSetting` or the restart prompt instead.
    pub change_action: Option<&'static str>,
    /// A slider's unit suffix (`%` or `px`).
    pub value_extension: Option<&'static str>,
}

const fn row(
    key: &'static str,
    section: &'static str,
    title_key: &'static str,
    icon: &'static str,
) -> LayoutRow {
    LayoutRow {
        key,
        section,
        title_key,
        tooltip_key: None,
        icon: ["fas", icon],
        setting_key: None,
        change_action: None,
        value_extension: None,
    }
}

/// Every row of both sections, in template order. The interface
/// section comes first, then scrolling.
pub const LAYOUT_ROWS: [LayoutRow; 15] = [
    LayoutRow {
        setting_key: Some("capacitorLayoutMode"),
        change_action: Some("updateCapacitorLayoutMode"),
        ..row(
            "capacitorLayoutMode",
            "interface",
            "Settings.General Settings.Mobile Layout.Mobile Layout",
            "smartphone",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.TV Layout"),
        setting_key: Some("tvLayout"),
        ..row(
            "tvLayout",
            "interface",
            "Settings.Theme Settings.TV Layout",
            "tv",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.Use Custom Title Bar"),
        setting_key: Some("customTitleBar"),
        ..row(
            "customTitleBar",
            "interface",
            "Settings.Theme Settings.Use Custom Title Bar",
            "horizontal-tabs",
        )
    },
    LayoutRow {
        value_extension: Some("%"),
        ..row(
            "uiScale",
            "interface",
            "Settings.Theme Settings.UI Scale",
            "magnifying-glass",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.UI Density"),
        setting_key: Some("uiDensity"),
        change_action: Some("updateUiDensity"),
        ..row(
            "uiDensity",
            "interface",
            "Settings.Theme Settings.UI Density.UI Density",
            "density",
        )
    },
    LayoutRow {
        setting_key: Some("uiRoundness"),
        value_extension: Some("%"),
        ..row(
            "uiRoundness",
            "interface",
            "Settings.Theme Settings.UI Roundness",
            "circle",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.Modal Backdrop"),
        setting_key: Some("modalBackdrop"),
        change_action: Some("updateModalBackdrop"),
        ..row(
            "modalBackdrop",
            "interface",
            "Settings.Theme Settings.Modal Backdrop.Modal Backdrop",
            "opacity",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.General Settings.Link Underlines"),
        setting_key: Some("linkUnderline"),
        change_action: Some("updateLinkUnderline"),
        ..row(
            "linkUnderline",
            "interface",
            "Settings.General Settings.Link Underlines.Link Underlines",
            "underline",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.General Settings.Reduced Motion"),
        setting_key: Some("reducedMotion"),
        change_action: Some("updateReducedMotion"),
        ..row(
            "reducedMotion",
            "interface",
            "Settings.General Settings.Reduced Motion.Reduced Motion",
            "pause",
        )
    },
    LayoutRow {
        setting_key: Some("animationSpeed"),
        value_extension: Some("%"),
        ..row(
            "animationSpeed",
            "interface",
            "Settings.Theme Settings.Animation Speed",
            "gauge",
        )
    },
    row(
        "disableSmoothScrolling",
        "scrolling",
        "Settings.Theme Settings.Disable Smooth Scrolling",
        "arrow-down",
    ),
    LayoutRow {
        change_action: Some("updateScrollSpeed"),
        value_extension: Some("%"),
        ..row(
            "scrollSpeed",
            "scrolling",
            "Settings.Theme Settings.Scroll Speed",
            "gauge",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.Always Show Scrollbars"),
        setting_key: Some("alwaysShowScrollbars"),
        ..row(
            "alwaysShowScrollbars",
            "scrolling",
            "Settings.Theme Settings.Always Show Scrollbars",
            "eye",
        )
    },
    LayoutRow {
        tooltip_key: Some("Tooltips.Theme Settings.Click Scrollbar Track to Scroll"),
        setting_key: Some("scrollbarTrackClicks"),
        ..row(
            "scrollbarTrackClicks",
            "scrolling",
            "Settings.Theme Settings.Click Scrollbar Track to Scroll",
            "grip-lines",
        )
    },
    LayoutRow {
        change_action: Some("updateScrollbarThumbWidth"),
        value_extension: Some("px"),
        ..row(
            "scrollbarThumbWidth",
            "scrolling",
            "Settings.Theme Settings.Scrollbar Width",
            "right-left",
        )
    },
];

/// The section title keys, in template order.
pub const SECTION_TITLE_KEYS: [(&str, &str); 2] = [
    ("interface", "Settings.Theme Settings.Sections.Interface"),
    ("scrolling", "Settings.Theme Settings.Sections.Scrolling"),
];

/// One row by its setting key, or `None` for an unknown key.
pub fn layout_row(key: &str) -> Option<&'static LayoutRow> {
    LAYOUT_ROWS.iter().find(|row| row.key == key)
}

/// The rows of one section, in template order.
pub fn rows_in_section(section: &str) -> Vec<&'static LayoutRow> {
    LAYOUT_ROWS
        .iter()
        .filter(|row| row.section == section)
        .collect()
}

/// The option icons of the selects that carry them, in the order of
/// their values in `layout_settings`. Other rows have none.
pub fn option_icons(key: &str) -> Option<&'static [[&'static str; 2]]> {
    match key {
        "capacitorLayoutMode" => {
            Some(&[["fas", "devices"], ["fas", "smartphone"], ["fas", "tablet"]])
        }
        "modalBackdrop" => Some(&[["fas", "blur"], ["fas", "circle-half-stroke"]]),
        "linkUnderline" => Some(&[
            ["fas", "arrow-pointer"],
            ["fas", "font"],
            ["fas", "underline"],
        ]),
        _ => None,
    }
}

/// The restart prompt's label, explanation, and option icons; its
/// values and name keys are `layout_settings::RESTART_PROMPT_OPTIONS`.
pub const RESTART_PROMPT_LABEL_KEY: &str = "Settings.Restart Required";
pub const RESTART_PROMPT_EXTRA_LABEL_KEY: &str =
    "Settings['The app needs to restart for changes to take effect. Restart and apply change?']";
pub const RESTART_PROMPT_OPTION_ICONS: [[&str; 2]; 2] =
    [["fas", "arrows-rotate"], ["fas", "xmark"]];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_hold_their_rows_in_template_order() {
        let interface: Vec<&str> = rows_in_section("interface")
            .iter()
            .map(|row| row.key)
            .collect();
        assert_eq!(
            interface,
            [
                "capacitorLayoutMode",
                "tvLayout",
                "customTitleBar",
                "uiScale",
                "uiDensity",
                "uiRoundness",
                "modalBackdrop",
                "linkUnderline",
                "reducedMotion",
                "animationSpeed",
            ]
        );
        let scrolling: Vec<&str> = rows_in_section("scrolling")
            .iter()
            .map(|row| row.key)
            .collect();
        assert_eq!(
            scrolling,
            [
                "disableSmoothScrolling",
                "scrollSpeed",
                "alwaysShowScrollbars",
                "scrollbarTrackClicks",
                "scrollbarThumbWidth",
            ]
        );
        assert!(rows_in_section("unknown").is_empty());
        assert_eq!(SECTION_TITLE_KEYS.len(), 2);
    }

    #[test]
    fn a_row_carries_its_title_icon_and_wiring() {
        let row = layout_row("modalBackdrop").unwrap();
        assert_eq!(row.icon, ["fas", "opacity"]);
        assert_eq!(row.setting_key, Some("modalBackdrop"));
        assert_eq!(row.change_action, Some("updateModalBackdrop"));
        assert_eq!(row.value_extension, None);
        assert_eq!(layout_row("nope"), None);
    }

    #[test]
    fn sliders_carry_their_unit_and_restart_rows_no_action() {
        assert_eq!(layout_row("uiScale").unwrap().value_extension, Some("%"));
        assert_eq!(
            layout_row("scrollbarThumbWidth").unwrap().value_extension,
            Some("px")
        );
        // The restart-prompt switches dispatch only after the prompt
        // is answered, so the template sets no change action; the
        // smooth-scrolling switch does not even carry a setting key.
        assert_eq!(layout_row("customTitleBar").unwrap().change_action, None);
        let smooth = layout_row("disableSmoothScrolling").unwrap();
        assert_eq!(smooth.change_action, None);
        assert_eq!(smooth.setting_key, None);
    }

    #[test]
    fn only_three_selects_carry_option_icons() {
        assert_eq!(option_icons("capacitorLayoutMode").unwrap().len(), 3);
        assert_eq!(option_icons("modalBackdrop").unwrap().len(), 2);
        assert_eq!(
            option_icons("linkUnderline").unwrap()[0],
            ["fas", "arrow-pointer"]
        );
        assert_eq!(option_icons("uiDensity"), None);
        assert_eq!(option_icons(""), None);
    }

    #[test]
    fn the_restart_prompt_labels_and_icons() {
        assert_eq!(RESTART_PROMPT_LABEL_KEY, "Settings.Restart Required");
        assert!(RESTART_PROMPT_EXTRA_LABEL_KEY.contains("Restart and apply change?"));
        assert_eq!(RESTART_PROMPT_OPTION_ICONS[0], ["fas", "arrows-rotate"]);
        assert_eq!(RESTART_PROMPT_OPTION_ICONS[1], ["fas", "xmark"]);
    }
}
