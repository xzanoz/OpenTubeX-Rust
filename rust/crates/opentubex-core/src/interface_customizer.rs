//! Port of `src/renderer/components/Settings/Appearance/InterfaceCustomizer/InterfaceCustomizer.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the launcher, subpage, tabs, previews,
//! and editors, the store, translation, the phone-layout and
//! mobile-navigation media queries, and scroll restoration stay with
//! the caller, which passes their verdicts in. Label fields carry
//! translation keys, not translated text. There is no JavaScript unit
//! test for this component; the tests below follow the source
//! branches.

use std::collections::HashMap;

/// The editor ids the `tabIds` prop accepts, in definition order.
pub const VALID_TAB_IDS: [&str; 6] = [
    "navigation",
    "quickSettings",
    "subscriptionTabs",
    "controlBar",
    "fullscreenActions",
    "miniPlayer",
];
/// Default `description`.
pub const DEFAULT_DESCRIPTION: &str = "";
/// The launcher starts closed.
pub const DEFAULT_OPEN: bool = false;
/// Media query for the side navigation switching to the bottom bar.
pub const MOBILE_NAVIGATION_QUERY: &str = "(max-width: 680px)";
/// Translation key for the preview region's label.
pub const PREVIEW_LABEL_KEY: &str = "Settings.Interface Customizer.Preview";

/// The `tabIds` prop validator: at least one id, and every id known.
/// Duplicates pass; the tab list itself is built from the
/// definitions, so a repeated id still shows one tab.
pub fn valid_tab_ids(tab_ids: &[&str]) -> bool {
    !tab_ids.is_empty() && tab_ids.iter().all(|id| VALID_TAB_IDS.contains(id))
}

/// The id prefix from Vue's `useId()`, with every `:` removed:
/// `interface-customizer-<id>`.
pub fn id_prefix(use_id: &str) -> String {
    format!("interface-customizer-{}", use_id.replace(':', ""))
}

/// The tab button's DOM id.
pub fn tab_dom_id(prefix: &str, tab_id: &str) -> String {
    format!("{prefix}-tab-{tab_id}")
}

/// The panel's DOM id.
pub fn panel_dom_id(prefix: &str) -> String {
    format!("{prefix}-panel")
}

/// A preview mode button's DOM id.
pub fn preview_mode_dom_id(prefix: &str, mode_id: &str) -> String {
    format!("{prefix}-preview-mode-{mode_id}")
}

/// The preview stage's DOM id.
pub fn preview_dom_id(prefix: &str) -> String {
    format!("{prefix}-preview")
}

/// Whether a subscription tab definition survives the build's
/// capabilities: builds without yt-dlp have neither RSS feeds nor
/// channels on other platforms.
pub fn subscription_tab_definition_kept(
    tab_id: &str,
    supports_yt_dlp: bool,
    supports_platform_follows: bool,
) -> bool {
    (tab_id != "feeds" || supports_yt_dlp) && (tab_id != "platforms" || supports_platform_follows)
}

/// The subscription tab definitions a build offers, order kept.
pub fn subscription_tab_definitions<'a>(
    definition_ids: &[&'a str],
    supports_yt_dlp: bool,
    supports_platform_follows: bool,
) -> Vec<&'a str> {
    definition_ids
        .iter()
        .copied()
        .filter(|id| {
            subscription_tab_definition_kept(id, supports_yt_dlp, supports_platform_follows)
        })
        .collect()
}

/// The defined subscription tabs that are currently hidden, in
/// definition order.
pub fn hidden_subscription_tabs<'a>(
    definition_ids: &[&'a str],
    visible_tab_ids: &[&str],
) -> Vec<&'a str> {
    definition_ids
        .iter()
        .copied()
        .filter(|id| !visible_tab_ids.contains(id))
        .collect()
}

/// One preview mode of a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewMode {
    pub id: &'static str,
    pub icon: [&'static str; 2],
    pub label_key: &'static str,
}

/// Where a tab's synced-setting indicator points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncKey {
    /// No sync toggle: each device keeps its own.
    None,
    /// One setting key for the whole tab.
    Single(&'static str),
    /// A setting key per preview mode, keyed by mode id.
    PerPreviewMode {
        desktop: &'static str,
        mobile: &'static str,
    },
}

/// One customizer tab as the component builds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: &'static str,
    pub icon: [&'static str; 2],
    pub label_key: &'static str,
    pub sync_key: SyncKey,
    pub preview_modes: Vec<PreviewMode>,
    pub default_preview_mode: Option<&'static str>,
}

/// The environment verdicts the tab list is built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabEnvironment {
    /// Phone layout: the control bar preview gains a player-menu
    /// state. Outside it, the playing preview shows the menu open.
    pub uses_phone_layout: bool,
    /// The app currently uses the mobile (bottom bar) navigation.
    pub uses_mobile_navigation: bool,
    /// Capacitor build: the mini player shown is the mobile one.
    pub is_capacitor: bool,
}

const PLAYING_MODE: PreviewMode = PreviewMode {
    id: "window",
    icon: ["fas", "play"],
    label_key: "Settings.Interface Customizer.Playing",
};
const MENU_MODE: PreviewMode = PreviewMode {
    id: "menu",
    icon: ["fas", "gear"],
    label_key: "Settings.Interface Customizer.Player Menu",
};
const FULLSCREEN_MODE: PreviewMode = PreviewMode {
    id: "fullscreen",
    icon: ["fas", "expand"],
    label_key: "Settings.Interface Customizer.Fullscreen",
};
const DESKTOP_MODE: PreviewMode = PreviewMode {
    id: "desktop",
    icon: ["fas", "display"],
    label_key: "Settings.Interface Customizer.Desktop",
};
const MOBILE_MODE: PreviewMode = PreviewMode {
    id: "mobile",
    icon: ["fas", "smartphone"],
    label_key: "Settings.Interface Customizer.Mobile",
};

/// The tabs a launcher opens: the definitions whose id the launcher
/// asked for, in definition order, whatever order `tab_ids` used.
pub fn build_tabs(tab_ids: &[&str], environment: TabEnvironment) -> Vec<Tab> {
    let mut playing_modes = vec![PLAYING_MODE];
    if environment.uses_phone_layout {
        playing_modes.push(MENU_MODE);
    }
    let definitions = vec![
        Tab {
            id: "navigation",
            icon: ["fas", "bars"],
            label_key: "Settings.General Settings.Navigation.Navigation",
            sync_key: SyncKey::Single("navigationItems"),
            preview_modes: vec![DESKTOP_MODE, MOBILE_MODE],
            // Start with the layout the app is currently using.
            default_preview_mode: Some(if environment.uses_mobile_navigation {
                "mobile"
            } else {
                "desktop"
            }),
        },
        Tab {
            id: "quickSettings",
            icon: ["fas", "sliders"],
            label_key: "Settings.Quick Settings.Quick Settings",
            sync_key: SyncKey::Single("quickSettings"),
            preview_modes: Vec::new(),
            default_preview_mode: None,
        },
        Tab {
            id: "subscriptionTabs",
            icon: ["fas", "subscriptions"],
            // The short page name keeps the narrow tab row on one line.
            label_key: "Subscriptions.Subscriptions",
            sync_key: SyncKey::Single("subscriptionTabs"),
            preview_modes: Vec::new(),
            default_preview_mode: None,
        },
        Tab {
            id: "controlBar",
            icon: ["fas", "control-bar"],
            label_key: "Settings.Control Bar.Title",
            // Each device keeps its own control bar, so no sync toggle.
            sync_key: SyncKey::None,
            // Buttons removed from the control bar move into the menu.
            preview_modes: playing_modes,
            default_preview_mode: None,
        },
        Tab {
            id: "fullscreenActions",
            icon: ["fas", "expand"],
            label_key: "Settings.Fullscreen Actions.Title",
            sync_key: SyncKey::Single("fullscreenActions"),
            preview_modes: vec![FULLSCREEN_MODE],
            default_preview_mode: None,
        },
        Tab {
            id: "miniPlayer",
            icon: ["fas", "picture-in-picture"],
            label_key: "Settings.Mini Player Controls.Title",
            // The desktop and mobile mini players keep their own.
            sync_key: SyncKey::PerPreviewMode {
                desktop: "floatingMiniPlayerControls",
                mobile: "phoneMiniPlayerControls",
            },
            preview_modes: vec![DESKTOP_MODE, MOBILE_MODE],
            // Start with the mini player this device shows.
            default_preview_mode: Some(if environment.is_capacitor {
                "mobile"
            } else {
                "desktop"
            }),
        },
    ];
    definitions
        .into_iter()
        .filter(|tab| tab_ids.contains(&tab.id))
        .collect()
}

/// A customizer with one tab shows it without a tab bar.
pub fn has_tabs(tabs: &[Tab]) -> bool {
    tabs.len() > 1
}

/// The active tab id: the selected one while it is still offered,
/// else the first tab. The prop validator guarantees a tab exists;
/// with none, this is `None` where the source would throw.
pub fn active_tab_id<'a>(tabs: &'a [Tab], selected_tab_id: Option<&str>) -> Option<&'a str> {
    match selected_tab_id {
        Some(selected) if tabs.iter().any(|tab| tab.id == selected) => {
            tabs.iter().find(|tab| tab.id == selected).map(|tab| tab.id)
        }
        _ => tabs.first().map(|tab| tab.id),
    }
}

/// The active tab, by the same rule as [`active_tab_id`].
pub fn active_tab<'a>(tabs: &'a [Tab], selected_tab_id: Option<&str>) -> Option<&'a Tab> {
    let id = active_tab_id(tabs, selected_tab_id)?;
    tabs.iter().find(|tab| tab.id == id)
}

/// The preview mode a tab shows: the one last chosen for it while it
/// still exists, else the tab's default, else its first mode. A tab
/// with no modes has none. The default is returned as declared, even
/// if it were not among the modes, matching the source's `??`.
pub fn active_preview_mode<'a>(tab: &'a Tab, remembered: Option<&str>) -> Option<&'a str> {
    if let Some(mode) = remembered.and_then(|id| tab.preview_modes.iter().find(|m| m.id == id)) {
        return Some(mode.id);
    }
    tab.default_preview_mode
        .or_else(|| tab.preview_modes.first().map(|mode| mode.id))
}

/// Whether the preview mode tab bar shows: only with more than one
/// mode to switch between.
pub fn has_preview_modes(tab: &Tab) -> bool {
    tab.preview_modes.len() > 1
}

/// The synced-setting key the indicator shows for the active tab and
/// preview mode. A per-mode key looked up by an unknown or absent
/// mode is `None`, the source's `undefined`.
pub fn active_sync_key(tab: &Tab, preview_mode: Option<&str>) -> Option<&'static str> {
    match tab.sync_key {
        SyncKey::None => None,
        SyncKey::Single(key) => Some(key),
        SyncKey::PerPreviewMode { desktop, mobile } => match preview_mode {
            Some("desktop") => Some(desktop),
            Some("mobile") => Some(mobile),
            _ => None,
        },
    }
}

/// Which preview the stage renders for a tab. Every tab that is not
/// named falls through to the player preview; only the control bar
/// opens its menu there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewKind {
    Navigation,
    QuickSettings,
    SubscriptionTabs,
    MiniPlayer,
    Player { menu: bool },
}

/// The preview kind for a tab id.
pub fn preview_kind(tab_id: &str) -> PreviewKind {
    match tab_id {
        "navigation" => PreviewKind::Navigation,
        "quickSettings" => PreviewKind::QuickSettings,
        "subscriptionTabs" => PreviewKind::SubscriptionTabs,
        "miniPlayer" => PreviewKind::MiniPlayer,
        other => PreviewKind::Player {
            menu: other == "controlBar",
        },
    }
}

/// Which editor the panel renders for a tab. Every tab that is not
/// named falls through to the fullscreen-actions editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorKind {
    Navigation,
    QuickSettings,
    SubscriptionTabs,
    ControlBar,
    MiniPlayer,
    FullscreenActions,
}

/// The editor kind for a tab id.
pub fn editor_kind(tab_id: &str) -> EditorKind {
    match tab_id {
        "navigation" => EditorKind::Navigation,
        "quickSettings" => EditorKind::QuickSettings,
        "subscriptionTabs" => EditorKind::SubscriptionTabs,
        "controlBar" => EditorKind::ControlBar,
        "miniPlayer" => EditorKind::MiniPlayer,
        _ => EditorKind::FullscreenActions,
    }
}

/// The hint above the mini player editor, by preview layout. Any
/// mode that is not `mobile` gets the desktop hint.
pub fn mini_player_hint_key(preview_mode: Option<&str>) -> &'static str {
    if preview_mode == Some("mobile") {
        "Settings.Mini Player Controls.Mobile Hint"
    } else {
        "Settings.Mini Player Controls.Desktop Hint"
    }
}

/// The hint above the subscription tabs editor.
pub const SUBSCRIPTION_TABS_HINT_KEY: &str = "Settings.Subscription Tabs.Hint";
/// The hint above the fullscreen actions editor.
pub const FULLSCREEN_ACTIONS_HINT_KEY: &str = "Settings.Fullscreen Actions.Availability Hint";

/// The remembered per-tab state: preview mode last chosen, and the
/// editor scroll position each tab was left at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomizerState {
    pub selected_tab_id: Option<String>,
    pub preview_modes: HashMap<String, String>,
    pub editor_scroll_tops: HashMap<String, f64>,
}

/// What selecting a tab decides. Selecting the active tab is a no-op
/// in the source and yields `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectTabPlan {
    /// Scroll position to restore for the incoming tab: where it was
    /// left, or `0` the first time.
    pub restore_scroll_top: f64,
}

impl CustomizerState {
    /// Select a tab, remembering the outgoing tab's editor scroll
    /// position when its scroller exists (`current_scroll_top`).
    /// The caller restores and clamps the incoming position after
    /// the next render.
    pub fn select_tab(
        &mut self,
        active_tab_id: &str,
        tab_id: &str,
        current_scroll_top: Option<f64>,
    ) -> Option<SelectTabPlan> {
        if tab_id == active_tab_id {
            return None;
        }
        if let Some(scroll_top) = current_scroll_top {
            self.editor_scroll_tops
                .insert(active_tab_id.to_string(), scroll_top);
        }
        self.selected_tab_id = Some(tab_id.to_string());
        Some(SelectTabPlan {
            restore_scroll_top: self.editor_scroll_tops.get(tab_id).copied().unwrap_or(0.0),
        })
    }

    /// Remember the preview mode chosen for the active tab.
    pub fn select_preview_mode(&mut self, active_tab_id: &str, mode_id: &str) {
        self.preview_modes
            .insert(active_tab_id.to_string(), mode_id.to_string());
    }

    /// The preview mode remembered for a tab, if any.
    pub fn remembered_preview_mode(&self, tab_id: &str) -> Option<&str> {
        self.preview_modes.get(tab_id).map(String::as_str)
    }
}

/// The index a tablist key press moves selection to, or `None` for a
/// key the handler ignores. Arrow keys wrap, honoring RTL direction;
/// `Home` and `End` jump to the ends. A selected id that is not in
/// the list keeps the source's `-1` index arithmetic. An empty list
/// yields `None`, where the source's modulo would produce `NaN` and
/// throw on selection.
pub fn tab_keydown_next_index(
    item_ids: &[&str],
    selected_id: Option<&str>,
    key: &str,
    rtl: bool,
) -> Option<usize> {
    if item_ids.is_empty() {
        return None;
    }
    let index = selected_id
        .and_then(|id| item_ids.iter().position(|item| *item == id))
        .map_or(-1, |position| position as i64);
    let len = item_ids.len() as i64;
    let next = match key {
        "ArrowLeft" => (index + if rtl { 1 } else { -1 } + len).rem_euclid(len),
        "ArrowRight" => (index + if rtl { -1 } else { 1 } + len).rem_euclid(len),
        "Home" => 0,
        "End" => len - 1,
        _ => return None,
    };
    Some(next as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment() -> TabEnvironment {
        TabEnvironment {
            uses_phone_layout: false,
            uses_mobile_navigation: false,
            is_capacitor: false,
        }
    }

    #[test]
    fn tab_id_validator() {
        assert!(valid_tab_ids(&["navigation"]));
        assert!(valid_tab_ids(&VALID_TAB_IDS));
        // Duplicates pass the validator.
        assert!(valid_tab_ids(&["navigation", "navigation"]));
        assert!(!valid_tab_ids(&[]));
        assert!(!valid_tab_ids(&["navigation", "bogus"]));
        assert!(!valid_tab_ids(&["Navigation"]));
    }

    #[test]
    fn dom_ids_strip_use_id_colons() {
        let prefix = id_prefix(":r0:");
        assert_eq!(prefix, "interface-customizer-r0");
        assert_eq!(
            tab_dom_id(&prefix, "navigation"),
            "interface-customizer-r0-tab-navigation"
        );
        assert_eq!(panel_dom_id(&prefix), "interface-customizer-r0-panel");
        assert_eq!(
            preview_mode_dom_id(&prefix, "desktop"),
            "interface-customizer-r0-preview-mode-desktop"
        );
        assert_eq!(preview_dom_id(&prefix), "interface-customizer-r0-preview");
        assert_eq!(id_prefix("plain"), "interface-customizer-plain");
    }

    #[test]
    fn subscription_definitions_follow_build_capabilities() {
        let definitions = ["videos", "feeds", "platforms", "playlists"];
        assert_eq!(
            subscription_tab_definitions(&definitions, true, true),
            definitions
        );
        assert_eq!(
            subscription_tab_definitions(&definitions, false, true),
            ["videos", "platforms", "playlists"]
        );
        assert_eq!(
            subscription_tab_definitions(&definitions, true, false),
            ["videos", "feeds", "playlists"]
        );
        assert_eq!(
            subscription_tab_definitions(&definitions, false, false),
            ["videos", "playlists"]
        );
    }

    #[test]
    fn hidden_subscription_tabs_keep_definition_order() {
        assert_eq!(
            hidden_subscription_tabs(&["videos", "feeds", "playlists"], &["playlists"]),
            ["videos", "feeds"]
        );
        assert!(hidden_subscription_tabs(&["videos"], &["videos", "extra"]).is_empty());
        assert_eq!(hidden_subscription_tabs(&["videos"], &[]), ["videos"]);
    }

    #[test]
    fn tabs_follow_definition_order_not_prop_order() {
        let tabs = build_tabs(&["miniPlayer", "navigation"], environment());
        let ids: Vec<&str> = tabs.iter().map(|tab| tab.id).collect();
        assert_eq!(ids, ["navigation", "miniPlayer"]);
        assert!(has_tabs(&tabs));
        let single = build_tabs(&["navigation"], environment());
        assert!(!has_tabs(&single));
        // A repeated id still builds one tab.
        assert_eq!(
            build_tabs(&["navigation", "navigation"], environment()).len(),
            1
        );
        assert!(build_tabs(&["bogus"], environment()).is_empty());
    }

    #[test]
    fn tab_definitions_carry_icons_labels_and_sync_keys() {
        let tabs = build_tabs(&VALID_TAB_IDS, environment());
        assert_eq!(tabs.len(), 6);
        assert_eq!(tabs[0].icon, ["fas", "bars"]);
        assert_eq!(tabs[1].sync_key, SyncKey::Single("quickSettings"));
        assert_eq!(tabs[2].label_key, "Subscriptions.Subscriptions");
        assert_eq!(tabs[3].sync_key, SyncKey::None);
        assert_eq!(tabs[4].preview_modes[0].id, "fullscreen");
        assert_eq!(
            tabs[5].sync_key,
            SyncKey::PerPreviewMode {
                desktop: "floatingMiniPlayerControls",
                mobile: "phoneMiniPlayerControls",
            }
        );
        assert!(tabs[1].preview_modes.is_empty());
        assert!(tabs[2].preview_modes.is_empty());
    }

    #[test]
    fn control_bar_menu_mode_only_in_phone_layout() {
        let desktop = build_tabs(&["controlBar"], environment());
        let modes: Vec<&str> = desktop[0].preview_modes.iter().map(|m| m.id).collect();
        assert_eq!(modes, ["window"]);
        assert!(!has_preview_modes(&desktop[0]));

        let phone = build_tabs(
            &["controlBar"],
            TabEnvironment {
                uses_phone_layout: true,
                ..environment()
            },
        );
        let modes: Vec<&str> = phone[0].preview_modes.iter().map(|m| m.id).collect();
        assert_eq!(modes, ["window", "menu"]);
        assert!(has_preview_modes(&phone[0]));
    }

    #[test]
    fn default_preview_modes_follow_the_device() {
        let tabs = build_tabs(&["navigation", "miniPlayer"], environment());
        assert_eq!(tabs[0].default_preview_mode, Some("desktop"));
        assert_eq!(tabs[1].default_preview_mode, Some("desktop"));

        let mobile = build_tabs(
            &["navigation", "miniPlayer"],
            TabEnvironment {
                uses_mobile_navigation: true,
                is_capacitor: true,
                ..environment()
            },
        );
        assert_eq!(mobile[0].default_preview_mode, Some("mobile"));
        assert_eq!(mobile[1].default_preview_mode, Some("mobile"));
    }

    #[test]
    fn active_tab_falls_back_to_the_first() {
        let tabs = build_tabs(&["quickSettings", "navigation"], environment());
        assert_eq!(active_tab_id(&tabs, None), Some("navigation"));
        assert_eq!(
            active_tab_id(&tabs, Some("quickSettings")),
            Some("quickSettings")
        );
        assert_eq!(active_tab_id(&tabs, Some("miniPlayer")), Some("navigation"));
        assert_eq!(
            active_tab(&tabs, Some("quickSettings")).map(|t| t.id),
            Some("quickSettings")
        );
        assert_eq!(active_tab_id(&[], None), None);
    }

    #[test]
    fn active_preview_mode_prefers_remembered_then_default_then_first() {
        let tabs = build_tabs(
            &["navigation", "controlBar", "quickSettings"],
            environment(),
        );
        let navigation = &tabs[0];
        assert_eq!(
            active_preview_mode(navigation, Some("mobile")),
            Some("mobile")
        );
        assert_eq!(
            active_preview_mode(navigation, Some("bogus")),
            Some("desktop")
        );
        assert_eq!(active_preview_mode(navigation, None), Some("desktop"));
        // No default declared: the first mode.
        assert_eq!(active_preview_mode(&tabs[2], None), Some("window"));
        // No modes at all.
        assert_eq!(active_preview_mode(&tabs[1], Some("window")), None);
    }

    #[test]
    fn active_sync_key_by_tab_and_mode() {
        let tabs = build_tabs(&VALID_TAB_IDS, environment());
        assert_eq!(
            active_sync_key(&tabs[0], Some("desktop")),
            Some("navigationItems")
        );
        assert_eq!(active_sync_key(&tabs[3], Some("window")), None);
        assert_eq!(
            active_sync_key(&tabs[5], Some("desktop")),
            Some("floatingMiniPlayerControls")
        );
        assert_eq!(
            active_sync_key(&tabs[5], Some("mobile")),
            Some("phoneMiniPlayerControls")
        );
        assert_eq!(active_sync_key(&tabs[5], Some("window")), None);
        assert_eq!(active_sync_key(&tabs[5], None), None);
    }

    #[test]
    fn preview_and_editor_kinds_fall_through() {
        assert_eq!(preview_kind("navigation"), PreviewKind::Navigation);
        assert_eq!(preview_kind("quickSettings"), PreviewKind::QuickSettings);
        assert_eq!(
            preview_kind("subscriptionTabs"),
            PreviewKind::SubscriptionTabs
        );
        assert_eq!(preview_kind("miniPlayer"), PreviewKind::MiniPlayer);
        assert_eq!(
            preview_kind("controlBar"),
            PreviewKind::Player { menu: true }
        );
        assert_eq!(
            preview_kind("fullscreenActions"),
            PreviewKind::Player { menu: false }
        );
        assert_eq!(editor_kind("controlBar"), EditorKind::ControlBar);
        assert_eq!(
            editor_kind("fullscreenActions"),
            EditorKind::FullscreenActions
        );
        assert_eq!(editor_kind("bogus"), EditorKind::FullscreenActions);
    }

    #[test]
    fn mini_player_hint_by_layout() {
        assert_eq!(
            mini_player_hint_key(Some("mobile")),
            "Settings.Mini Player Controls.Mobile Hint"
        );
        assert_eq!(
            mini_player_hint_key(Some("desktop")),
            "Settings.Mini Player Controls.Desktop Hint"
        );
        assert_eq!(
            mini_player_hint_key(None),
            "Settings.Mini Player Controls.Desktop Hint"
        );
    }

    #[test]
    fn selecting_tabs_remembers_scroll_positions() {
        let mut state = CustomizerState::default();
        // Selecting the active tab is a no-op.
        assert_eq!(
            state.select_tab("navigation", "navigation", Some(10.0)),
            None
        );
        assert_eq!(state.selected_tab_id, None);

        let plan = state.select_tab("navigation", "miniPlayer", Some(120.0));
        assert_eq!(
            plan,
            Some(SelectTabPlan {
                restore_scroll_top: 0.0
            })
        );
        assert_eq!(state.selected_tab_id.as_deref(), Some("miniPlayer"));

        // Returning restores where navigation was left; a missing
        // scroller saves nothing for miniPlayer.
        let plan = state.select_tab("miniPlayer", "navigation", None);
        assert_eq!(
            plan,
            Some(SelectTabPlan {
                restore_scroll_top: 120.0
            })
        );
        let plan = state.select_tab("navigation", "miniPlayer", Some(5.0));
        assert_eq!(
            plan,
            Some(SelectTabPlan {
                restore_scroll_top: 0.0
            })
        );
    }

    #[test]
    fn preview_modes_are_remembered_per_tab() {
        let mut state = CustomizerState::default();
        assert_eq!(state.remembered_preview_mode("navigation"), None);
        state.select_preview_mode("navigation", "mobile");
        state.select_preview_mode("miniPlayer", "desktop");
        assert_eq!(state.remembered_preview_mode("navigation"), Some("mobile"));
        assert_eq!(state.remembered_preview_mode("miniPlayer"), Some("desktop"));
        state.select_preview_mode("navigation", "desktop");
        assert_eq!(state.remembered_preview_mode("navigation"), Some("desktop"));
    }

    #[test]
    fn tab_keydown_wraps_and_honors_rtl() {
        let items = ["a", "b", "c"];
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "ArrowRight", false),
            Some(1)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("c"), "ArrowRight", false),
            Some(0)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "ArrowLeft", false),
            Some(2)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "ArrowLeft", true),
            Some(1)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "ArrowRight", true),
            Some(2)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("b"), "Home", false),
            Some(0)
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("b"), "End", false),
            Some(2)
        );
    }

    #[test]
    fn tab_keydown_ignores_other_keys_and_empty_lists() {
        let items = ["a", "b"];
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "Tab", false),
            None
        );
        assert_eq!(
            tab_keydown_next_index(&items, Some("a"), "arrowright", false),
            None
        );
        assert_eq!(tab_keydown_next_index(&[], None, "ArrowRight", false), None);
        assert_eq!(tab_keydown_next_index(&[], None, "Home", false), None);
    }

    #[test]
    fn tab_keydown_with_unknown_selection_keeps_minus_one_arithmetic() {
        let items = ["a", "b", "c"];
        // index -1: ArrowRight lands on 0, ArrowLeft on len - 2.
        assert_eq!(
            tab_keydown_next_index(&items, Some("bogus"), "ArrowRight", false),
            Some(0)
        );
        assert_eq!(
            tab_keydown_next_index(&items, None, "ArrowLeft", false),
            Some(1)
        );
        assert_eq!(tab_keydown_next_index(&items, None, "Home", false), Some(0));
        // A single item wraps onto itself either way.
        assert_eq!(
            tab_keydown_next_index(&["a"], None, "ArrowLeft", false),
            Some(0)
        );
    }
}
