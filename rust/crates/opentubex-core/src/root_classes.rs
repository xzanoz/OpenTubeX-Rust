//! Root classes, ported from `src/renderer/helpers/rootClasses.js`:
//! app state that page-wide and teleported styles depend on, as
//! classes on `<html>`. Selecting it with `:has()` on `<html>`,
//! `<body>` or `.app` made Blink recheck the whole document for every
//! DOM change in any tab, so the state is mirrored instead. There is
//! no JavaScript unit test for this module, so the tests below cover
//! the source branches.
//!
//! Caller boundary: the caller owns the DOM: adding and removing the
//! classes on `document.documentElement`, the `MutationObserver`s
//! described by [`MIRROR_OBSERVERS`], and the reactive watch behind
//! [`RootClassWatcher`]. This module only counts the holders of each
//! class and decides which root classes are on.

use std::collections::HashMap;

/// The `.app` layout classes mirrored onto `<html>`, as
/// (app class, root class) in the order the JavaScript toggles them.
pub const APP_CLASSES: [(&str, &str); 7] = [
    ("capacitorTabs", "appCapacitorTabs"),
    ("capacitorPhoneLayout", "appPhoneLayout"),
    ("capacitorTabletLayout", "appTabletLayout"),
    ("compactNavigation", "appCompactNavigation"),
    ("floatingNavigation", "appFloatingNavigation"),
    ("topTabs", "appTopTabs"),
    ("bottomTabs", "appBottomTabs"),
];

/// On `<html>` while the app shows its progress bar.
pub const PROGRESS_BAR_ROOT_CLASS: &str = "appProgressBar";
/// On `<html>` while a modal backdrop is in the app or the body.
/// Modal backdrops stay in `.app` or `<body>` until their exit
/// animation ends.
pub const MODAL_BACKDROP_ROOT_CLASS: &str = "appModalBackdrop";
/// On `<html>` while any mobile sheet is open.
pub const MOBILE_SHEET_ROOT_CLASS: &str = "appMobileSheetOpen";

/// Finds a modal backdrop among an element's direct children; the
/// caller queries it on `.app` and on `document.body`.
pub const MODAL_BACKDROP_SELECTOR: &str =
    ":scope > :is(.prompt, .tabOrganizerBackdrop, .commandPaletteBackdrop, .tutorialOverlay, .moreOptionBackdrop)";
/// Finds the app's progress bar among its direct children.
pub const PROGRESS_BAR_SELECTOR: &str = ":scope > .progressBar";
/// Finds an open mobile sheet anywhere in the document. Sheets may be
/// teleported anywhere, so this checks the document rather than one
/// component; handoff sheets do not count.
pub const MOBILE_SHEET_SELECTOR: &str = ".mobileSheet[open]:not(.handoffSheet)";

/// The observers mirroring the app state, as (target, what is
/// observed, what it updates). Observing the DOM keeps every way of
/// changing the state covered, as `:has()` did. Sheets close before
/// unmounting and KeepAlive moves them without closing, so only
/// `open` changes are observed for them.
pub const MIRROR_OBSERVERS: [(&str, &str, &str); 3] = [
    ("app", "class attribute and child list", "app classes"),
    ("body", "child list", "modal backdrop"),
    ("body subtree", "open attribute", "mobile sheet"),
];

/// Every root class the mirror can set, in the order stopping the
/// mirror removes them.
pub fn mirrored_root_classes() -> Vec<&'static str> {
    APP_CLASSES
        .iter()
        .map(|&(_, root_class)| root_class)
        .chain([
            PROGRESS_BAR_ROOT_CLASS,
            MODAL_BACKDROP_ROOT_CLASS,
            MOBILE_SHEET_ROOT_CLASS,
        ])
        .collect()
}

/// The holders of each root class. A class stays on `<html>` until
/// every holder releases it.
#[derive(Debug, Clone, Default)]
pub struct RootClassHolders {
    next_ticket: u64,
    held: HashMap<u64, String>,
    counts: HashMap<String, usize>,
}

impl RootClassHolders {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a class to `<html>` until released. Returns the hold
    /// ticket; the caller adds the class to the root element, as the
    /// JavaScript does on every hold (adding a present class is a
    /// no-op there).
    pub fn hold(&mut self, name: &str) -> u64 {
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.held.insert(ticket, name.to_string());
        *self.counts.entry(name.to_string()).or_insert(0) += 1;
        ticket
    }

    /// Releases a hold. Returns whether the caller now removes the
    /// class from `<html>`: only when its last holder released it.
    /// Releasing the same ticket twice, or an unknown ticket, changes
    /// nothing and returns `None`, as the JavaScript release closure
    /// guards itself with its `held` flag.
    pub fn release(&mut self, ticket: u64) -> Option<bool> {
        let name = self.held.remove(&ticket)?;
        let count = self.counts.get_mut(&name)?;
        *count -= 1;
        if *count > 0 {
            Some(false)
        } else {
            self.counts.remove(&name);
            Some(true)
        }
    }

    /// How many holders a class currently has.
    pub fn holders(&self, name: &str) -> usize {
        self.counts.get(name).copied().unwrap_or(0)
    }
}

/// Holds a root class while a reactive value is true, until the
/// caller's scope ends: the decision half of `useRootClass`. The
/// caller watches the value with `immediate: true` and `flush:
/// 'sync'`, so it calls [`RootClassWatcher::update`] once at once and
/// then on every change, and [`RootClassWatcher::dispose`] when the
/// scope ends.
#[derive(Debug, Clone)]
pub struct RootClassWatcher {
    name: String,
    ticket: Option<u64>,
}

impl RootClassWatcher {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ticket: None,
        }
    }

    /// The watched value is now `active`. Returns whether the caller
    /// adds the class to `<html>` (a hold started) or removes it (the
    /// last holder released), as `(add, remove)`; at most one is true,
    /// and a value that did not change the hold does neither.
    pub fn update(&mut self, active: bool, holders: &mut RootClassHolders) -> (bool, bool) {
        if active && self.ticket.is_none() {
            self.ticket = Some(holders.hold(&self.name));
            (true, false)
        } else if !active {
            match self.ticket.take() {
                Some(ticket) => (false, holders.release(ticket).unwrap_or(false)),
                None => (false, false),
            }
        } else {
            (false, false)
        }
    }

    /// The scope ended: releases the hold if there is one. Returns
    /// whether the caller removes the class from `<html>`. Disposing
    /// twice releases nothing more, as the JavaScript release closure
    /// guards itself even though `useRootClass` keeps calling it.
    pub fn dispose(&mut self, holders: &mut RootClassHolders) -> bool {
        match self.ticket.take() {
            Some(ticket) => holders.release(ticket).unwrap_or(false),
            None => false,
        }
    }
}

/// The root classes mirroring the rendered `.app` layout and its
/// modal backdrops, as (root class, on) toggles in the JavaScript's
/// order: the seven layout classes, the progress bar, then the modal
/// backdrop. `app_classes` are the classes currently on `.app`;
/// `has_modal_backdrop` is whether [`MODAL_BACKDROP_SELECTOR`] matched
/// in the app or in the body.
pub fn app_root_class_toggles(
    app_classes: &[&str],
    has_progress_bar: bool,
    has_modal_backdrop: bool,
) -> Vec<(&'static str, bool)> {
    APP_CLASSES
        .iter()
        .map(|&(app_class, root_class)| (root_class, app_classes.contains(&app_class)))
        .chain([
            (PROGRESS_BAR_ROOT_CLASS, has_progress_bar),
            (MODAL_BACKDROP_ROOT_CLASS, has_modal_backdrop),
        ])
        .collect()
}

/// Mirrors whether any mobile sheet is open on `<html>`, as the
/// (root class, on) toggle. `has_open_mobile_sheet` is whether
/// [`MOBILE_SHEET_SELECTOR`] matched in the document.
pub fn mobile_sheet_root_class_toggle(has_open_mobile_sheet: bool) -> (&'static str, bool) {
    (MOBILE_SHEET_ROOT_CLASS, has_open_mobile_sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_stays_until_every_holder_releases_it() {
        let mut holders = RootClassHolders::new();
        let first = holders.hold("appModalBackdrop");
        let second = holders.hold("appModalBackdrop");
        let other = holders.hold("appProgressBar");
        assert_eq!(holders.holders("appModalBackdrop"), 2);

        assert_eq!(holders.release(first), Some(false));
        assert_eq!(holders.holders("appModalBackdrop"), 1);
        assert_eq!(holders.release(second), Some(true));
        assert_eq!(holders.holders("appModalBackdrop"), 0);
        // Other classes are counted separately.
        assert_eq!(holders.release(other), Some(true));
    }

    #[test]
    fn releasing_twice_or_an_unknown_ticket_changes_nothing() {
        let mut holders = RootClassHolders::new();
        let ticket = holders.hold("appTopTabs");
        assert_eq!(holders.release(ticket), Some(true));
        assert_eq!(holders.release(ticket), None);
        assert_eq!(holders.release(999), None);
        assert_eq!(holders.holders("appTopTabs"), 0);
    }

    #[test]
    fn the_watcher_holds_while_active_and_releases_on_dispose() {
        let mut holders = RootClassHolders::new();
        let mut watcher = RootClassWatcher::new("appCompactNavigation");

        // The immediate watch call with a false value holds nothing.
        assert_eq!(watcher.update(false, &mut holders), (false, false));
        assert_eq!(watcher.update(true, &mut holders), (true, false));
        // Still true: no second hold.
        assert_eq!(watcher.update(true, &mut holders), (false, false));
        assert_eq!(holders.holders("appCompactNavigation"), 1);

        assert_eq!(watcher.update(false, &mut holders), (false, true));
        assert_eq!(watcher.update(false, &mut holders), (false, false));

        assert_eq!(watcher.update(true, &mut holders), (true, false));
        assert!(watcher.dispose(&mut holders));
        assert!(!watcher.dispose(&mut holders));
        assert_eq!(holders.holders("appCompactNavigation"), 0);
    }

    #[test]
    fn the_watcher_shares_the_class_with_other_holders() {
        let mut holders = RootClassHolders::new();
        let manual = holders.hold("appBottomTabs");
        let mut watcher = RootClassWatcher::new("appBottomTabs");

        assert_eq!(watcher.update(true, &mut holders), (true, false));
        // The manual holder keeps the class on.
        assert_eq!(watcher.update(false, &mut holders), (false, false));
        assert_eq!(holders.release(manual), Some(true));
    }

    #[test]
    fn app_toggles_mirror_layout_progress_and_backdrop_in_order() {
        let toggles =
            app_root_class_toggles(&["capacitorTabs", "topTabs", "unrelated"], true, false);
        assert_eq!(
            toggles,
            vec![
                ("appCapacitorTabs", true),
                ("appPhoneLayout", false),
                ("appTabletLayout", false),
                ("appCompactNavigation", false),
                ("appFloatingNavigation", false),
                ("appTopTabs", true),
                ("appBottomTabs", false),
                ("appProgressBar", true),
                ("appModalBackdrop", false),
            ]
        );

        let toggles = app_root_class_toggles(&[], false, true);
        assert_eq!(toggles.iter().filter(|&&(_, on)| on).count(), 1);
        assert_eq!(toggles.last(), Some(&("appModalBackdrop", true)));
    }

    #[test]
    fn the_mobile_sheet_toggle_and_the_stop_list() {
        assert_eq!(
            mobile_sheet_root_class_toggle(true),
            ("appMobileSheetOpen", true)
        );
        assert_eq!(
            mobile_sheet_root_class_toggle(false),
            ("appMobileSheetOpen", false)
        );
        assert_eq!(
            mirrored_root_classes(),
            vec![
                "appCapacitorTabs",
                "appPhoneLayout",
                "appTabletLayout",
                "appCompactNavigation",
                "appFloatingNavigation",
                "appTopTabs",
                "appBottomTabs",
                "appProgressBar",
                "appModalBackdrop",
                "appMobileSheetOpen",
            ]
        );
    }
}
