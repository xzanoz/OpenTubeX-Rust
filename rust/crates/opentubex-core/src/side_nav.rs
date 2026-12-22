//! Pure decisions of `src/renderer/components/SideNav/SideNav.vue`.
//!
//! Caller boundary: Vue reactivity, store getters, routing, DOM measurement,
//! ResizeObserver, scroll handling, drag/reorder execution, i18n and the
//! Invidious thumbnail rewrite stay with the caller. It hands in flags,
//! counts and measured widths.

pub const ACTIVE_SUBSCRIPTIONS_PER_PAGE: usize = 50;
pub const MOBILE_LAYOUT_MAX_WIDTH_PX: u32 = 680;
pub const MOBILE_PRIMARY_WITH_MORE: usize = 4;
pub const MOBILE_MORE_THRESHOLD: usize = 5;
pub const REFRESH_SUBSCRIPTIONS_EVENT: &str = "opentubex:refresh-subscriptions";
pub const MIN_LABEL_FONT_PX: f64 = 10.0;
pub const LABEL_ROOM_MARGIN_PX: f64 = 0.25;
pub const LABEL_GROWTH_EPSILON: f64 = 0.01;

/// Only the Invidious backend rewrites subscription thumbnails.
pub fn invidious_instance_url<'a>(backend: &str, url: &'a str) -> Option<&'a str> {
    (backend == "invidious").then_some(url)
}

/// `thumbnail?.replace(/=s\d+/, '=s35')`: first size marker only.
pub fn thumbnail_s35(thumbnail: Option<&str>) -> Option<String> {
    let thumbnail = thumbnail?;
    let bytes = thumbnail.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'=' && bytes[i + 1] == b's' && bytes[i + 2].is_ascii_digit() {
            let mut end = i + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return Some(format!("{}=s35{}", &thumbnail[..i], &thumbnail[end..]));
        }
        i += 1;
    }
    Some(thumbnail.to_string())
}

/// Mobile shows no active subscriptions at all.
pub fn show_active_subscriptions(is_mobile_layout: bool) -> bool {
    !is_mobile_layout
}
pub fn displayed_subscription_count(total: usize, limit: usize) -> usize {
    total.min(limit)
}
pub fn has_more_subscriptions(displayed: usize, total: usize) -> bool {
    displayed < total
}
/// The sentinel becoming visible grows the limit by one page.
pub fn next_subscription_limit(limit: usize, sentinel_visible: bool) -> usize {
    if sentinel_visible {
        limit + ACTIVE_SUBSCRIPTIONS_PER_PAGE
    } else {
        limit
    }
}
/// Pinned channels leave the subscription list; pins keep their own order.
pub fn is_unpinned(channel_id: &str, pinned_ids: &[&str]) -> bool {
    !pinned_ids.contains(&channel_id)
}

/// The bottom bar folds into More past five destinations, or with any pins.
pub fn show_mobile_more(navigation_items: usize, pinned_items: usize) -> bool {
    navigation_items > MOBILE_MORE_THRESHOLD || pinned_items > 0
}
pub fn mobile_primary_count(navigation_items: usize, pinned_items: usize) -> usize {
    if show_mobile_more(navigation_items, pinned_items) {
        navigation_items.min(MOBILE_PRIMARY_WITH_MORE)
    } else {
        navigation_items
    }
}
pub fn mobile_overflow_count(navigation_items: usize, pinned_items: usize) -> usize {
    if show_mobile_more(navigation_items, pinned_items) {
        navigation_items.saturating_sub(MOBILE_PRIMARY_WITH_MORE)
    } else {
        0
    }
}
pub fn hide_text(is_open: bool, force_expanded: bool, hide_labels: bool) -> bool {
    !is_open && !force_expanded && hide_labels
}
pub fn history_shortcut_key(is_mac: bool) -> &'static str {
    if is_mac {
        "NAVIGATE_TO_HISTORY_MAC"
    } else {
        "NAVIGATE_TO_HISTORY"
    }
}
pub fn compact_navigation_labels(setting: &str) -> bool {
    setting == "none"
}
pub fn enable_channel_links(disable_channel_links: bool) -> bool {
    !disable_channel_links
}

/// Alt+Arrow moves a pin; any other modifier cancels the gesture.
pub fn pin_move_offset(key: &str, alt: bool, ctrl: bool, meta: bool, shift: bool) -> Option<i32> {
    if !alt || ctrl || meta || shift {
        return None;
    }
    match key {
        "ArrowUp" => Some(-1),
        "ArrowDown" => Some(1),
        _ => None,
    }
}
/// Target index of a keyboard pin move, if it stays inside the list.
pub fn pin_move_target(index: Option<usize>, offset: i32, len: usize) -> Option<usize> {
    let index = index?;
    let target = index as i32 + offset;
    (target >= 0 && (target as usize) < len).then_some(target as usize)
}
/// A reorder is announced only when it saved, moved and is still rendered.
pub fn announce_reorder(saved: bool, moved: bool, position: Option<usize>) -> Option<usize> {
    if saved && moved {
        position.map(|p| p + 1)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelFit {
    pub minimum_scale: f64,
    pub full_scale: f64,
    pub scale: f64,
}

/// Scales at which each spelling of a label fits; `None` when unmeasured.
pub fn label_fit(
    available_width: f64,
    full_width: f64,
    short_width: Option<f64>,
    label_size: f64,
    current_scale: f64,
) -> Option<LabelFit> {
    if available_width == 0.0 || full_width == 0.0 {
        return None;
    }
    let room = available_width - LABEL_ROOM_MARGIN_PX;
    let short = short_width.filter(|w| *w != 0.0).unwrap_or(full_width);
    Some(LabelFit {
        minimum_scale: (MIN_LABEL_FONT_PX / label_size).min(1.0),
        full_scale: (current_scale * room / full_width).min(1.0),
        scale: (current_scale * room / full_width.min(short)).min(1.0),
    })
}

/// Shared fitted scale: floored to thousandths, never below the minimum, and
/// grown only for a visible gain so labels do not oscillate between frames.
pub fn fitted_label_scale(minimum_scale: f64, smallest_scale: f64, current: f64) -> f64 {
    let mut fitted = minimum_scale.max((smallest_scale * 1000.0).floor() / 1000.0);
    if fitted > current && fitted - current < current * LABEL_GROWTH_EPSILON {
        fitted = current;
    }
    fitted
}
/// A long label takes its short spelling when the full one misses the fit.
pub fn use_short_label(fit: Option<LabelFit>, fitted: f64) -> bool {
    fit.is_some_and(|fit| fit.full_scale < fitted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscriptions_page_and_filter() {
        assert_eq!(invidious_instance_url("local", "https://x"), None);
        assert_eq!(
            invidious_instance_url("invidious", "https://x"),
            Some("https://x")
        );
        assert_eq!(
            thumbnail_s35(Some("https://i/abc=s176-c")).as_deref(),
            Some("https://i/abc=s35-c")
        );
        assert_eq!(
            thumbnail_s35(Some("https://i/abc")).as_deref(),
            Some("https://i/abc")
        );
        assert_eq!(thumbnail_s35(None), None);
        assert!(!show_active_subscriptions(true));
        assert_eq!(displayed_subscription_count(80, 50), 50);
        assert!(has_more_subscriptions(50, 80));
        assert_eq!(next_subscription_limit(50, true), 100);
        assert_eq!(next_subscription_limit(50, false), 50);
        assert!(is_unpinned("b", &["a"]));
        assert!(!is_unpinned("a", &["a"]));
    }

    #[test]
    fn mobile_more_split() {
        assert!(!show_mobile_more(5, 0));
        assert!(show_mobile_more(6, 0));
        assert!(show_mobile_more(3, 1));
        assert_eq!(mobile_primary_count(6, 0), 4);
        assert_eq!(mobile_overflow_count(6, 0), 2);
        assert_eq!(mobile_primary_count(5, 0), 5);
        assert_eq!(mobile_overflow_count(5, 0), 0);
        assert!(hide_text(false, false, true));
        assert!(!hide_text(true, false, true));
        assert!(!hide_text(false, true, true));
        assert_eq!(history_shortcut_key(true), "NAVIGATE_TO_HISTORY_MAC");
        assert!(compact_navigation_labels("none"));
        assert!(enable_channel_links(false));
    }

    #[test]
    fn pin_keyboard_move() {
        assert_eq!(
            pin_move_offset("ArrowDown", true, false, false, false),
            Some(1)
        );
        assert_eq!(pin_move_offset("ArrowDown", true, true, false, false), None);
        assert_eq!(
            pin_move_offset("ArrowLeft", true, false, false, false),
            None
        );
        assert_eq!(pin_move_target(Some(0), -1, 3), None);
        assert_eq!(pin_move_target(Some(1), 1, 3), Some(2));
        assert_eq!(pin_move_target(None, 1, 3), None);
        assert_eq!(announce_reorder(true, true, Some(1)), Some(2));
        assert_eq!(announce_reorder(false, true, Some(1)), None);
        assert_eq!(announce_reorder(true, false, Some(1)), None);
    }

    #[test]
    fn label_fitting() {
        assert_eq!(label_fit(0.0, 50.0, None, 12.0, 1.0), None);
        let fit = label_fit(40.25, 80.0, Some(40.0), 12.0, 1.0).unwrap();
        assert!((fit.full_scale - 0.5).abs() < 1e-9);
        assert!((fit.scale - 1.0).abs() < 1e-9);
        assert!((fit.minimum_scale - 10.0 / 12.0).abs() < 1e-9);
        assert_eq!(fitted_label_scale(0.5, 0.8765, f64::NAN), 0.876);
        assert_eq!(fitted_label_scale(0.9, 0.5, f64::NAN), 0.9);
        assert_eq!(fitted_label_scale(0.5, 0.805, 0.8), 0.8);
        assert!(use_short_label(Some(fit), 0.9));
        assert!(!use_short_label(None, 0.9));
    }
}
