//! Port of the pure logic in
//! `src/renderer/components/CommentSection/CommentFilterMenu.vue`:
//! which filter rows exist, their checked state and icons, the
//! trigger's appearance, and when the menu closes itself.
//!
//! Caller boundary: the Vue template, focus movement, the phone
//! layout composable, scroll clamping, and translation stay with the
//! caller. This module decides the rows and classes from the props
//! and turns focus and key events into the emits the component makes.

/// The component's props, with their defaults already applied by the
/// caller (`fullscreen`, `can_filter_own_comments`, and
/// `own_comments_only` default to false, thumbnails to empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterMenuProps<'a> {
    pub open: bool,
    pub fullscreen: bool,
    pub channel_thumbnail: &'a str,
    pub creator_comments_only: bool,
    pub can_filter_own_comments: bool,
    pub account_thumbnail: &'a str,
    pub own_comments_only: bool,
    pub timestamp_comments_only: bool,
    pub search_open: bool,
}

/// Any filter on lights the trigger's active class. The own-comments
/// flag counts even when its row is hidden, matching the computed.
pub fn has_active_filters(props: &FilterMenuProps) -> bool {
    props.search_open
        || props.creator_comments_only
        || props.own_comments_only
        || props.timestamp_comments_only
}

/// The trigger button's classes: fullscreen and header variants, plus
/// `active` while a filter is on.
pub fn trigger_classes(props: &FilterMenuProps) -> Vec<&'static str> {
    let mut classes = vec![if props.fullscreen {
        "fullscreenCommentAction"
    } else {
        "commentHeaderIconAction"
    }];
    if has_active_filters(props) {
        classes.push("active");
    }
    classes
}

/// `aria-expanded` is the string form of the open flag.
pub fn aria_expanded(open: bool) -> &'static str {
    if open {
        "true"
    } else {
        "false"
    }
}

/// Clicking the trigger asks the parent to flip `open`.
pub fn on_trigger_click(open: bool) -> bool {
    !open
}

/// How the open menu is presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuContainer {
    /// Phones get a bottom sheet titled with the filters label.
    MobileSheet {
        title_key: &'static str,
        bottom: bool,
    },
    /// Elsewhere a dialog panel; fullscreen adds its own class.
    Panel { fullscreen: bool },
}

pub fn menu_container(phone_layout: bool, fullscreen: bool) -> MenuContainer {
    if phone_layout {
        MenuContainer::MobileSheet {
            title_key: "Comments.Comment filters",
            bottom: true,
        }
    } else {
        MenuContainer::Panel { fullscreen }
    }
}

/// Classes of the panel variant, in template order.
pub fn panel_classes(fullscreen: bool) -> Vec<&'static str> {
    let mut classes = vec!["commentFilterMenu", "panelMenu"];
    if fullscreen {
        classes.push("fullscreenCommentFilterMenu");
    }
    classes
}

/// What a row's leading slot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowIcon<'a> {
    /// A Font Awesome icon name.
    Icon(&'static str),
    /// A thumbnail image, falling back to the circle-user icon.
    Thumbnail {
        src: &'a str,
        fallback: &'static str,
    },
}

/// One checkbox row of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterRow<'a> {
    pub label_key: &'static str,
    pub emit: &'static str,
    pub checked: bool,
    pub icon: RowIcon<'a>,
}

impl FilterRow<'_> {
    /// A check icon trails the label while the row is on.
    pub fn shows_check(&self) -> bool {
        self.checked
    }

    /// `aria-checked` carries the boolean itself in Vue.
    pub fn aria_checked(&self) -> bool {
        self.checked
    }
}

fn thumbnail_or_icon(src: &str) -> RowIcon<'_> {
    if src.is_empty() {
        RowIcon::Icon("circle-user")
    } else {
        RowIcon::Thumbnail {
            src,
            fallback: "circle-user",
        }
    }
}

/// The rows in display order: search, creator, own comments (only
/// when signed in to YouTube), timestamps.
pub fn filter_rows<'a>(props: &FilterMenuProps<'a>) -> Vec<FilterRow<'a>> {
    let mut rows = vec![
        FilterRow {
            label_key: "Comments.Search loaded comments",
            emit: "toggle-search",
            checked: props.search_open,
            icon: RowIcon::Icon("magnifying-glass"),
        },
        FilterRow {
            label_key: "Comments.From creator",
            emit: "toggle-creator",
            checked: props.creator_comments_only,
            icon: thumbnail_or_icon(props.channel_thumbnail),
        },
    ];
    if props.can_filter_own_comments {
        rows.push(FilterRow {
            label_key: "Comments.From you",
            emit: "toggle-own",
            checked: props.own_comments_only,
            icon: thumbnail_or_icon(props.account_thumbnail),
        });
    }
    rows.push(FilterRow {
        label_key: "Comments.Contains timestamps",
        emit: "toggle-timestamps",
        checked: props.timestamp_comments_only,
        icon: RowIcon::Icon("clock"),
    });
    rows
}

/// The emits the component can make.
pub const EMITS: [&str; 5] = [
    "update:open",
    "toggle-search",
    "toggle-creator",
    "toggle-own",
    "toggle-timestamps",
];

/// Focus leaving the whole anchor closes the menu; focus moving
/// inside it, including to the trigger, does not. A `relatedTarget`
/// of `null` (focus went nowhere) counts as leaving, because
/// `contains(null)` is false.
pub fn on_focusout(related_target_inside: Option<bool>) -> Option<bool> {
    match related_target_inside {
        Some(true) => None,
        _ => Some(false),
    }
}

/// Escape closes the menu and returns focus to the trigger; the key
/// handler also stops propagation and prevents the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscapeAction {
    pub emit_open: bool,
    pub focus_trigger: bool,
    pub stop_propagation: bool,
    pub prevent_default: bool,
}

pub fn on_escape() -> EscapeAction {
    EscapeAction {
        emit_open: false,
        focus_trigger: true,
        stop_propagation: true,
        prevent_default: true,
    }
}

/// Opening moves focus to the first row on the next tick; closing
/// through the prop alone moves nothing.
pub fn focus_first_row_on_open(open: bool) -> bool {
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FilterMenuProps<'static> {
        FilterMenuProps {
            open: false,
            fullscreen: false,
            channel_thumbnail: "",
            creator_comments_only: false,
            can_filter_own_comments: false,
            account_thumbnail: "",
            own_comments_only: false,
            timestamp_comments_only: false,
            search_open: false,
        }
    }

    #[test]
    fn active_state_counts_every_flag() {
        assert!(!has_active_filters(&props()));
        for flip in [
            |p: &mut FilterMenuProps| p.search_open = true,
            |p: &mut FilterMenuProps| p.creator_comments_only = true,
            // Counts even though its row is hidden by default.
            |p: &mut FilterMenuProps| p.own_comments_only = true,
            |p: &mut FilterMenuProps| p.timestamp_comments_only = true,
        ] {
            let mut p = props();
            flip(&mut p);
            assert!(has_active_filters(&p));
        }
        // Open and fullscreen alone are not filters.
        let mut p = props();
        p.open = true;
        p.fullscreen = true;
        assert!(!has_active_filters(&p));
    }

    #[test]
    fn trigger_classes_and_expanded() {
        assert_eq!(trigger_classes(&props()), ["commentHeaderIconAction"]);
        let mut p = props();
        p.fullscreen = true;
        p.search_open = true;
        assert_eq!(trigger_classes(&p), ["fullscreenCommentAction", "active"]);
        assert_eq!(aria_expanded(true), "true");
        assert_eq!(aria_expanded(false), "false");
        assert!(on_trigger_click(false));
        assert!(!on_trigger_click(true));
    }

    #[test]
    fn rows_without_sign_in_skip_own_comments() {
        let rows = filter_rows(&props());
        let emits: Vec<&str> = rows.iter().map(|row| row.emit).collect();
        assert_eq!(
            emits,
            ["toggle-search", "toggle-creator", "toggle-timestamps"]
        );
        assert_eq!(rows[1].icon, RowIcon::Icon("circle-user"));
    }

    #[test]
    fn rows_with_sign_in_and_thumbnails() {
        let mut p = props();
        p.can_filter_own_comments = true;
        p.channel_thumbnail = "https://example.com/channel.jpg";
        p.account_thumbnail = "https://example.com/me.jpg";
        p.creator_comments_only = true;
        let rows = filter_rows(&p);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[2].emit, "toggle-own");
        assert_eq!(
            rows[1].icon,
            RowIcon::Thumbnail {
                src: "https://example.com/channel.jpg",
                fallback: "circle-user"
            }
        );
        assert!(rows[1].shows_check());
        assert!(rows[1].aria_checked());
        assert!(!rows[0].shows_check());
    }

    #[test]
    fn container_follows_layout() {
        assert_eq!(
            menu_container(true, true),
            MenuContainer::MobileSheet {
                title_key: "Comments.Comment filters",
                bottom: true
            }
        );
        assert_eq!(
            menu_container(false, true),
            MenuContainer::Panel { fullscreen: true }
        );
        assert_eq!(
            panel_classes(true),
            [
                "commentFilterMenu",
                "panelMenu",
                "fullscreenCommentFilterMenu"
            ]
        );
        assert_eq!(panel_classes(false).len(), 2);
    }

    #[test]
    fn focusout_and_escape_close_the_menu() {
        assert_eq!(on_focusout(Some(true)), None);
        assert_eq!(on_focusout(Some(false)), Some(false));
        // Focus to nowhere still closes.
        assert_eq!(on_focusout(None), Some(false));
        let escape = on_escape();
        assert!(!escape.emit_open);
        assert!(escape.focus_trigger);
        assert!(focus_first_row_on_open(true));
        assert!(!focus_first_row_on_open(false));
    }
}
