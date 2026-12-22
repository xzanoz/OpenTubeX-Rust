//! Port of `src/renderer/constants/tabBarPosition.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the source
//! functions.
//!
//! The caller supplies the stored setting value, or `None` for a missing or
//! non-string value, which the JS `includes`/`indexOf` checks reject the
//! same way.

pub const TAB_BAR_POSITIONS: [&str; 4] = ["top", "bottom", "left", "right"];

const TAB_BAR_CYCLE_POSITIONS: [&str; 4] = ["top", "left", "bottom", "right"];

pub fn normalize_tab_bar_position(value: Option<&str>) -> &'static str {
    match value {
        Some(position) if TAB_BAR_POSITIONS.contains(&position) => {
            TAB_BAR_POSITIONS[TAB_BAR_POSITIONS
                .iter()
                .position(|known| *known == position)
                .unwrap()]
        }
        _ => "top",
    }
}

pub fn is_vertical_tab_bar_position(value: Option<&str>) -> bool {
    matches!(value, Some("left" | "right"))
}

pub fn get_next_tab_bar_position(value: Option<&str>) -> &'static str {
    let current = normalize_tab_bar_position(value);
    let current_index = TAB_BAR_CYCLE_POSITIONS
        .iter()
        .position(|position| *position == current)
        .unwrap();
    TAB_BAR_CYCLE_POSITIONS[(current_index + 1) % TAB_BAR_CYCLE_POSITIONS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_positions_are_kept_and_unknown_ones_become_top() {
        for position in TAB_BAR_POSITIONS {
            assert_eq!(normalize_tab_bar_position(Some(position)), position);
        }
        assert_eq!(normalize_tab_bar_position(Some("diagonal")), "top");
        assert_eq!(normalize_tab_bar_position(Some("")), "top");
        assert_eq!(normalize_tab_bar_position(None), "top");
    }

    #[test]
    fn only_left_and_right_are_vertical() {
        assert!(is_vertical_tab_bar_position(Some("left")));
        assert!(is_vertical_tab_bar_position(Some("right")));
        assert!(!is_vertical_tab_bar_position(Some("top")));
        assert!(!is_vertical_tab_bar_position(Some("bottom")));
        assert!(!is_vertical_tab_bar_position(None));
    }

    #[test]
    fn cycling_goes_top_left_bottom_right() {
        assert_eq!(get_next_tab_bar_position(Some("top")), "left");
        assert_eq!(get_next_tab_bar_position(Some("left")), "bottom");
        assert_eq!(get_next_tab_bar_position(Some("bottom")), "right");
        assert_eq!(get_next_tab_bar_position(Some("right")), "top");
        // An unknown value normalizes to "top" first, so it cycles to "left".
        assert_eq!(get_next_tab_bar_position(Some("diagonal")), "left");
        assert_eq!(get_next_tab_bar_position(None), "left");
    }
}
