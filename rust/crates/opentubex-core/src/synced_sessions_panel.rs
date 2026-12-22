//! The pure session-selection decisions of
//! `src/renderer/components/TabBar/SyncedSessionsPanel.vue`: which
//! device's session is active, the tab ids and keyboard movement
//! between devices, and the open-all/delete confirmation rules.
//!
//! Caller boundary: Vue reactivity and rendering, i18n, the store
//! (opening and deleting sessions), toasts, focus, and tab
//! previews stay with the caller, which supplies session keys and
//! counts. There is no JavaScript unit test for this component,
//! so the tests below follow its code. Preserved quirks: an
//! unknown selected key falls back to the first session, arrow
//! keys wrap around the device list, a session's `visibleTabs`
//! replace its `tabs` even when empty (Open All still opens every
//! tab), and a busy open-all prompt ignores further answers
//! without closing.

/// A session's selection key: `syncDeviceId:sessionId`.
pub fn session_key(sync_device_id: &str, session_id: &str) -> String {
    format!("{sync_device_id}:{session_id}")
}

/// The panel's id prefix from Vue's `useId`, colons stripped.
pub fn id_prefix(use_id: &str) -> String {
    format!("synced-session-{}", use_id.replace(':', ""))
}

/// The tab panel's id.
pub fn panel_id(id_prefix: &str) -> String {
    format!("{id_prefix}-panel")
}

/// A device tab's id.
pub fn device_tab_id(id_prefix: &str, index: usize) -> String {
    format!("{id_prefix}-tab-{index}")
}

/// The active session's index: the session whose key is selected,
/// else the first session, else none when there are no sessions.
pub fn active_session_index(keys: &[String], selected_key: Option<&str>) -> Option<usize> {
    if keys.is_empty() {
        return None;
    }
    let selected = selected_key.and_then(|key| keys.iter().position(|k| k == key));
    Some(selected.unwrap_or(0))
}

/// `activeIndex`: the active session's position, clamped at zero
/// so it is 0 when no session is active.
pub fn active_index(keys: &[String], selected_key: Option<&str>) -> usize {
    active_session_index(keys, selected_key).unwrap_or(0)
}

/// Which tabs list: a session's `visibleTabs` (such as search
/// matches) replace its `tabs`, even when empty; without them the
/// full list shows, and without a session nothing does.
pub fn active_tabs<'a, T>(visible_tabs: Option<&'a [T]>, tabs: Option<&'a [T]>) -> &'a [T] {
    visible_tabs.or(tabs).unwrap_or(&[])
}

/// A device tab's roving tabindex: only the active tab is in the
/// tab order.
pub fn device_tab_index(is_active: bool) -> i32 {
    if is_active {
        0
    } else {
        -1
    }
}

/// What a keydown on a device tab does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceTabKeyAction {
    /// Not a navigation key; the event is left alone.
    Ignore,
    /// A navigation key: prevent the default. `select` carries the
    /// session index to select and focus, or `None` when there are
    /// no sessions to select.
    Navigate {
        /// The wrapped target index, if any session exists.
        select: Option<usize>,
    },
}

/// `handleDeviceTabKeydown`: arrows move by one, Home and End go
/// to the ends, and the target wraps around the session count.
pub fn device_tab_key_action(key: &str, index: usize, session_count: usize) -> DeviceTabKeyAction {
    let target: i64 = match key {
        "ArrowLeft" => index as i64 - 1,
        "ArrowRight" => index as i64 + 1,
        "Home" => 0,
        "End" => session_count as i64 - 1,
        _ => return DeviceTabKeyAction::Ignore,
    };
    let select = if session_count > 0 {
        let count = session_count as i64;
        Some(((target + count) % count) as usize)
    } else {
        None
    };
    DeviceTabKeyAction::Navigate { select }
}

/// Whether a confirmation prompt is open, which the organizer has
/// to stay inert for. Unmounting the panel clears it.
pub fn prompt_open(session_to_open: bool, session_to_delete: bool) -> bool {
    session_to_open || session_to_delete
}

/// The delete button's label: `Delete: <session label>`, or empty
/// with no active session. The words come from the caller's i18n
/// and session-label formatting.
pub fn delete_label(delete_word: &str, session_label: Option<&str>) -> String {
    match session_label {
        Some(label) => format!("{delete_word}: {label}"),
        None => String::new(),
    }
}

/// What answering the open-all confirmation does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenAllPromptAction {
    /// An open is already running; the answer is ignored and the
    /// prompt stays.
    IgnoreWhileOpening,
    /// Cancel, or no session: the prompt closes, nothing opens.
    CloseOnly,
    /// Open every tab of the session, then close the prompt.
    Open,
}

/// `handleOpenAllPrompt`.
pub fn open_all_prompt_action(
    is_opening: bool,
    option: &str,
    has_session: bool,
) -> OpenAllPromptAction {
    if is_opening {
        OpenAllPromptAction::IgnoreWhileOpening
    } else if option != "open" || !has_session {
        OpenAllPromptAction::CloseOnly
    } else {
        OpenAllPromptAction::Open
    }
}

/// What answering the delete confirmation does. The prompt always
/// closes first, synchronously, since deleting the last session
/// can unmount the panel in the same render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletePromptAction {
    /// Cancel, or no session: nothing is deleted.
    CloseOnly,
    /// Delete the session.
    Delete,
}

/// `handleDeletePrompt`.
pub fn delete_prompt_action(option: &str, has_session: bool) -> DeletePromptAction {
    if option != "delete" || !has_session {
        DeletePromptAction::CloseOnly
    } else {
        DeletePromptAction::Delete
    }
}

/// The confirmation options in order, with their icons: the
/// destructive or confirming choice first, Cancel second.
pub const OPEN_ALL_OPTIONS: [(&str, &str); 2] = [("open", "folder-open"), ("cancel", "xmark")];
/// The delete confirmation's options; the first is destructive.
pub const DELETE_OPTIONS: [(&str, &str); 2] = [("delete", "trash"), ("cancel", "xmark")];

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<String> {
        vec![
            session_key("phone", "s1"),
            session_key("laptop", "s2"),
            session_key("tablet", "s3"),
        ]
    }

    #[test]
    fn ids_and_keys_are_built_from_their_parts() {
        assert_eq!(session_key("phone", "s1"), "phone:s1");
        assert_eq!(id_prefix(":r0:"), "synced-session-r0");
        assert_eq!(panel_id("synced-session-r0"), "synced-session-r0-panel");
        assert_eq!(
            device_tab_id("synced-session-r0", 2),
            "synced-session-r0-tab-2"
        );
    }

    #[test]
    fn active_session_falls_back_to_the_first() {
        let keys = keys();
        assert_eq!(active_session_index(&keys, Some("laptop:s2")), Some(1));
        assert_eq!(active_session_index(&keys, Some("gone:s9")), Some(0));
        assert_eq!(active_session_index(&keys, None), Some(0));
        assert_eq!(active_session_index(&[], Some("phone:s1")), None);
        assert_eq!(active_index(&keys, Some("tablet:s3")), 2);
        assert_eq!(active_index(&[], None), 0);
    }

    #[test]
    fn visible_tabs_replace_the_full_list_even_when_empty() {
        let tabs = [1, 2, 3];
        let visible = [2];
        assert_eq!(active_tabs(Some(&visible), Some(&tabs)), [2]);
        assert_eq!(active_tabs(Some(&[]), Some(&tabs)), [] as [i32; 0]);
        assert_eq!(active_tabs(None, Some(&tabs)), [1, 2, 3]);
        assert_eq!(active_tabs::<i32>(None, None), [] as [i32; 0]);
    }

    #[test]
    fn device_tab_keyboard_wraps() {
        assert_eq!(device_tab_index(true), 0);
        assert_eq!(device_tab_index(false), -1);
        assert_eq!(
            device_tab_key_action("ArrowLeft", 0, 3),
            DeviceTabKeyAction::Navigate { select: Some(2) }
        );
        assert_eq!(
            device_tab_key_action("ArrowRight", 2, 3),
            DeviceTabKeyAction::Navigate { select: Some(0) }
        );
        assert_eq!(
            device_tab_key_action("Home", 2, 3),
            DeviceTabKeyAction::Navigate { select: Some(0) }
        );
        assert_eq!(
            device_tab_key_action("End", 0, 3),
            DeviceTabKeyAction::Navigate { select: Some(2) }
        );
        assert_eq!(
            device_tab_key_action("ArrowRight", 0, 0),
            DeviceTabKeyAction::Navigate { select: None }
        );
        assert_eq!(
            device_tab_key_action("Enter", 0, 3),
            DeviceTabKeyAction::Ignore
        );
    }

    #[test]
    fn prompt_rules_and_labels() {
        assert!(prompt_open(true, false));
        assert!(prompt_open(false, true));
        assert!(!prompt_open(false, false));
        assert_eq!(delete_label("Delete", Some("Phone")), "Delete: Phone");
        assert_eq!(delete_label("Delete", None), "");
        assert_eq!(
            open_all_prompt_action(true, "open", true),
            OpenAllPromptAction::IgnoreWhileOpening
        );
        assert_eq!(
            open_all_prompt_action(false, "cancel", true),
            OpenAllPromptAction::CloseOnly
        );
        assert_eq!(
            open_all_prompt_action(false, "open", false),
            OpenAllPromptAction::CloseOnly
        );
        assert_eq!(
            open_all_prompt_action(false, "open", true),
            OpenAllPromptAction::Open
        );
        assert_eq!(
            delete_prompt_action("delete", true),
            DeletePromptAction::Delete
        );
        assert_eq!(
            delete_prompt_action("cancel", true),
            DeletePromptAction::CloseOnly
        );
        assert_eq!(
            delete_prompt_action("delete", false),
            DeletePromptAction::CloseOnly
        );
    }
}
