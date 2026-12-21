//! Port of `src/renderer/helpers/windowControls.js`.

/// A window control with an equivalent here; other GTK entries, such as
/// the app menu or KWin-only buttons, have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControl {
    Minimize,
    Maximize,
    Close,
}

/// The window controls on each side of the title bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowButtonLayout {
    pub left: Vec<WindowControl>,
    pub right: Vec<WindowControl>,
}

/// Splits a GTK button layout, such as `close,minimize,maximize:`, into the
/// window controls on each side of the title bar. A control appears at
/// most once, on the first side that lists it, and anything after a
/// second `:` is ignored, as in the original's destructuring.
pub fn parse_window_button_layout(layout: &str) -> WindowButtonLayout {
    let mut seen: Vec<WindowControl> = Vec::new();
    let mut parse_side = |side: Option<&str>| {
        side.unwrap_or_default()
            .split(',')
            .filter_map(|name| {
                let control =
                    match name.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}') {
                        "minimize" => WindowControl::Minimize,
                        "maximize" => WindowControl::Maximize,
                        "close" => WindowControl::Close,
                        _ => return None,
                    };
                if seen.contains(&control) {
                    None
                } else {
                    seen.push(control);
                    Some(control)
                }
            })
            .collect()
    };

    let mut sides = layout.split(':');
    let left = parse_side(sides.next());
    let right = parse_side(sides.next());
    WindowButtonLayout { left, right }
}

#[cfg(test)]
mod tests {
    use super::WindowControl::{Close, Maximize, Minimize};
    use super::*;

    fn layout(left: &[WindowControl], right: &[WindowControl]) -> WindowButtonLayout {
        WindowButtonLayout {
            left: left.to_vec(),
            right: right.to_vec(),
        }
    }

    // Mirrors tests/unit/window-controls.test.mjs.
    #[test]
    fn window_button_layouts_split_into_the_controls_on_each_side() {
        assert_eq!(
            parse_window_button_layout(":minimize,maximize,close"),
            layout(&[], &[Minimize, Maximize, Close])
        );
        assert_eq!(
            parse_window_button_layout("close,minimize,maximize:"),
            layout(&[Close, Minimize, Maximize], &[])
        );
    }

    #[test]
    fn window_button_layouts_skip_entries_without_a_window_control() {
        // GNOME's default only has a close button.
        assert_eq!(
            parse_window_button_layout("appmenu:close"),
            layout(&[], &[Close])
        );
        assert_eq!(
            parse_window_button_layout("icon,spacer:minimize,,maximize,close,close"),
            layout(&[], &[Minimize, Maximize, Close])
        );
        assert_eq!(parse_window_button_layout(""), layout(&[], &[]));
    }

    #[test]
    fn a_control_appears_once_and_extra_sides_are_ignored() {
        assert_eq!(parse_window_button_layout("close"), layout(&[Close], &[]));
        assert_eq!(
            parse_window_button_layout("close:close"),
            layout(&[Close], &[])
        );
        assert_eq!(
            parse_window_button_layout(" close : minimize "),
            layout(&[Close], &[Minimize])
        );
        assert_eq!(
            parse_window_button_layout("close:minimize:close"),
            layout(&[Close], &[Minimize])
        );
        assert_eq!(
            parse_window_button_layout("minimize,close:maximize,minimize"),
            layout(&[Minimize, Close], &[Maximize])
        );
    }
}
