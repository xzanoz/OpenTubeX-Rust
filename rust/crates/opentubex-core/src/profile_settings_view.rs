//! Pure logic of `src/renderer/views/ProfileSettings/ProfileSettings.vue`:
//! the profile manager with customization/subscriptions tabs.
//! Named `profile_settings_view` because `profile_settings`
//! already ports `src/profileSettings.js`.
//!
//! Caller boundary: Vue rendering/reactivity, the store
//! (`getProfileList`, `profileById`, `getProfileOwnSettings`),
//! child components, focus, overlay scroll restore and i18n stay
//! with the caller; theme colors and the default icon arrive as
//! values. No JS unit test covers this view, so tests follow the
//! source rules. Quirks: re-clicking the open profile is a
//! no-op, the subscriptions panel mounts only on first open, and
//! a new profile's form ignores profile-list changes until it is
//! created or cancelled.

pub const SUBSCRIPTION_QUERY_MAX_LENGTH: usize = 255;
pub const CREATE_PROFILE_ICON: (&str, &str) = ("fas", "user-plus");
pub const CUSTOMIZATION_ICON: (&str, &str) = ("fas", "palette");
pub const SUBSCRIPTIONS_ICON: (&str, &str) = ("fas", "users");
pub const SEARCH_ICON: (&str, &str) = ("fas", "magnifying-glass");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileTab {
    Customization,
    Subscriptions,
}
impl ProfileTab {
    pub fn id(self) -> &'static str {
        match self {
            ProfileTab::Customization => "customization",
            ProfileTab::Subscriptions => "subscriptions",
        }
    }
    /// Left/right arrows switch to the other tab (only two tabs,
    /// so both directions land on the same one).
    pub fn other(self) -> ProfileTab {
        match self {
            ProfileTab::Customization => ProfileTab::Subscriptions,
            ProfileTab::Subscriptions => ProfileTab::Customization,
        }
    }
}

/// Tab keyboard map: arrows toggle, Home first, End last; every
/// handled key focuses the newly active tab.
pub fn tab_for_key(current: ProfileTab, key: &str) -> Option<ProfileTab> {
    match key {
        "ArrowLeft" | "ArrowRight" => Some(current.other()),
        "Home" => Some(ProfileTab::Customization),
        "End" => Some(ProfileTab::Subscriptions),
        _ => None,
    }
}
/// Roving tabindex: only the active tab is tabbable.
pub fn tab_index(tab: ProfileTab, active: ProfileTab) -> i32 {
    if tab == active {
        0
    } else {
        -1
    }
}

/// View state the caller mirrors in refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSettingsState {
    pub is_new_profile_open: bool,
    pub active_tab: ProfileTab,
    pub subscriptions_tab_opened: bool,
    pub subscription_query: String,
    pub open_profile_id: String,
    pub has_open_profile: bool,
}
impl Default for ProfileSettingsState {
    fn default() -> Self {
        Self {
            is_new_profile_open: false,
            active_tab: ProfileTab::Customization,
            subscriptions_tab_opened: false,
            subscription_query: String::new(),
            open_profile_id: String::new(),
            has_open_profile: false,
        }
    }
}

/// Draft profile for the create form: empty name/subscriptions,
/// theme colors and a copy of the default icon (caller's values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProfileDraft {
    pub name: String,
    pub bg_color: String,
    pub text_color: String,
    pub icon: String,
    pub subscription_ids: Vec<String>,
}
pub fn new_profile_draft(theme_bg: &str, theme_text: &str, default_icon: &str) -> NewProfileDraft {
    NewProfileDraft {
        name: String::new(),
        bg_color: theme_bg.to_string(),
        text_color: theme_text.to_string(),
        icon: default_icon.to_string(),
        subscription_ids: Vec::new(),
    }
}

/// Opening the create form: marks new, clears the open id; the
/// caller installs the draft as the open profile.
pub fn open_new_profile(state: &mut ProfileSettingsState) {
    state.is_new_profile_open = true;
    state.has_open_profile = true;
    state.open_profile_id = String::new();
}

/// Opening a saved profile resets tab, lazy subscriptions mount
/// and query. Re-clicking the open profile changes nothing and
/// returns false.
pub fn open_profile(state: &mut ProfileSettingsState, profile_id: &str) -> bool {
    // Source compares only the id; a new profile has id "" so any
    // real id differs and proceeds.
    if profile_id == state.open_profile_id {
        return false;
    }
    state.is_new_profile_open = false;
    state.active_tab = ProfileTab::Customization;
    state.subscriptions_tab_opened = false;
    state.subscription_query = String::new();
    state.open_profile_id = profile_id.to_string();
    state.has_open_profile = true;
    true
}

/// Activating a tab: subscriptions mounts on first open and
/// stays mounted; returns whether the tab changed, which is
/// when the caller restores the scroll viewport to the top.
pub fn activate_tab(state: &mut ProfileSettingsState, tab: ProfileTab) -> bool {
    let changed = state.active_tab != tab;
    state.active_tab = tab;
    if tab == ProfileTab::Subscriptions {
        state.subscriptions_tab_opened = true;
    }
    changed
}

/// Closing creation (created or cancelled) and deletion both
/// clear the open profile; only creation also clears the flag.
pub fn close_profile_creation(state: &mut ProfileSettingsState) {
    state.is_new_profile_open = false;
    state.has_open_profile = false;
    state.open_profile_id = String::new();
}
pub fn handle_profile_deleted(state: &mut ProfileSettingsState) {
    state.has_open_profile = false;
    state.open_profile_id = String::new();
}

/// Profile-list watcher: refresh the open profile from the
/// store, unless the new-profile form is open.
pub fn should_refresh_open_profile(state: &ProfileSettingsState) -> bool {
    !state.is_new_profile_open
}

/// `getProfileById`: empty/null id yields no profile.
pub fn lookup_profile_id(profile_id: Option<&str>) -> Option<&str> {
    match profile_id {
        Some(id) if !id.is_empty() => Some(id),
        _ => None,
    }
}

pub fn is_main_profile(open_profile_id: &str, main_profile_id: &str) -> bool {
    open_profile_id == main_profile_id
}

/// Template visibility rules.
pub fn profile_list_shown(state: &ProfileSettingsState) -> bool {
    !state.is_new_profile_open
}
pub fn tabs_shown(state: &ProfileSettingsState) -> bool {
    state.has_open_profile && !state.is_new_profile_open
}
pub fn customization_panel_shown(state: &ProfileSettingsState) -> bool {
    state.has_open_profile
        && (state.is_new_profile_open || state.active_tab == ProfileTab::Customization)
}
pub fn subscriptions_panel_shown(state: &ProfileSettingsState) -> bool {
    state.has_open_profile
        && !state.is_new_profile_open
        && state.active_tab == ProfileTab::Subscriptions
}
/// Panel content mounts lazily on first subscriptions open.
pub fn subscriptions_content_mounted(state: &ProfileSettingsState) -> bool {
    subscriptions_panel_shown(state) && state.subscriptions_tab_opened
}
/// The filter list hides for the main profile and for separate
/// profiles, which manage subscriptions directly.
pub fn filter_list_shown(is_main: bool, separate: bool) -> bool {
    !is_main && !separate
}
/// Root class while browsing an existing profile's subscriptions.
pub fn subscriptions_open_class(state: &ProfileSettingsState) -> bool {
    state.has_open_profile
        && !state.is_new_profile_open
        && state.active_tab == ProfileTab::Subscriptions
}
/// While creating, panels carry no tab semantics.
pub fn panel_role(state: &ProfileSettingsState) -> Option<&'static str> {
    if state.is_new_profile_open {
        None
    } else {
        Some("tabpanel")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_keyboard_and_roving_index() {
        assert_eq!(
            tab_for_key(ProfileTab::Customization, "ArrowRight"),
            Some(ProfileTab::Subscriptions)
        );
        assert_eq!(
            tab_for_key(ProfileTab::Subscriptions, "ArrowLeft"),
            Some(ProfileTab::Customization)
        );
        assert_eq!(
            tab_for_key(ProfileTab::Subscriptions, "Home"),
            Some(ProfileTab::Customization)
        );
        assert_eq!(
            tab_for_key(ProfileTab::Customization, "End"),
            Some(ProfileTab::Subscriptions)
        );
        assert_eq!(tab_for_key(ProfileTab::Customization, "Tab"), None);
        assert_eq!(
            tab_index(ProfileTab::Customization, ProfileTab::Customization),
            0
        );
        assert_eq!(
            tab_index(ProfileTab::Subscriptions, ProfileTab::Customization),
            -1
        );
    }

    #[test]
    fn open_profile_resets_and_reclick_noops() {
        let mut state = ProfileSettingsState::default();
        assert!(open_profile(&mut state, "p1"));
        activate_tab(&mut state, ProfileTab::Subscriptions);
        state.subscription_query = "abc".into();
        assert!(!open_profile(&mut state, "p1"));
        assert_eq!(state.active_tab, ProfileTab::Subscriptions);
        assert!(open_profile(&mut state, "p2"));
        assert_eq!(state.active_tab, ProfileTab::Customization);
        assert!(!state.subscriptions_tab_opened);
        assert!(state.subscription_query.is_empty());
    }

    #[test]
    fn new_profile_draft_and_close() {
        let draft = new_profile_draft("bg", "text", "icon");
        assert!(draft.name.is_empty());
        assert_eq!(draft.bg_color, "bg");
        assert!(draft.subscription_ids.is_empty());
        let mut state = ProfileSettingsState::default();
        open_profile(&mut state, "p1");
        open_new_profile(&mut state);
        assert!(state.is_new_profile_open);
        assert!(state.open_profile_id.is_empty());
        assert!(!should_refresh_open_profile(&state));
        close_profile_creation(&mut state);
        assert!(!state.is_new_profile_open);
        assert!(!state.has_open_profile);
        assert!(should_refresh_open_profile(&state));
    }

    #[test]
    fn subscriptions_mount_lazily_and_stay() {
        let mut state = ProfileSettingsState::default();
        open_profile(&mut state, "p1");
        assert!(!subscriptions_content_mounted(&state));
        assert!(activate_tab(&mut state, ProfileTab::Subscriptions));
        assert!(subscriptions_content_mounted(&state));
        assert!(activate_tab(&mut state, ProfileTab::Customization));
        assert!(!subscriptions_panel_shown(&state));
        assert!(state.subscriptions_tab_opened);
        assert!(!activate_tab(&mut state, ProfileTab::Customization));
    }

    #[test]
    fn visibility_rules() {
        let mut state = ProfileSettingsState::default();
        assert!(profile_list_shown(&state));
        assert!(!tabs_shown(&state));
        open_profile(&mut state, "p1");
        assert!(tabs_shown(&state));
        assert!(customization_panel_shown(&state));
        assert_eq!(panel_role(&state), Some("tabpanel"));
        open_new_profile(&mut state);
        assert!(!profile_list_shown(&state));
        assert!(!tabs_shown(&state));
        assert!(customization_panel_shown(&state));
        assert_eq!(panel_role(&state), None);
        assert!(!subscriptions_open_class(&state));
    }

    #[test]
    fn filter_list_and_lookup() {
        assert!(filter_list_shown(false, false));
        assert!(!filter_list_shown(true, false));
        assert!(!filter_list_shown(false, true));
        assert_eq!(lookup_profile_id(Some("p1")), Some("p1"));
        assert_eq!(lookup_profile_id(Some("")), None);
        assert_eq!(lookup_profile_id(None), None);
        assert!(is_main_profile("main", "main"));
        assert!(!is_main_profile("", "main"));
    }

    #[test]
    fn deletion_clears_open_profile() {
        let mut state = ProfileSettingsState::default();
        open_profile(&mut state, "p1");
        handle_profile_deleted(&mut state);
        assert!(!state.has_open_profile);
        assert!(state.open_profile_id.is_empty());
    }
}
