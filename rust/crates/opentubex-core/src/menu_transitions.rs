//! Player overflow menu transitions, ported from
//! `src/renderer/helpers/player/menuTransitions.js`.
//!
//! Caller boundary: Shaka, the DOM, mutation and animation observation,
//! and timers stay with the caller, which supplies the element facts these
//! decisions read (containment, classes, running animations) and applies
//! the markers, dataset flags, and style changes they name. The zooms only
//! run while the parent of the new view is marked, so the menu doesn't
//! zoom when it opens or Shaka rebuilds its options later; a marker under
//! which nothing zooms, such as with reduced motion, expires at once. No
//! JavaScript unit test covers this file, so the tests below follow the
//! branches of the source.

pub const MENU_TRANSITION_ATTRIBUTE: &str = "data-ft-menu-transition";
pub const MENU_INSTANT_CLOSE_DATASET: &str = "ftMenuInstantClose";
pub const OVERFLOW_MENU_SELECTOR: &str = ".shaka-overflow-menu";
pub const SUB_MENU_SELECTOR: &str = ".shaka-sub-menu";
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// Which way a menu view zooms into place: into a submenu, or back from
/// one. The marker value is the same word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuZoom {
    In,
    Out,
}

impl MenuZoom {
    pub fn marker(self) -> &'static str {
        match self {
            MenuZoom::In => "in",
            MenuZoom::Out => "out",
        }
    }

    /// The animation name prefix this zoom's animations carry.
    pub fn animation_prefix(self) -> &'static str {
        match self {
            MenuZoom::In => "ft-menu-zoom-in",
            MenuZoom::Out => "ft-menu-zoom-out",
        }
    }
}

/// A submenu opened: mark its container to zoom in, when the event's
/// container is an element the menu contains.
pub fn submenu_open_zoom(container_in_menu: bool) -> Option<MenuZoom> {
    container_in_menu.then_some(MenuZoom::In)
}

/// A submenu closed: mark its container to zoom out. Shaka also sends
/// this when the menu opens or closes, and on every seek bar input, so
/// only a submenu that was open counts (`has_open_submenu`: a direct
/// `.shaka-sub-menu` child without `shaka-hidden`), and only while the
/// menu itself is not hidden. The marker expires in a hidden player,
/// where nothing zooms; checking for that here would restyle the entries
/// Shaka has just shown once without the zoom and once with it.
pub fn submenu_close_zoom(
    container_in_menu: bool,
    has_open_submenu: bool,
    menu_hidden: bool,
) -> Option<MenuZoom> {
    (container_in_menu && has_open_submenu && !menu_hidden).then_some(MenuZoom::Out)
}

/// One class mutation record, as the instant-close check reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassChange {
    pub target_is_menu: bool,
    pub target_is_sub_menu: bool,
    /// The target's old class list did not contain `shaka-hidden`.
    pub was_open: bool,
}

/// Whether a class change record's target was open before it: its old
/// class value, split on spaces, did not contain `shaka-hidden`. A
/// missing old value counts as open, as in the source.
pub fn was_open(old_class_value: Option<&str>) -> bool {
    old_class_value.is_none_or(|value| !value.split(' ').any(|class| class == HIDDEN_CLASS))
}

/// Closing the menu returns it to its entries, which would show while it
/// fades out, so it closes at once from a submenu. Shaka hides the
/// submenu along with the menu, so only their old classes tell: the menu
/// was open and is now hidden, and a submenu was open. The caller sets
/// the instant-close flag and clears it two animation frames later, by
/// which the menu is hidden and can fade again.
pub fn menu_closes_instantly(changes: &[ClassChange], menu_hidden: bool) -> bool {
    menu_hidden
        && changes
            .iter()
            .any(|change| change.target_is_menu && change.was_open)
        && changes
            .iter()
            .any(|change| change.target_is_sub_menu && change.was_open)
}

/// The zoom an ended or cancelled animation belonged to, from its name:
/// `ft-menu-zoom-in` or `ft-menu-zoom-out` at a word boundary.
pub fn ended_zoom(animation_name: &str) -> Option<MenuZoom> {
    for zoom in [MenuZoom::In, MenuZoom::Out] {
        if let Some(rest) = animation_name.strip_prefix(zoom.animation_prefix()) {
            if rest.is_empty()
                || !rest
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Some(zoom);
            }
        }
    }
    None
}

/// Whether a zoom marker is cleared when one of its animations ends.
/// Only the zoom of the current marker clears it, as going back before
/// the submenu has zoomed in cancels that zoom under the new marker. The
/// menu zooms itself for the views of the menu groups in it too, which
/// may have been marked while it zoomed, while on phones the entries of
/// a view with a header action zoom, so the marker stays while a zoom of
/// its kind still runs anywhere in the menu (`same_zoom_running`), and
/// only parents marked with that same zoom are cleared.
pub fn clears_marker(marker: Option<MenuZoom>, ended: MenuZoom, same_zoom_running: bool) -> bool {
    !same_zoom_running && marker == Some(ended)
}

/// Whether a freshly set marker expires once the current task has
/// switched the views: it is still the marker that was set, and no zoom
/// of its kind is running anywhere in the menu. Outside an overflow menu
/// nothing is marked in the first place, which the caller checks.
pub fn marker_expires(
    current_marker: Option<MenuZoom>,
    set_zoom: MenuZoom,
    zoom_running: bool,
) -> bool {
    current_marker == Some(set_zoom) && !zoom_running
}

/// Whether an animation is one whose scale a measurement must undo: the
/// menu opening, or a view zooming. The caller sets `scale: none
/// !important` inline on each such animation's element target, measures,
/// and removes the property again even when measuring fails; inline, as
/// the menu's observers react to its classes.
pub fn measure_undoes_scale(animation_name: &str) -> bool {
    animation_name.starts_with("ft-menu-open") || animation_name.starts_with("ft-menu-zoom-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submenu_events_mark_only_contained_containers() {
        assert_eq!(submenu_open_zoom(true), Some(MenuZoom::In));
        assert_eq!(submenu_open_zoom(false), None);
        assert_eq!(submenu_close_zoom(true, true, false), Some(MenuZoom::Out));
        // Seek bar input and menu open/close: no open submenu, no marker.
        assert_eq!(submenu_close_zoom(true, false, false), None);
        assert_eq!(submenu_close_zoom(false, true, false), None);
        assert_eq!(submenu_close_zoom(true, true, true), None);
    }

    #[test]
    fn menu_closes_instantly_only_from_an_open_submenu() {
        let menu = ClassChange {
            target_is_menu: true,
            target_is_sub_menu: false,
            was_open: true,
        };
        let submenu = ClassChange {
            target_is_menu: false,
            target_is_sub_menu: true,
            was_open: true,
        };
        assert!(menu_closes_instantly(&[menu, submenu], true));
        assert!(!menu_closes_instantly(&[menu], true));
        assert!(!menu_closes_instantly(&[menu, submenu], false));
        let closed_submenu = ClassChange {
            was_open: false,
            ..submenu
        };
        assert!(!menu_closes_instantly(&[menu, closed_submenu], true));
        assert!(was_open(None));
        assert!(was_open(Some("shaka-sub-menu")));
        assert!(!was_open(Some("shaka-sub-menu shaka-hidden")));
    }

    #[test]
    fn ended_zoom_reads_the_animation_name() {
        assert_eq!(ended_zoom("ft-menu-zoom-in"), Some(MenuZoom::In));
        assert_eq!(ended_zoom("ft-menu-zoom-out-entries"), Some(MenuZoom::Out));
        assert_eq!(ended_zoom("ft-menu-zoom-inner"), None);
        assert_eq!(ended_zoom("ft-menu-open"), None);
    }

    #[test]
    fn markers_clear_and_expire_only_for_their_own_zoom() {
        assert!(clears_marker(Some(MenuZoom::In), MenuZoom::In, false));
        assert!(!clears_marker(Some(MenuZoom::Out), MenuZoom::In, false));
        assert!(!clears_marker(Some(MenuZoom::In), MenuZoom::In, true));
        assert!(!clears_marker(None, MenuZoom::In, false));
        assert!(marker_expires(Some(MenuZoom::Out), MenuZoom::Out, false));
        assert!(!marker_expires(Some(MenuZoom::In), MenuZoom::Out, false));
        assert!(!marker_expires(Some(MenuZoom::Out), MenuZoom::Out, true));
    }

    #[test]
    fn measuring_undoes_open_and_zoom_scales() {
        assert!(measure_undoes_scale("ft-menu-open"));
        assert!(measure_undoes_scale("ft-menu-zoom-in"));
        assert!(!measure_undoes_scale("ft-menu-fade"));
        assert_eq!(MenuZoom::In.marker(), "in");
        assert_eq!(MenuZoom::Out.marker(), "out");
    }
}
