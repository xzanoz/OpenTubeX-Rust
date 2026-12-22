//! Port of `src/renderer/constants/toastPosition.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the source
//! function.
//!
//! The caller supplies the stored toast position setting, or `None` for a
//! missing or non-string value, which the JS `includes` check rejects the
//! same way, and renders the toast at the returned position with the icon
//! named in [`TOAST_POSITION_ICONS`].

pub const TOAST_POSITION_VALUES: [&str; 6] = [
    "bottom-left",
    "bottom-center",
    "bottom-right",
    "top-left",
    "top-center",
    "top-right",
];

pub fn normalize_toast_position(position: Option<&str>) -> &'static str {
    match position {
        Some(position) if TOAST_POSITION_VALUES.contains(&position) => {
            TOAST_POSITION_VALUES[TOAST_POSITION_VALUES
                .iter()
                .position(|known| *known == position)
                .unwrap()]
        }
        _ => "bottom-center",
    }
}

pub const TOAST_POSITION_ICONS: [(&str, [&str; 2]); 6] = [
    ("bottom-left", ["fas", "arrow-down-left"]),
    ("bottom-center", ["fas", "arrow-down"]),
    ("bottom-right", ["fas", "arrow-down-right"]),
    ("top-left", ["fas", "arrow-up-left"]),
    ("top-center", ["fas", "arrow-up"]),
    ("top-right", ["fas", "arrow-up-right"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_positions_are_kept() {
        for position in TOAST_POSITION_VALUES {
            assert_eq!(normalize_toast_position(Some(position)), position);
        }
    }

    #[test]
    fn unknown_positions_become_bottom_center() {
        assert_eq!(normalize_toast_position(Some("middle")), "bottom-center");
        assert_eq!(normalize_toast_position(Some("")), "bottom-center");
        assert_eq!(
            normalize_toast_position(Some("Bottom-Center")),
            "bottom-center"
        );
        assert_eq!(normalize_toast_position(None), "bottom-center");
    }

    #[test]
    fn every_position_has_its_icon_in_the_same_order() {
        assert_eq!(TOAST_POSITION_ICONS.len(), TOAST_POSITION_VALUES.len());
        for (position, (icon_position, icon)) in
            TOAST_POSITION_VALUES.iter().zip(TOAST_POSITION_ICONS)
        {
            assert_eq!(*position, icon_position);
            assert_eq!(icon[0], "fas");
        }
        assert_eq!(TOAST_POSITION_ICONS[0].1, ["fas", "arrow-down-left"]);
        assert_eq!(TOAST_POSITION_ICONS[5].1, ["fas", "arrow-up-right"]);
    }
}
