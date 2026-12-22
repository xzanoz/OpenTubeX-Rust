//! Port of the pure logic of
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/SubscriptionTabsPreview.vue`:
//! the inert preview of the subscriptions tab bar in the interface
//! customizer.
//!
//! Caller boundary: the caller owns Vue and i18n. It supplies the visible
//! tab ids in order (from `useVisibleSubscriptionTabs`), localizes each
//! tab's `label_key`, and renders the preview, which is `aria-hidden` and
//! `inert`, with the placeholder cards. The tab definitions mirror
//! `SUBSCRIPTION_TAB_DEFINITIONS` in `src/renderer/helpers/subscriptionTabs.js`.

/// Classes on the preview root.
pub const ROOT_CLASS: &str = "subscriptionTabsPreview";

/// The preview is decorative: hidden from assistive technology and inert.
pub const ARIA_HIDDEN: bool = true;
pub const INERT: bool = true;

/// Icon beside the preview title.
pub const TITLE_ICON: [&str; 2] = ["fas", "subscriptions"];

/// i18n key of the preview title.
pub const TITLE_KEY: &str = "Subscriptions.Subscriptions";

/// Placeholder video cards under the tab bar (`v-for="card in 6"`).
pub const PREVIEW_CARD_COUNT: usize = 6;

/// Preview tab buttons are not focusable.
pub const TAB_INDEX: i32 = -1;

/// Below this container width only the selected tab keeps its label, like
/// the page's compact tabs.
pub const LABEL_HIDE_BELOW_PX: u32 = 640;

/// One tab definition: `(id, labelKey, icon)`, in default order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
}

pub const SUBSCRIPTION_TAB_DEFINITIONS: [TabDefinition; 7] = [
    TabDefinition {
        id: "videos",
        label_key: "Global.Videos",
        icon: ["fa", "video"],
    },
    TabDefinition {
        id: "shorts",
        label_key: "Global.Shorts",
        icon: ["fa", "clapperboard"],
    },
    TabDefinition {
        id: "live",
        label_key: "Global.Live",
        icon: ["fa", "tower-broadcast"],
    },
    TabDefinition {
        id: "community",
        label_key: "Global.Posts",
        icon: ["fa", "message"],
    },
    TabDefinition {
        id: "new",
        label_key: "Global.New",
        icon: ["fa", "fire"],
    },
    TabDefinition {
        id: "platforms",
        label_key: "Subscriptions.Platforms.Tab",
        icon: ["fas", "globe"],
    },
    TabDefinition {
        id: "feeds",
        label_key: "Subscriptions.RSS Feeds.Tab",
        icon: ["fas", "rss"],
    },
];

/// One rendered preview tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewTab {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    /// `aria-selected`: only the first tab is selected in the preview.
    pub aria_selected: bool,
    /// `data-preview-subscription-tab` attribute value.
    pub data_preview_subscription_tab: &'static str,
}

/// The `tabs` computed: each visible id joined with its definition, in the
/// visible order. Duplicate ids stay duplicated, as the original `map`
/// keeps them. An unknown id makes the original throw reading `labelKey`
/// of `undefined`; here the whole lookup is `None`.
pub fn preview_tabs(visible_ids: &[&str]) -> Option<Vec<PreviewTab>> {
    visible_ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            SUBSCRIPTION_TAB_DEFINITIONS
                .iter()
                .find(|definition| definition.id == *id)
                .map(|definition| PreviewTab {
                    id: definition.id,
                    label_key: definition.label_key,
                    icon: definition.icon,
                    aria_selected: index == 0,
                    data_preview_subscription_tab: definition.id,
                })
        })
        .collect()
}

/// Whether a tab label shows at a container width: labels of unselected
/// tabs hide below [`LABEL_HIDE_BELOW_PX`], the selected one always shows.
pub fn label_visible(container_width_px: u32, aria_selected: bool) -> bool {
    aria_selected || container_width_px >= LABEL_HIDE_BELOW_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_follow_visible_order_with_first_selected() {
        let tabs = preview_tabs(&["live", "videos", "feeds"]).unwrap();
        let ids: Vec<&str> = tabs.iter().map(|tab| tab.id).collect();
        assert_eq!(ids, ["live", "videos", "feeds"]);
        assert!(tabs[0].aria_selected);
        assert!(!tabs[1].aria_selected);
        assert!(!tabs[2].aria_selected);
        assert_eq!(tabs[0].label_key, "Global.Live");
        assert_eq!(tabs[0].icon, ["fa", "tower-broadcast"]);
        assert_eq!(tabs[2].data_preview_subscription_tab, "feeds");
    }

    #[test]
    fn empty_visible_list_has_no_tabs() {
        assert_eq!(preview_tabs(&[]), Some(Vec::new()));
    }

    #[test]
    fn unknown_id_fails_the_whole_lookup() {
        assert_eq!(preview_tabs(&["videos", "nope"]), None);
        assert_eq!(preview_tabs(&[""]), None);
        // Ids are case-sensitive, like the original Map lookup.
        assert_eq!(preview_tabs(&["Videos"]), None);
    }

    #[test]
    fn duplicate_ids_are_kept() {
        let tabs = preview_tabs(&["shorts", "shorts"]).unwrap();
        assert_eq!(tabs.len(), 2);
        assert!(tabs[0].aria_selected);
        assert!(!tabs[1].aria_selected);
    }

    #[test]
    fn every_definition_resolves() {
        let ids: Vec<&str> = SUBSCRIPTION_TAB_DEFINITIONS
            .iter()
            .map(|definition| definition.id)
            .collect();
        let tabs = preview_tabs(&ids).unwrap();
        assert_eq!(tabs.len(), SUBSCRIPTION_TAB_DEFINITIONS.len());
    }

    #[test]
    fn labels_hide_below_breakpoint_except_selected() {
        assert!(label_visible(639, true));
        assert!(!label_visible(639, false));
        assert!(label_visible(640, false));
        assert!(label_visible(0, true));
        assert!(!label_visible(0, false));
    }
}
