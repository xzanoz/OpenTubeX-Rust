//! Copying a tab session under new tab ids, ported from
//! `copyTabSessionWithNewIds` in `src/main/tabs/TabSessionStore.js`. The
//! test mirrors the copy case in `tests/unit/tab-session-store.test.mjs`.
//!
//! Only the copy is ported: loading, saving and replacing sessions stay
//! with the caller's datastore, which also keeps the session's other fields
//! (the copy has no session id) and generates the new ids (the JS calls
//! `randomUUID` once per tab, in tab order).
//!
//! The persisted-session sanitizer below is the one implementation the
//! web persist layer and the Tauri shell both call, so the two stores
//! cannot drift apart: incognito and malformed tabs never reach disk,
//! duplicate open ids keep the first tab, the open list caps at
//! [`MAX_SESSION_TABS`] keeping the active tab even past the cap, a
//! stale active id falls back to the first tab, and the closed stack
//! caps at the newest [`MAX_CLOSED_TABS`] with a repeated id keeping
//! its newest entry and an id that is open again dropping out before
//! the cap, so it never eats a closed slot. Callers keep only their
//! own shape: JSON field names and defaults, and whether an empty
//! open list means no session at all (the shell) or an empty one
//! (the web).

/// A tab's `placementOpenerTabId`: absent, `null`, or a tab id. Only a
/// string is remapped; anything else is copied as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementOpener {
    Absent,
    Null,
    Id(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTab<T> {
    pub id: Option<String>,
    pub placement_opener_tab_id: PlacementOpener,
    /// The tab's remaining fields, copied unchanged.
    pub data: T,
}

/// The session's `activeTabId`: absent, or a string remapped through the
/// new ids (`None` inside when it names no copied tab, as the JS leaves it
/// `undefined`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveTabId {
    Absent,
    Id(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedSession<T> {
    pub tabs: Vec<SessionTab<T>>,
    pub active_tab_id: ActiveTabId,
}

pub fn copy_tab_session_with_new_ids<T: Clone>(
    tabs: &[SessionTab<T>],
    active_tab_id: Option<&str>,
    mut new_id: impl FnMut() -> String,
) -> CopiedSession<T> {
    // A JS `Map` keyed by the old ids: a repeated id keeps the last new id
    // generated for it, and every tab with that id gets it.
    let mut ids: Vec<(Option<String>, String)> = Vec::with_capacity(tabs.len());
    for tab in tabs {
        let generated = new_id();
        match ids.iter_mut().find(|(old, _)| *old == tab.id) {
            Some((_, existing)) => *existing = generated,
            None => ids.push((tab.id.clone(), generated)),
        }
    }
    let lookup = |old: &str| {
        ids.iter()
            .find(|(id, _)| id.as_deref() == Some(old))
            .map(|(_, new)| new.clone())
    };

    CopiedSession {
        tabs: tabs
            .iter()
            .map(|tab| SessionTab {
                id: ids
                    .iter()
                    .find(|(old, _)| *old == tab.id)
                    .map(|(_, new)| new.clone()),
                placement_opener_tab_id: match &tab.placement_opener_tab_id {
                    PlacementOpener::Id(opener) => match lookup(opener) {
                        Some(new) => PlacementOpener::Id(new),
                        None => PlacementOpener::Null,
                    },
                    other => other.clone(),
                },
                data: tab.data.clone(),
            })
            .collect(),
        active_tab_id: match active_tab_id {
            Some(active) => ActiveTabId::Id(lookup(active)),
            None => ActiveTabId::Absent,
        },
    }
}

/// Open tabs kept in a persisted session.
pub const MAX_SESSION_TABS: usize = 200;
/// Closed tabs kept for reopen. The newest entries win: reopen
/// pops from the end.
pub const MAX_CLOSED_TABS: usize = 50;

/// One tab as a caller holds it before sanitizing, borrowed so a
/// caller with a list far past the caps (a renderer handing the
/// shell its session, a stored document) pays no string copies for
/// entries the sanitizer drops or never reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPersistedTab<'a> {
    pub id: &'a str,
    pub url: &'a str,
    pub title: &'a str,
    pub is_pinned: bool,
    pub is_incognito: bool,
}

/// One tab in a persisted session: its route (`url`), title, and
/// pinned flag. Sanitized tabs are never incognito, so the flag
/// does not ride along.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersistedTab {
    pub id: String,
    pub url: String,
    pub title: String,
    pub is_pinned: bool,
    pub is_incognito: bool,
}

impl PersistedTab {
    /// This tab as sanitizer input.
    pub fn raw(&self) -> RawPersistedTab<'_> {
        RawPersistedTab {
            id: &self.id,
            url: &self.url,
            title: &self.title,
            is_pinned: self.is_pinned,
            is_incognito: self.is_incognito,
        }
    }
}

/// The persisted multi-tab session: the tab list in display order
/// and which tab is active. `active_tab_id` is `None` only when
/// there are no tabs; sanitizing points a stale or incognito
/// active id at the first remaining tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersistedTabState {
    pub tabs: Vec<PersistedTab>,
    pub active_tab_id: Option<String>,
}

/// One tab normalized for storage, or `None` when it must not
/// reach disk: incognito, or malformed (empty or overlong id/url,
/// whitespace or control characters in the id, control characters
/// in the url). Titles lose control characters (a stored title is
/// shown in the tab strip, where a newline or escape sequence only
/// spoofs the label) before truncating, so controls cannot eat
/// the length budget.
fn sanitize_tab(tab: RawPersistedTab<'_>) -> Option<PersistedTab> {
    if tab.is_incognito
        || tab.id.is_empty()
        || tab.id.len() > 128
        || tab.id.chars().any(|c| c.is_control() || c.is_whitespace())
        || tab.url.is_empty()
        || tab.url.len() > 4096
        || tab.url.chars().any(char::is_control)
    {
        return None;
    }
    Some(PersistedTab {
        id: tab.id.to_owned(),
        url: tab.url.to_owned(),
        title: tab
            .title
            .chars()
            .filter(|c| !c.is_control())
            .take(500)
            .collect(),
        is_pinned: tab.is_pinned,
        is_incognito: false,
    })
}

/// The open tab list, in display order: malformed and incognito
/// tabs drop out (see `sanitize_tab`), duplicate ids keep the
/// first, the list caps at [`MAX_SESSION_TABS`] keeping the active
/// tab even past the cap (it replaces the last kept tab;
/// truncating the tail would silently restore the first tab
/// instead), and a stale active id falls back to the first tab.
pub fn sanitize_persisted_tab_state<'a>(
    tabs: impl IntoIterator<Item = RawPersistedTab<'a>>,
    active_tab_id: Option<&str>,
) -> PersistedTabState {
    let mut kept: Vec<PersistedTab> = Vec::new();
    let mut active_overflow: Option<PersistedTab> = None;
    for tab in tabs {
        // Skip entries the sanitizer would drop anyway (a
        // duplicate id, or past the cap and not the active tab)
        // before paying to sanitize them: only the active tab
        // beyond the cap is worth looking at. An id whose first
        // entry was invalid is not kept, so a later valid entry
        // with that id still counts.
        if kept.iter().any(|seen| seen.id == tab.id)
            || active_overflow
                .as_ref()
                .is_some_and(|held| held.id == tab.id)
            || (kept.len() >= MAX_SESSION_TABS && Some(tab.id) != active_tab_id)
        {
            continue;
        }
        let Some(tab) = sanitize_tab(tab) else {
            continue;
        };
        if kept.len() >= MAX_SESSION_TABS {
            active_overflow = Some(tab);
            continue;
        }
        kept.push(tab);
    }
    if let Some(active) = active_overflow {
        *kept.last_mut().expect("capped list is not empty") = active;
    }
    let active_tab_id = active_tab_id
        .filter(|id| kept.iter().any(|tab| tab.id == *id))
        .map(str::to_owned)
        .or_else(|| kept.first().map(|tab| tab.id.clone()));
    PersistedTabState {
        tabs: kept,
        active_tab_id,
    }
}

/// The closed-tab stack, oldest first so reopening pops the last
/// entry. `tabs` arrives newest first and is only pulled until
/// the cap fills: the first entry met for an id is its last (the
/// one reopening would use), an id open again is not a closed tab
/// and must not eat a cap slot, and a list far past the cap never
/// accumulates in memory just to be drained.
pub fn sanitize_closed_tabs<'a>(
    tabs: impl IntoIterator<Item = RawPersistedTab<'a>>,
    open: &[PersistedTab],
) -> Vec<PersistedTab> {
    let mut kept: Vec<PersistedTab> = Vec::new();
    for tab in tabs {
        if kept.len() >= MAX_CLOSED_TABS {
            break;
        }
        let Some(tab) = sanitize_tab(tab) else {
            continue;
        };
        if open.iter().any(|held| held.id == tab.id) || kept.iter().any(|seen| seen.id == tab.id) {
            continue;
        }
        kept.push(tab);
    }
    kept.reverse();
    kept
}

/// A whole persisted session: the open list in display order and
/// the closed stack newest first, sanitized against the open
/// tabs that survive, so a closed entry naming a dropped open tab
/// still counts and one naming a kept tab never eats a cap slot.
pub fn sanitize_tab_session<'a>(
    tabs: impl IntoIterator<Item = RawPersistedTab<'a>>,
    active_tab_id: Option<&str>,
    closed: impl IntoIterator<Item = RawPersistedTab<'a>>,
) -> (PersistedTabState, Vec<PersistedTab>) {
    let state = sanitize_persisted_tab_state(tabs, active_tab_id);
    let closed = sanitize_closed_tabs(closed, &state.tabs);
    (state, closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, opener: PlacementOpener) -> SessionTab<String> {
        SessionTab {
            id: Some(id.to_string()),
            placement_opener_tab_id: opener,
            data: format!("https://example.com/{id}"),
        }
    }

    #[test]
    fn a_copied_session_keeps_its_tabs_under_new_ids() {
        let tabs = vec![
            tab("a", PlacementOpener::Absent),
            tab("b", PlacementOpener::Id("a".to_string())),
            tab("c", PlacementOpener::Id("closed".to_string())),
        ];
        let mut next = 0;
        let copy = copy_tab_session_with_new_ids(&tabs, Some("b"), || {
            next += 1;
            format!("new-{next}")
        });
        let ids: Vec<&str> = copy
            .tabs
            .iter()
            .map(|tab| tab.id.as_deref().unwrap())
            .collect();
        assert_eq!(ids, vec!["new-1", "new-2", "new-3"]);
        assert_eq!(
            copy.tabs.iter().map(|tab| &tab.data).collect::<Vec<_>>(),
            tabs.iter().map(|tab| &tab.data).collect::<Vec<_>>()
        );
        assert_eq!(
            copy.active_tab_id,
            ActiveTabId::Id(Some("new-2".to_string()))
        );
        assert_eq!(
            copy.tabs[1].placement_opener_tab_id,
            PlacementOpener::Id("new-1".to_string())
        );
        assert_eq!(copy.tabs[2].placement_opener_tab_id, PlacementOpener::Null);
        assert_eq!(
            copy.tabs[0].placement_opener_tab_id,
            PlacementOpener::Absent
        );
    }

    #[test]
    fn absent_and_unknown_active_ids_and_repeated_tab_ids() {
        let tabs = vec![
            tab("a", PlacementOpener::Null),
            tab("a", PlacementOpener::Absent),
        ];
        let mut next = 0;
        let copy = copy_tab_session_with_new_ids(&tabs, None, || {
            next += 1;
            format!("new-{next}")
        });
        // Both tabs share the last id generated for "a", as the JS Map does.
        assert_eq!(copy.tabs[0].id.as_deref(), Some("new-2"));
        assert_eq!(copy.tabs[1].id.as_deref(), Some("new-2"));
        assert_eq!(copy.tabs[0].placement_opener_tab_id, PlacementOpener::Null);
        assert_eq!(copy.active_tab_id, ActiveTabId::Absent);

        let copy = copy_tab_session_with_new_ids(&tabs, Some("gone"), || "x".to_string());
        assert_eq!(copy.active_tab_id, ActiveTabId::Id(None));
    }

    fn raw<'a>(id: &'a str, url: &'a str) -> RawPersistedTab<'a> {
        RawPersistedTab {
            id,
            url,
            title: "",
            is_pinned: false,
            is_incognito: false,
        }
    }

    #[test]
    fn sanitizer_drops_incognito_and_malformed_and_keeps_first_duplicate() {
        let mut secret = raw("secret", "/watch/private");
        secret.is_incognito = true;
        let mut spoofed = raw("a", "/");
        spoofed.title = "Home\n\u{1b}[31m";
        spoofed.is_pinned = true;
        let (state, closed) = sanitize_tab_session(
            [
                spoofed,
                secret,
                raw("a", "/duplicate"),
                raw("", "/no-id"),
                raw("has space", "/x"),
                raw("b", ""),
                raw("c", "/ok"),
            ],
            // Active pointed at the dropped incognito tab.
            Some("secret"),
            [raw("x", "/closed")],
        );
        let ids: Vec<&str> = state.tabs.iter().map(|tab| tab.id.as_str()).collect();
        assert_eq!(ids, ["a", "c"]);
        assert_eq!(state.tabs[0].url, "/");
        assert_eq!(state.tabs[0].title, "Home[31m");
        assert!(state.tabs[0].is_pinned);
        assert_eq!(state.active_tab_id.as_deref(), Some("a"));
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].id, "x");
    }

    #[test]
    fn sanitizer_cap_keeps_active_and_closed_open_ids_eat_no_slot() {
        let open: Vec<(String, String)> = (0..MAX_SESSION_TABS + 5)
            .map(|n| (n.to_string(), "/x".to_string()))
            .collect();
        let active = (MAX_SESSION_TABS + 4).to_string();
        // The newest closed entries name tabs that are open
        // again; filtering them after the cap would keep only
        // the rest of the capped tail and lose the oldest
        // closes that still fit.
        let closed: Vec<(String, String)> = (0..MAX_CLOSED_TABS + 5)
            .map(|n| (format!("c{n}"), "/x".to_string()))
            .chain((0..5).map(|n| (n.to_string(), "/open-again".to_string())))
            .collect();
        let (state, closed) = sanitize_tab_session(
            open.iter().map(|(id, url)| raw(id, url)),
            Some(&active),
            closed.iter().rev().map(|(id, url)| raw(id, url)),
        );
        assert_eq!(state.tabs.len(), MAX_SESSION_TABS);
        assert_eq!(state.active_tab_id.as_deref(), Some(active.as_str()));
        assert_eq!(closed.len(), MAX_CLOSED_TABS);
        assert_eq!(closed[0].id, "c5");
        assert_eq!(
            closed[MAX_CLOSED_TABS - 1].id,
            format!("c{}", MAX_CLOSED_TABS + 4)
        );
    }

    #[test]
    fn closed_repeated_id_keeps_newest_and_invalid_first_open_id_recovers() {
        let closed = [raw("c10", "/old"), raw("c11", "/x"), raw("c10", "/newest")];
        let kept = sanitize_closed_tabs(closed.iter().rev().copied(), &[]);
        let ids: Vec<(&str, &str)> = kept
            .iter()
            .map(|tab| (tab.id.as_str(), tab.url.as_str()))
            .collect();
        assert_eq!(ids, [("c11", "/x"), ("c10", "/newest")]);

        // A malformed first entry does not block a later valid
        // tab with the same id, even past the cap for the active.
        let mut open: Vec<(String, String)> = (0..MAX_SESSION_TABS)
            .map(|n| (n.to_string(), "/x".to_string()))
            .collect();
        open.push(("active".to_string(), String::new()));
        open.push(("active".to_string(), "/valid".to_string()));
        open.push(("active".to_string(), "/duplicate".to_string()));
        let state =
            sanitize_persisted_tab_state(open.iter().map(|(id, url)| raw(id, url)), Some("active"));
        assert_eq!(state.tabs.len(), MAX_SESSION_TABS);
        assert_eq!(state.tabs[MAX_SESSION_TABS - 1].url, "/valid");
        assert_eq!(state.active_tab_id.as_deref(), Some("active"));
    }
}
