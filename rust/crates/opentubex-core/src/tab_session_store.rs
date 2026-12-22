//! Copying a tab session under new tab ids, ported from
//! `copyTabSessionWithNewIds` in `src/main/tabs/TabSessionStore.js`. The
//! test mirrors the copy case in `tests/unit/tab-session-store.test.mjs`.
//!
//! Only the copy is ported: loading, saving and replacing sessions stay
//! with the caller's datastore, which also keeps the session's other fields
//! (the copy has no session id) and generates the new ids (the JS calls
//! `randomUUID` once per tab, in tab order).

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
}
