//! Pure tab-session logic of `src/renderer/tabs/capacitorTabState.js`.
//!
//! Caller boundary: route normalization/cloning, default-title lookup,
//! legacy-title normalization, and UUID generation stay with the caller.
//! A route is carried here as its `fullPath` string; `None` mirrors a
//! missing JS field. Functions return whether anything changed, mirroring
//! the source returning the same session object when nothing applies.

pub const MAX_CLOSED_CAPACITOR_TABS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadState {
    Loaded,
    Mounting,
    Unloading,
    Unloaded,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub route_full_path: String,
    pub is_pinned: bool,
    pub is_incognito: bool,
    pub placement_opener_tab_id: Option<String>,
    pub load_state: LoadState,
    pub mount_revision: i64,
    pub refresh_key: i64,
    pub is_loading: bool,
    pub is_playing: bool,
    pub automatically_unloaded: bool,
    pub history_len: usize,
    pub history_index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub tabs: Vec<Tab>,
    pub closed_tabs: Vec<Tab>,
    pub active_tab_id: String,
    pub selection_revision: i64,
}

/// The title a new or restored tab keeps: a non-empty string title wins,
/// otherwise the caller-resolved default title for the route.
pub fn resolved_title(title: Option<&str>, default_title: &str) -> String {
    match title {
        Some(title) if !title.is_empty() => title.to_string(),
        _ => default_title.to_string(),
    }
}

pub fn create_tab(
    id: &str,
    route_full_path: &str,
    title: Option<&str>,
    default_title: &str,
) -> Tab {
    Tab {
        id: id.to_string(),
        title: resolved_title(title, default_title),
        route_full_path: route_full_path.to_string(),
        is_pinned: false,
        is_incognito: false,
        placement_opener_tab_id: None,
        load_state: LoadState::Mounting,
        mount_revision: 1,
        refresh_key: 0,
        is_loading: true,
        is_playing: false,
        automatically_unloaded: false,
        history_len: 1,
        history_index: 0,
    }
}

/// `isValidPersistedTab`: a non-empty string id and a route object.
pub fn is_valid_persisted_tab(id: Option<&str>, has_route_object: bool) -> bool {
    matches!(id, Some(id) if !id.is_empty()) && has_route_object
}

/// Keeps the first tab of each id, in order.
pub fn dedupe_tabs(tabs: Vec<Tab>) -> Vec<Tab> {
    let mut seen: Vec<String> = Vec::new();
    tabs.into_iter()
        .filter(|tab| {
            if seen.contains(&tab.id) {
                false
            } else {
                seen.push(tab.id.clone());
                true
            }
        })
        .collect()
}

/// Closed tabs keep only the most recent `MAX_CLOSED_CAPACITOR_TABS`.
pub fn trim_closed_tabs(tabs: Vec<Tab>) -> Vec<Tab> {
    let excess = tabs.len().saturating_sub(MAX_CLOSED_CAPACITOR_TABS);
    tabs.into_iter().skip(excess).collect()
}

pub fn normalize_load_state(load_state: Option<&str>, is_unloaded: bool) -> LoadState {
    match load_state {
        Some("loaded") => LoadState::Loaded,
        Some("mounting") => LoadState::Mounting,
        Some("unloading") => LoadState::Unloading,
        Some("unloaded") => LoadState::Unloaded,
        _ if is_unloaded => LoadState::Unloaded,
        _ => LoadState::Loaded,
    }
}

/// Restored tabs remount unless they were unloaded.
pub fn normalize_restored_tab(tab: &mut Tab) {
    if tab.load_state == LoadState::Unloaded {
        return;
    }
    tab.load_state = LoadState::Mounting;
    tab.mount_revision = 1;
    tab.is_loading = true;
    tab.is_playing = false;
}

/// Non-negative integer fields keep their value, anything else becomes 0.
pub fn normalized_counter(value: Option<i64>) -> i64 {
    match value {
        Some(value) if value >= 0 => value,
        _ => 0,
    }
}

pub fn normalized_history_index(value: Option<i64>, history_len: usize) -> usize {
    match value {
        Some(value) => value.clamp(0, history_len.saturating_sub(1) as i64) as usize,
        None => history_len.saturating_sub(1),
    }
}

/// Scroll offsets keep finite numbers, anything else becomes 0.
pub fn normalized_scroll(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() => value,
        _ => 0.0,
    }
}

/// `automaticallyUnloaded` only survives on an unloaded tab.
pub fn normalized_automatically_unloaded(flag: bool, load_state: LoadState) -> bool {
    flag && load_state == LoadState::Unloaded
}

/// Active tab after a restore: the saved one when it still exists.
pub fn restored_active_tab_id<'a>(
    tabs: &'a [Tab],
    saved_active_id: Option<&'a str>,
) -> Option<&'a str> {
    match saved_active_id {
        Some(id) if tabs.iter().any(|tab| tab.id == id) => Some(id),
        _ => tabs.first().map(|tab| tab.id.as_str()),
    }
}

pub fn restored_selection_revision(value: Option<i64>) -> i64 {
    normalized_counter(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddPosition {
    End,
    AfterCurrent,
    AfterCurrentInOrder,
}

/// Insert index for `addCapacitorTab`: pinned tabs stay in the pinned
/// group at the front, unpinned tabs never enter it.
pub fn add_insert_index(session: &Session, new_tab_pinned: bool, position: AddPosition) -> usize {
    let tabs = &session.tabs;
    let opener_index = tabs.iter().position(|tab| tab.id == session.active_tab_id);
    let pinned_count = tabs.iter().filter(|tab| tab.is_pinned).count();
    let mut insert_index = tabs.len();
    if position != AddPosition::End {
        if let Some(opener) = opener_index {
            insert_index = (opener + 1).max(if new_tab_pinned { 0 } else { pinned_count });
            if position == AddPosition::AfterCurrentInOrder {
                while tabs.get(insert_index).is_some_and(|tab| {
                    tab.placement_opener_tab_id.as_deref() == Some(session.active_tab_id.as_str())
                }) {
                    insert_index += 1;
                }
            }
        }
    }
    if new_tab_pinned {
        insert_index.min(pinned_count)
    } else {
        insert_index.max(pinned_count)
    }
}

pub fn add_tab(session: &mut Session, mut tab: Tab, make_active: bool, position: AddPosition) {
    let insert_index = add_insert_index(session, tab.is_pinned, position);
    tab.placement_opener_tab_id = Some(session.active_tab_id.clone());
    let tab_id = tab.id.clone();
    session.tabs.insert(insert_index, tab);
    if make_active {
        session.active_tab_id = tab_id;
        session.selection_revision += 1;
    }
}

pub fn activate_tab(session: &mut Session, tab_id: &str) -> bool {
    if tab_id == session.active_tab_id || !session.tabs.iter().any(|tab| tab.id == tab_id) {
        return false;
    }
    session.active_tab_id = tab_id.to_string();
    session.selection_revision += 1;
    true
}

fn update_tab(session: &mut Session, tab_id: &str, update: impl FnOnce(&mut Tab) -> bool) -> bool {
    let Some(tab) = session.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
        return false;
    };
    update(tab)
}

pub fn load_tab(session: &mut Session, tab_id: &str) -> bool {
    update_tab(session, tab_id, |tab| {
        if tab.load_state != LoadState::Unloaded {
            return false;
        }
        tab.load_state = LoadState::Mounting;
        tab.mount_revision += 1;
        tab.is_loading = true;
        tab.is_playing = false;
        tab.automatically_unloaded = false;
        true
    })
}

pub fn unload_tab(session: &mut Session, tab_id: &str, automatically: bool) -> bool {
    update_tab(session, tab_id, |tab| {
        if matches!(tab.load_state, LoadState::Unloaded | LoadState::Unloading) {
            return false;
        }
        tab.load_state = LoadState::Unloaded;
        tab.is_loading = false;
        tab.is_playing = false;
        tab.automatically_unloaded = automatically;
        tab.refresh_key += 1;
        true
    })
}

pub fn reload_tab(session: &mut Session, tab_id: &str) -> bool {
    update_tab(session, tab_id, |tab| {
        tab.load_state = LoadState::Mounting;
        tab.mount_revision += 1;
        tab.refresh_key += 1;
        tab.is_loading = true;
        tab.is_playing = false;
        tab.automatically_unloaded = false;
        true
    })
}

pub fn complete_tab_mount(
    session: &mut Session,
    tab_id: &str,
    mount_revision: i64,
    succeeded: bool,
) -> bool {
    update_tab(session, tab_id, |tab| {
        if tab.mount_revision != mount_revision || tab.load_state != LoadState::Mounting {
            return false;
        }
        tab.load_state = if succeeded {
            LoadState::Loaded
        } else {
            LoadState::Unloaded
        };
        tab.is_loading = false;
        true
    })
}

/// Closing the last tab replaces it with a fresh fallback tab keeping the
/// same id. Closed incognito tabs cannot be reopened.
pub fn close_tab(
    session: &mut Session,
    tab_id: &str,
    fallback_route_full_path: &str,
    fallback_default_title: &str,
) -> bool {
    let Some(closed_index) = session.tabs.iter().position(|tab| tab.id == tab_id) else {
        return false;
    };
    if session.tabs.len() == 1 {
        let old = &session.tabs[0];
        let mut tab = create_tab(
            tab_id,
            fallback_route_full_path,
            None,
            fallback_default_title,
        );
        tab.mount_revision = old.mount_revision + 1;
        tab.refresh_key = old.refresh_key + 1;
        session.tabs = vec![tab];
        session.active_tab_id = tab_id.to_string();
        session.selection_revision += 1;
        return true;
    }
    let closed = session.tabs.remove(closed_index);
    if !closed.is_incognito {
        session.closed_tabs.push(closed);
        session.closed_tabs = trim_closed_tabs(std::mem::take(&mut session.closed_tabs));
    }
    if session.active_tab_id == tab_id {
        let next = closed_index.min(session.tabs.len() - 1);
        session.active_tab_id = session.tabs[next].id.clone();
        session.selection_revision += 1;
    }
    true
}

/// Reopens the most recently closed tab, or the one with the given id,
/// under a fresh id. Pinned tabs rejoin the end of the pinned group.
pub fn restore_closed_tab(
    session: &mut Session,
    closed_tab_id: Option<&str>,
    new_id: &str,
) -> bool {
    if session.closed_tabs.is_empty() {
        return false;
    }
    let closed_index = match closed_tab_id {
        None => session.closed_tabs.len() - 1,
        Some(id) => match session.closed_tabs.iter().position(|tab| tab.id == id) {
            Some(index) => index,
            None => return false,
        },
    };
    let mut tab = session.closed_tabs.remove(closed_index);
    tab.id = new_id.to_string();
    tab.load_state = LoadState::Mounting;
    tab.mount_revision = 1;
    tab.refresh_key = 0;
    if tab.is_pinned {
        let insert_at = session.tabs.iter().filter(|t| t.is_pinned).count();
        session.tabs.insert(insert_at, tab);
    } else {
        session.tabs.push(tab);
    }
    session.active_tab_id = new_id.to_string();
    session.selection_revision += 1;
    true
}

pub fn set_tab_pinned(session: &mut Session, tab_id: &str, pinned: bool) -> bool {
    let Some(tab) = session.tabs.iter().find(|tab| tab.id == tab_id) else {
        return false;
    };
    if tab.is_pinned == pinned {
        return false;
    }
    for tab in &mut session.tabs {
        if tab.id == tab_id {
            tab.is_pinned = pinned;
        }
        tab.placement_opener_tab_id = None;
    }
    let (pinned_tabs, unpinned_tabs): (Vec<Tab>, Vec<Tab>) = std::mem::take(&mut session.tabs)
        .into_iter()
        .partition(|tab| tab.is_pinned);
    session.tabs = pinned_tabs.into_iter().chain(unpinned_tabs).collect();
    true
}

/// Moves a tab within its pinned or unpinned group only.
pub fn move_tab(session: &mut Session, tab_id: &str, target_index: i64) -> bool {
    let Some(source_index) = session.tabs.iter().position(|tab| tab.id == tab_id) else {
        return false;
    };
    let source_pinned = session.tabs[source_index].is_pinned;
    let group: Vec<usize> = session
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, tab)| tab.is_pinned == source_pinned)
        .map(|(index, _)| index)
        .collect();
    let clamped = target_index.clamp(group[0] as i64, *group.last().unwrap() as i64) as usize;
    if source_index == clamped {
        return false;
    }
    let tab = session.tabs.remove(source_index);
    session.tabs.insert(clamped, tab);
    for tab in &mut session.tabs {
        tab.placement_opener_tab_id = None;
    }
    true
}

/// Runtime flags from `toRuntimeTabState` for one tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeFlags {
    pub is_active: bool,
    pub is_activatable: bool,
    pub is_unloaded: bool,
    pub is_loading: bool,
    pub is_playing: bool,
    pub preload_in_background: bool,
}

pub fn runtime_flags(tab: &Tab, active_tab_id: &str) -> RuntimeFlags {
    RuntimeFlags {
        is_active: tab.id == active_tab_id,
        is_activatable: tab.load_state != LoadState::Unloading,
        is_unloaded: tab.load_state == LoadState::Unloaded,
        is_loading: tab.is_loading || tab.load_state == LoadState::Mounting,
        is_playing: tab.is_playing,
        preload_in_background: tab.load_state == LoadState::Mounting && tab.id != active_tab_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, pinned: bool) -> Tab {
        let mut tab = create_tab(id, &format!("/{id}"), None, id);
        tab.is_pinned = pinned;
        tab.load_state = LoadState::Loaded;
        tab.is_loading = false;
        tab
    }

    fn session(tabs: Vec<Tab>, active: &str) -> Session {
        Session {
            tabs,
            closed_tabs: Vec::new(),
            active_tab_id: active.to_string(),
            selection_revision: 0,
        }
    }

    fn ids(session: &Session) -> Vec<&str> {
        session.tabs.iter().map(|tab| tab.id.as_str()).collect()
    }

    #[test]
    fn creation_and_normalization() {
        let created = create_tab("a", "/watch", Some(""), "/watch");
        assert_eq!(created.title, "/watch");
        assert_eq!(created.load_state, LoadState::Mounting);
        assert_eq!(created.mount_revision, 1);
        assert!(created.is_loading);
        assert_eq!(resolved_title(Some("T"), "D"), "T");
        assert!(is_valid_persisted_tab(Some("a"), true));
        assert!(!is_valid_persisted_tab(Some(""), true));
        assert!(!is_valid_persisted_tab(Some("a"), false));
        assert_eq!(
            normalize_load_state(Some("unloading"), false),
            LoadState::Unloading
        );
        assert_eq!(
            normalize_load_state(Some("bogus"), true),
            LoadState::Unloaded
        );
        assert_eq!(normalize_load_state(None, false), LoadState::Loaded);
        assert_eq!(normalized_counter(Some(-1)), 0);
        assert_eq!(normalized_counter(Some(3)), 3);
        assert_eq!(normalized_history_index(Some(9), 3), 2);
        assert_eq!(normalized_history_index(Some(-2), 3), 0);
        assert_eq!(normalized_history_index(None, 3), 2);
        assert_eq!(normalized_scroll(Some(f64::NAN)), 0.0);
        assert_eq!(normalized_scroll(Some(12.5)), 12.5);
        assert!(normalized_automatically_unloaded(true, LoadState::Unloaded));
        assert!(!normalized_automatically_unloaded(true, LoadState::Loaded));
        let mut restored = tab("a", false);
        restored.mount_revision = 7;
        normalize_restored_tab(&mut restored);
        assert_eq!(restored.load_state, LoadState::Mounting);
        assert_eq!(restored.mount_revision, 1);
        let mut unloaded = tab("b", false);
        unloaded.load_state = LoadState::Unloaded;
        normalize_restored_tab(&mut unloaded);
        assert_eq!(unloaded.load_state, LoadState::Unloaded);
    }

    #[test]
    fn dedupe_trim_and_restore_selection() {
        let tabs = dedupe_tabs(vec![tab("a", false), tab("b", false), tab("a", false)]);
        assert_eq!(tabs.len(), 2);
        let many: Vec<Tab> = (0..12).map(|i| tab(&format!("t{i}"), false)).collect();
        let trimmed = trim_closed_tabs(many);
        assert_eq!(trimmed.len(), 10);
        assert_eq!(trimmed[0].id, "t2");
        let tabs = vec![tab("a", false), tab("b", false)];
        assert_eq!(restored_active_tab_id(&tabs, Some("b")), Some("b"));
        assert_eq!(restored_active_tab_id(&tabs, Some("gone")), Some("a"));
        assert_eq!(restored_active_tab_id(&[], Some("a")), None);
        assert_eq!(restored_selection_revision(Some(-1)), 0);
    }

    #[test]
    fn add_positions_respect_pinned_group() {
        let mut s = session(vec![tab("p", true), tab("a", false), tab("b", false)], "a");
        add_tab(&mut s, tab("c", false), true, AddPosition::AfterCurrent);
        assert_eq!(ids(&s), ["p", "a", "c", "b"]);
        assert_eq!(s.active_tab_id, "c");
        assert_eq!(s.selection_revision, 1);
        assert_eq!(s.tabs[2].placement_opener_tab_id.as_deref(), Some("a"));

        let mut s = session(vec![tab("p", true), tab("a", false)], "a");
        add_tab(&mut s, tab("q", true), false, AddPosition::End);
        assert_eq!(ids(&s), ["p", "q", "a"]);
        assert_eq!(s.active_tab_id, "a");
        assert_eq!(s.selection_revision, 0);

        // afterCurrentInOrder skips tabs this opener already placed.
        let mut placed = tab("x", false);
        placed.placement_opener_tab_id = Some("a".to_string());
        let mut s = session(vec![tab("a", false), placed, tab("b", false)], "a");
        add_tab(
            &mut s,
            tab("c", false),
            false,
            AddPosition::AfterCurrentInOrder,
        );
        assert_eq!(ids(&s), ["a", "x", "c", "b"]);
    }

    #[test]
    fn activate_and_lifecycle() {
        let mut s = session(vec![tab("a", false), tab("b", false)], "a");
        assert!(!activate_tab(&mut s, "a"));
        assert!(!activate_tab(&mut s, "gone"));
        assert!(activate_tab(&mut s, "b"));
        assert_eq!(s.selection_revision, 1);

        assert!(!load_tab(&mut s, "a"));
        assert!(unload_tab(&mut s, "a", true));
        assert_eq!(s.tabs[0].load_state, LoadState::Unloaded);
        assert!(s.tabs[0].automatically_unloaded);
        assert_eq!(s.tabs[0].refresh_key, 1);
        assert!(!unload_tab(&mut s, "a", false));
        assert!(load_tab(&mut s, "a"));
        assert_eq!(s.tabs[0].mount_revision, 2);
        assert!(!complete_tab_mount(&mut s, "a", 1, true));
        assert!(complete_tab_mount(&mut s, "a", 2, false));
        assert_eq!(s.tabs[0].load_state, LoadState::Unloaded);
        assert!(reload_tab(&mut s, "a"));
        assert_eq!(s.tabs[0].load_state, LoadState::Mounting);
        assert_eq!(s.tabs[0].refresh_key, 2);
    }

    #[test]
    fn close_and_restore_closed() {
        let mut s = session(vec![tab("a", false), tab("b", false), tab("c", false)], "b");
        assert!(close_tab(&mut s, "b", "/home", "Home"));
        assert_eq!(ids(&s), ["a", "c"]);
        assert_eq!(s.active_tab_id, "c");
        assert_eq!(s.closed_tabs.len(), 1);
        assert!(restore_closed_tab(&mut s, None, "b2"));
        assert_eq!(ids(&s), ["a", "c", "b2"]);
        assert_eq!(s.active_tab_id, "b2");
        assert!(s.closed_tabs.is_empty());
        assert!(!restore_closed_tab(&mut s, None, "x"));

        // Incognito tabs leave no closed entry.
        let mut secret = tab("s", false);
        secret.is_incognito = true;
        let mut s = session(vec![tab("a", false), secret], "a");
        assert!(close_tab(&mut s, "s", "/home", "Home"));
        assert!(s.closed_tabs.is_empty());
        assert_eq!(s.selection_revision, 0);

        // Closing the last tab swaps in the fallback under the same id.
        let mut only = tab("a", false);
        only.mount_revision = 4;
        only.refresh_key = 2;
        let mut s = session(vec![only], "a");
        assert!(close_tab(&mut s, "a", "/home", "Home"));
        assert_eq!(s.tabs[0].route_full_path, "/home");
        assert_eq!(s.tabs[0].mount_revision, 5);
        assert_eq!(s.tabs[0].refresh_key, 3);
        assert_eq!(s.selection_revision, 1);
        assert!(!close_tab(&mut s, "gone", "/home", "Home"));
    }

    #[test]
    fn pin_move_and_runtime_flags() {
        let mut s = session(vec![tab("a", false), tab("p", true), tab("b", false)], "a");
        // Order here is unnormalized on purpose; pinning regroups.
        assert!(set_tab_pinned(&mut s, "b", true));
        assert_eq!(ids(&s), ["p", "b", "a"]);
        assert!(!set_tab_pinned(&mut s, "b", true));
        assert!(set_tab_pinned(&mut s, "p", false));
        // Relative order within each group is preserved.
        assert_eq!(ids(&s), ["b", "p", "a"]);

        let mut s = session(vec![tab("p", true), tab("a", false), tab("b", false)], "a");
        assert!(move_tab(&mut s, "a", 99));
        assert_eq!(ids(&s), ["p", "b", "a"]);
        // An unpinned tab cannot move into the pinned group.
        assert!(move_tab(&mut s, "a", 0));
        assert_eq!(ids(&s), ["p", "a", "b"]);
        assert!(!move_tab(&mut s, "a", 1));

        let mut mounting = tab("m", false);
        mounting.load_state = LoadState::Mounting;
        let flags = runtime_flags(&mounting, "a");
        assert!(flags.is_loading && flags.preload_in_background && flags.is_activatable);
        assert!(!flags.is_active && !flags.is_unloaded);
    }
}
