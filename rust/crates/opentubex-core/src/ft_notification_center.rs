//! Port of the pure logic in
//! `src/renderer/components/FtNotificationCenter/FtNotificationCenter.vue`:
//! the unread badge and bell icon, header actions, optimistic pending
//! reads/removals, and the new-notification wiggle decision.
//!
//! Caller boundary: Vue, i18n, the notification history store, timers, and
//! DOM focus stay with the caller. It passes entry ids and read flags in
//! and performs the saves these decisions describe.

/// One notification row as far as this logic cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationEntry {
    pub id: String,
    pub read: bool,
}

pub fn unread_count(entries: &[NotificationEntry]) -> usize {
    entries.iter().filter(|entry| !entry.read).count()
}

/// The bell icon name: filled with unread entries, plain with only read
/// ones, outlined when empty.
pub fn bell_icon(entries: &[NotificationEntry]) -> &'static str {
    if unread_count(entries) > 0 {
        "bell"
    } else if entries.is_empty() {
        "bell-outline"
    } else {
        "bell-plain"
    }
}

/// The `data-unread-count` badge: hidden at zero, capped at `99+`.
pub fn unread_badge(unread: usize) -> Option<String> {
    if unread == 0 {
        None
    } else if unread > 99 {
        Some("99+".to_string())
    } else {
        Some(unread.to_string())
    }
}

/// The button's i18n label key; the unread variant takes the count.
pub fn button_label_key(unread: usize) -> &'static str {
    if unread > 0 {
        "Notification Center.Notifications With Unread"
    } else {
        "Notification Center.Notifications"
    }
}

/// A header action button, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderAction {
    MarkAllAsRead,
    ClearAll,
}

impl HeaderAction {
    pub fn label_key(self) -> &'static str {
        match self {
            HeaderAction::MarkAllAsRead => "Notification Center.Mark All as Read",
            HeaderAction::ClearAll => "Notification Center.Clear All",
        }
    }

    pub fn icon(self) -> [&'static str; 2] {
        match self {
            HeaderAction::MarkAllAsRead => ["fas", "check-double"],
            HeaderAction::ClearAll => ["fas", "trash"],
        }
    }
}

/// `headerActions`: mark-all only with unread entries, clear-all only
/// with any entries.
pub fn header_actions(entries: &[NotificationEntry]) -> Vec<HeaderAction> {
    let mut actions = Vec::new();
    if unread_count(entries) > 0 {
        actions.push(HeaderAction::MarkAllAsRead);
    }
    if !entries.is_empty() {
        actions.push(HeaderAction::ClearAll);
    }
    actions
}

/// Changes the history has not confirmed yet. The list shows them right
/// away and keeps them in updates already on their way, so a cleared entry
/// does not come back. With nothing pending the input is returned as-is.
pub fn apply_pending_changes(
    entries: &[NotificationEntry],
    pending_reads: &[&str],
    pending_removals: &[&str],
) -> Vec<NotificationEntry> {
    if pending_reads.is_empty() && pending_removals.is_empty() {
        return entries.to_vec();
    }
    entries
        .iter()
        .filter(|entry| !pending_removals.contains(&entry.id.as_str()))
        .map(|entry| {
            if !entry.read && pending_reads.contains(&entry.id.as_str()) {
                NotificationEntry {
                    id: entry.id.clone(),
                    read: true,
                }
            } else {
                entry.clone()
            }
        })
        .collect()
}

/// The ids `markRead` tracks as pending: one entry, or every unread entry
/// when marking all read (`entry === null`).
pub fn mark_read_ids<'a>(
    entries: &'a [NotificationEntry],
    entry_id: Option<&'a str>,
) -> Vec<&'a str> {
    match entry_id {
        Some(id) => vec![id],
        None => entries
            .iter()
            .filter(|entry| !entry.read)
            .map(|entry| entry.id.as_str())
            .collect(),
    }
}

/// The ids `clear` tracks as pending removals: every entry.
pub fn clear_ids(entries: &[NotificationEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.id.as_str()).collect()
}

/// Whether an incoming entry list wiggles the bell: only after the initial
/// load, only without reduced motion, and only for an unread entry whose
/// id was not already shown. Notifications collected while the bell loads
/// are not new to the user.
pub fn should_wiggle(
    loaded: bool,
    reduced_motion: bool,
    known_ids: &[&str],
    incoming: &[NotificationEntry],
) -> bool {
    loaded
        && !reduced_motion
        && incoming
            .iter()
            .any(|entry| !entry.read && !known_ids.contains(&entry.id.as_str()))
}

/// Background tabs leave the list open for more; a foreground open hides
/// the dropdown.
pub fn hides_dropdown_on_opened_in_tab(background: bool) -> bool {
    !background
}

/// An opened entry is marked read only when it was unread.
pub fn marks_read_on_opened_in_tab(entry_read: bool) -> bool {
    !entry_read
}

/// Becoming visible collects the history again; hiding does not.
pub fn collects_on_visibility_change(app_hidden: bool) -> bool {
    !app_hidden
}

/// The initial list only applies when no update arrived while it loaded.
pub fn applies_initial_list(updated_during_load: bool) -> bool {
    !updated_during_load
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<NotificationEntry> {
        vec![
            NotificationEntry {
                id: "a".into(),
                read: false,
            },
            NotificationEntry {
                id: "b".into(),
                read: true,
            },
            NotificationEntry {
                id: "c".into(),
                read: false,
            },
        ]
    }

    #[test]
    fn unread_badge_and_icon() {
        assert_eq!(unread_count(&entries()), 2);
        assert_eq!(unread_count(&[]), 0);
        assert_eq!(bell_icon(&entries()), "bell");
        assert_eq!(
            bell_icon(&[NotificationEntry {
                id: "a".into(),
                read: true
            }]),
            "bell-plain"
        );
        assert_eq!(bell_icon(&[]), "bell-outline");
        assert_eq!(unread_badge(0), None);
        assert_eq!(unread_badge(1).as_deref(), Some("1"));
        assert_eq!(unread_badge(99).as_deref(), Some("99"));
        assert_eq!(unread_badge(100).as_deref(), Some("99+"));
        assert_eq!(
            button_label_key(2),
            "Notification Center.Notifications With Unread"
        );
        assert_eq!(button_label_key(0), "Notification Center.Notifications");
    }

    #[test]
    fn header_actions_follow_state() {
        assert_eq!(
            header_actions(&entries()),
            vec![HeaderAction::MarkAllAsRead, HeaderAction::ClearAll]
        );
        assert_eq!(
            header_actions(&[NotificationEntry {
                id: "a".into(),
                read: true
            }]),
            vec![HeaderAction::ClearAll]
        );
        assert_eq!(header_actions(&[]), Vec::new());
        assert_eq!(HeaderAction::MarkAllAsRead.icon(), ["fas", "check-double"]);
        assert_eq!(
            HeaderAction::ClearAll.label_key(),
            "Notification Center.Clear All"
        );
    }

    #[test]
    fn pending_changes_apply_optimistically() {
        let entries = entries();
        assert_eq!(apply_pending_changes(&entries, &[], &[]), entries);
        let shown = apply_pending_changes(&entries, &["a"], &["c"]);
        assert_eq!(
            shown,
            vec![
                NotificationEntry {
                    id: "a".into(),
                    read: true
                },
                NotificationEntry {
                    id: "b".into(),
                    read: true
                },
            ]
        );
        // Pending ids that match nothing change nothing.
        assert_eq!(apply_pending_changes(&entries, &["z"], &["y"]), entries);
        // A pending read on an already-read entry keeps it read.
        let shown = apply_pending_changes(&entries, &["b"], &[]);
        assert!(shown[1].read);
    }

    #[test]
    fn tracked_ids() {
        let entries = entries();
        assert_eq!(mark_read_ids(&entries, Some("b")), vec!["b"]);
        assert_eq!(mark_read_ids(&entries, None), vec!["a", "c"]);
        assert_eq!(clear_ids(&entries), vec!["a", "b", "c"]);
        assert_eq!(mark_read_ids(&[], None), Vec::<&str>::new());
    }

    #[test]
    fn wiggle_only_for_new_unread_after_load() {
        let incoming = entries();
        assert!(should_wiggle(true, false, &["b"], &incoming));
        assert!(!should_wiggle(false, false, &[], &incoming));
        assert!(!should_wiggle(true, true, &[], &incoming));
        assert!(!should_wiggle(true, false, &["a", "b", "c"], &incoming));
        // A new but already-read entry does not wiggle.
        let read_only = vec![NotificationEntry {
            id: "d".into(),
            read: true,
        }];
        assert!(!should_wiggle(true, false, &[], &read_only));
    }

    #[test]
    fn open_and_visibility_decisions() {
        assert!(hides_dropdown_on_opened_in_tab(false));
        assert!(!hides_dropdown_on_opened_in_tab(true));
        assert!(marks_read_on_opened_in_tab(false));
        assert!(!marks_read_on_opened_in_tab(true));
        assert!(collects_on_visibility_change(false));
        assert!(!collects_on_visibility_change(true));
        assert!(applies_initial_list(false));
        assert!(!applies_initial_list(true));
    }
}
