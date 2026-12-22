//! Port of `src/renderer/components/WindowControls/WindowControls.vue`.
//!
//! Caller boundary: Vue rendering, the Electron window controls bridge,
//! focus tracking, and i18n stay with the caller. The layout parsing is
//! already ported from the helper the component imports; this module
//! carries the component's own metrics, glyphs, labels, insets, and state
//! handling.

/// The sides controls can sit on, in render order.
pub const SIDES: [&str; 2] = ["left", "right"];

/// The two drawn styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControlStyle {
    Breeze,
    Adwaita,
}

impl WindowControlStyle {
    pub fn class_name(self) -> &'static str {
        match self {
            Self::Breeze => "breeze",
            Self::Adwaita => "adwaita",
        }
    }

    /// The glyph view box: Breeze draws on 18, Adwaita on 16.
    pub fn view_box(self) -> &'static str {
        match self {
            Self::Breeze => "0 0 18 18",
            Self::Adwaita => "0 0 16 16",
        }
    }
}

/// Button width, spacing, and distance from the window edge in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    pub size: i64,
    pub gap: i64,
    pub edge: i64,
}

pub fn metrics(style: WindowControlStyle) -> Metrics {
    match style {
        WindowControlStyle::Breeze => Metrics {
            size: 24,
            gap: 2,
            edge: 5,
        },
        WindowControlStyle::Adwaita => Metrics {
            size: 24,
            gap: 6,
            edge: 7,
        },
    }
}

/// The CSS custom properties the component sets from its metrics.
pub fn metrics_style(style: WindowControlStyle) -> [(&'static str, String); 3] {
    let metrics = metrics(style);
    [
        ("--window-control-size", format!("{}px", metrics.size)),
        ("--window-control-gap", format!("{}px", metrics.gap)),
        ("--window-control-edge", format!("{}px", metrics.edge)),
    ]
}

/// A drawn control. Maximize doubles as restore while maximized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Minimize,
    Maximize,
    Close,
}

impl Control {
    pub fn class_name(self) -> &'static str {
        match self {
            Self::Minimize => "minimize",
            Self::Maximize => "maximize",
            Self::Close => "close",
        }
    }
}

/// The glyph path for a control; the maximize button shows the restore
/// glyph while the window is maximized.
pub fn glyph(style: WindowControlStyle, control: Control, maximized: bool) -> &'static str {
    match (style, control) {
        (WindowControlStyle::Breeze, Control::Minimize) => "M4.5 7 9 11.5 13.5 7",
        (WindowControlStyle::Breeze, Control::Maximize) => {
            if maximized {
                "M9 4.5 13.5 9 9 13.5 4.5 9Z"
            } else {
                "M4.5 11 9 6.5 13.5 11"
            }
        }
        (WindowControlStyle::Breeze, Control::Close) => "M5.5 5.5 12.5 12.5M12.5 5.5 5.5 12.5",
        (WindowControlStyle::Adwaita, Control::Minimize) => "M4.5 11.25H11.5",
        (WindowControlStyle::Adwaita, Control::Maximize) => {
            if maximized {
                "M6.5 4.5H10.75Q11.5 4.5 11.5 5.25V9.5M5.25 6.5H8.75Q9.5 6.5 9.5 7.25V10.75Q9.5 11.5 8.75 11.5H5.25Q4.5 11.5 4.5 10.75V7.25Q4.5 6.5 5.25 6.5Z"
            } else {
                "M5.25 4.5H10.75Q11.5 4.5 11.5 5.25V10.75Q11.5 11.5 10.75 11.5H5.25Q4.5 11.5 4.5 10.75V5.25Q4.5 4.5 5.25 4.5Z"
            }
        }
        (WindowControlStyle::Adwaita, Control::Close) => "M4.5 4.5 11.5 11.5M11.5 4.5 4.5 11.5",
    }
}

/// The i18n key for a control's label and title; maximize reads Restore
/// while the window is maximized.
pub fn label_key(control: Control, maximized: bool) -> &'static str {
    match control {
        Control::Minimize => "Minimize",
        Control::Maximize => {
            if maximized {
                "Restore"
            } else {
                "Maximize"
            }
        }
        Control::Close => "Close",
    }
}

/// The mask id for one control's Breeze glyph.
pub fn mask_id(base_id: &str, control: Control) -> String {
    format!("{base_id}-{}", control.class_name())
}

/// Breeze cuts the glyph out of the hover circle, except on close, whose
/// circle stays whole.
pub fn hover_circle_masked(style: WindowControlStyle, control: Control) -> bool {
    style == WindowControlStyle::Breeze && control != Control::Close
}

/// The component renders nothing in full screen.
pub fn controls_rendered(full_screen: bool) -> bool {
    !full_screen
}

/// A side shows only when it holds a button.
pub fn side_visible(button_count: usize) -> bool {
    button_count > 0
}

/// Whether a side carries the `inactive` class.
pub fn side_inactive(focused: bool) -> bool {
    !focused
}

/// The space the bars beside the controls keep free at one window edge:
/// the buttons, the gaps between them, and the edge distance on both
/// sides. Full screen and an empty side keep nothing free.
pub fn inset(style: WindowControlStyle, full_screen: bool, button_count: i64) -> i64 {
    if full_screen || button_count == 0 {
        return 0;
    }
    let metrics = metrics(style);
    button_count * metrics.size + (button_count - 1) * metrics.gap + 2 * metrics.edge
}

/// The insets the component emits for both edges.
pub fn insets(
    style: WindowControlStyle,
    full_screen: bool,
    left_count: i64,
    right_count: i64,
) -> (i64, i64) {
    (
        inset(style, full_screen, left_count),
        inset(style, full_screen, right_count),
    )
}

/// The window state the bridge reports.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WindowState {
    pub layout: String,
    pub maximized: bool,
    pub full_screen: bool,
}

/// Applies a reported state; a missing one (`null` from the bridge)
/// leaves the current state untouched.
pub fn apply_state(current: WindowState, state: Option<WindowState>) -> WindowState {
    state.unwrap_or(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_carry_their_metrics_and_view_boxes() {
        assert_eq!(metrics(WindowControlStyle::Breeze).gap, 2);
        assert_eq!(metrics(WindowControlStyle::Adwaita).edge, 7);
        assert_eq!(WindowControlStyle::Breeze.view_box(), "0 0 18 18");
        assert_eq!(WindowControlStyle::Adwaita.class_name(), "adwaita");
        assert_eq!(
            metrics_style(WindowControlStyle::Breeze)[0],
            ("--window-control-size", "24px".to_string())
        );
        assert_eq!(
            metrics_style(WindowControlStyle::Adwaita)[1].1,
            "6px".to_string()
        );
    }

    #[test]
    fn maximize_swaps_glyph_and_label_when_maximized() {
        assert_ne!(
            glyph(WindowControlStyle::Breeze, Control::Maximize, false),
            glyph(WindowControlStyle::Breeze, Control::Maximize, true)
        );
        assert_ne!(
            glyph(WindowControlStyle::Adwaita, Control::Maximize, false),
            glyph(WindowControlStyle::Adwaita, Control::Maximize, true)
        );
        assert_eq!(label_key(Control::Maximize, false), "Maximize");
        assert_eq!(label_key(Control::Maximize, true), "Restore");
        assert_eq!(label_key(Control::Minimize, true), "Minimize");
        assert_eq!(label_key(Control::Close, false), "Close");
        // Other glyphs do not change with the maximized state.
        assert_eq!(
            glyph(WindowControlStyle::Breeze, Control::Close, false),
            glyph(WindowControlStyle::Breeze, Control::Close, true)
        );
    }

    #[test]
    fn breeze_masks_every_hover_circle_but_close() {
        assert_eq!(mask_id("v1", Control::Minimize), "v1-minimize");
        assert!(hover_circle_masked(
            WindowControlStyle::Breeze,
            Control::Maximize
        ));
        assert!(!hover_circle_masked(
            WindowControlStyle::Breeze,
            Control::Close
        ));
        assert!(!hover_circle_masked(
            WindowControlStyle::Adwaita,
            Control::Minimize
        ));
    }

    #[test]
    fn rendering_gates_on_full_screen_and_empty_sides() {
        assert!(controls_rendered(false));
        assert!(!controls_rendered(true));
        assert!(side_visible(1));
        assert!(!side_visible(0));
        assert!(side_inactive(false));
        assert!(!side_inactive(true));
        assert_eq!(SIDES, ["left", "right"]);
    }

    #[test]
    fn insets_count_buttons_gaps_and_both_edges() {
        assert_eq!(inset(WindowControlStyle::Breeze, false, 1), 24 + 10);
        assert_eq!(inset(WindowControlStyle::Breeze, false, 3), 72 + 4 + 10);
        assert_eq!(inset(WindowControlStyle::Adwaita, false, 3), 72 + 12 + 14);
        assert_eq!(inset(WindowControlStyle::Breeze, false, 0), 0);
        assert_eq!(inset(WindowControlStyle::Breeze, true, 3), 0);
        assert_eq!(
            insets(WindowControlStyle::Adwaita, false, 0, 2),
            (0, 48 + 6 + 14)
        );
    }

    #[test]
    fn a_missing_state_leaves_the_current_one() {
        let current = WindowState::default();
        assert_eq!(apply_state(current.clone(), None), current);
        let reported = WindowState {
            layout: "close:minimize".to_string(),
            maximized: true,
            full_screen: false,
        };
        assert_eq!(apply_state(current, Some(reported.clone())), reported);
    }
}
