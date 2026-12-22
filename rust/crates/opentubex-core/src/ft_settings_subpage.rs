//! Port of `src/renderer/components/FtSettingsSubpage/FtSettingsSubpage.vue`
//! (pure logic).
//!
//! Caller boundary: the `Teleport`s, the injected settings window,
//! the watcher registration, and emitting `close` stay with the
//! caller; it feeds the props and the window's `isCurrent` result in
//! and performs the returned actions. There is no JavaScript unit
//! test for this component; the tests below follow the source
//! branches.

/// `settingsSubpageKey` from
/// `src/renderer/components/FtSettingsSubpage/settingsSubpage.js`:
/// the description of the unique `Symbol('settingsSubpage')`
/// injection key. Identity stays with the caller, which owns the
/// actual symbol; only the description is data.
pub const SETTINGS_SUBPAGE_KEY_DESCRIPTION: &str = "settingsSubpage";

pub const DEFAULT_GROW_WITH_CONTENT: bool = false;
pub const DEFAULT_FLUSH: bool = false;
pub const CLOSE_EVENT: &str = "close";

/// `isCurrent`: `settingsWindow.isCurrent?.(close) ?? true`. A window
/// without the method, or one answering `null`/`undefined`, counts as
/// current; only an explicit `false` means another subpage opened on
/// top of this one.
pub fn is_current(window_answer: Option<bool>) -> bool {
    window_answer.unwrap_or(true)
}

/// The breadcrumb action teleports only while this subpage is both
/// open and the current one.
pub fn shows_breadcrumb_action(open: bool, current: bool) -> bool {
    open && current
}

/// The content teleports whenever the subpage is open; a subpage
/// that opened another one stays mounted underneath it.
pub fn mounts_content(open: bool) -> bool {
    open
}

/// `v-show="isCurrent"`: mounted content is visible only while
/// current.
pub fn content_visible(current: bool) -> bool {
    current
}

/// The content classes: `settingsSubpageContent`, `growWithContent`
/// when set, and `spansPadding` unless `flush`.
pub fn content_classes(grow_with_content: bool, flush: bool) -> Vec<&'static str> {
    let mut classes = vec!["settingsSubpageContent"];
    if grow_with_content {
        classes.push("growWithContent");
    }
    if !flush {
        classes.push("spansPadding");
    }
    classes
}

/// The teleport selector for a window target id: `#${targetId}`.
pub fn teleport_target(target_id: &str) -> String {
    format!("#{target_id}")
}

/// What the watcher on `[open, title, icon, flush]` tells the
/// settings window. It runs immediately on setup, so an initially
/// closed subpage still reports `Close`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowAction<'a> {
    Open {
        title: &'a str,
        icon: Option<&'a [&'a str]>,
        flush: bool,
    },
    Close,
}

pub fn watch_action<'a>(
    open: bool,
    title: &'a str,
    icon: Option<&'a [&'a str]>,
    flush: bool,
) -> WindowAction<'a> {
    if open {
        WindowAction::Open { title, icon, flush }
    } else {
        WindowAction::Close
    }
}

/// Unmounting always reports `close` to the window, whether or not
/// the subpage was open.
pub fn unmount_action() -> WindowAction<'static> {
    WindowAction::Close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_defaults_to_true_without_an_explicit_false() {
        assert!(is_current(None));
        assert!(is_current(Some(true)));
        assert!(!is_current(Some(false)));
    }

    #[test]
    fn breadcrumb_needs_open_and_current_content_only_open() {
        assert!(shows_breadcrumb_action(true, true));
        assert!(!shows_breadcrumb_action(true, false));
        assert!(!shows_breadcrumb_action(false, true));
        assert!(!shows_breadcrumb_action(false, false));
        assert!(mounts_content(true));
        assert!(!mounts_content(false));
        assert!(content_visible(true));
        assert!(!content_visible(false));
    }

    #[test]
    fn content_classes_follow_grow_and_flush() {
        assert_eq!(
            content_classes(
                std::hint::black_box(DEFAULT_GROW_WITH_CONTENT),
                std::hint::black_box(DEFAULT_FLUSH)
            ),
            ["settingsSubpageContent", "spansPadding"]
        );
        assert_eq!(
            content_classes(true, false),
            ["settingsSubpageContent", "growWithContent", "spansPadding"]
        );
        assert_eq!(content_classes(false, true), ["settingsSubpageContent"]);
        assert_eq!(
            content_classes(true, true),
            ["settingsSubpageContent", "growWithContent"]
        );
    }

    #[test]
    fn teleport_target_is_an_id_selector() {
        assert_eq!(teleport_target("settings-window"), "#settings-window");
        assert_eq!(teleport_target(""), "#");
    }

    #[test]
    fn watcher_opens_with_title_icon_and_flush_or_closes() {
        let icon = ["fas", "gear"];
        assert_eq!(
            watch_action(true, "General", Some(&icon), true),
            WindowAction::Open {
                title: "General",
                icon: Some(&icon),
                flush: true
            }
        );
        assert_eq!(
            watch_action(true, "General", None, false),
            WindowAction::Open {
                title: "General",
                icon: None,
                flush: false
            }
        );
        // Closed reports Close even with a title and icon present,
        // including the immediate first watcher run.
        assert_eq!(
            watch_action(false, "General", Some(&icon), true),
            WindowAction::Close
        );
        assert_eq!(unmount_action(), WindowAction::Close);
    }
}
