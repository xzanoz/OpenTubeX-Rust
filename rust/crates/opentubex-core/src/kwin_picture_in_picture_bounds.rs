//! Port of `src/main/kwinPictureInPictureBounds.js`.
//!
//! Caller boundary: D-Bus, the script file, and the bounds store stay
//! with the caller, as do the sources it embeds: `fit_source` is the
//! JavaScript source of `fitPictureInPictureBounds` from
//! `pictureInPictureBounds.js` and `owner_check_source` the window-owner
//! check from `kwinScripts.js`, each inserted verbatim as JavaScript
//! inserts the function and the generated check. Building the KWin
//! script, its constants, and judging KWin's answer are the module's
//! own. The tests below mirror the KWin-script cases of
//! `tests/unit/picture-in-picture-bounds.test.mjs` as far as the built
//! script carries them; running the script inside KWin is the caller's
//! side of the boundary.

pub const KWIN_SERVICE: &str = "org.kde.KWin";
pub const KWIN_SCRIPTING_PATH: &str = "/Scripting";
pub const KWIN_SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
pub const REPORT_PATH: &str = "/io/github/OpenTubeX/KWinPictureInPicture";
pub const REPORT_INTERFACE: &str = "io.github.OpenTubeX.KWinPictureInPicture";

/// Saved Picture-in-Picture bounds, as the store loads them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Builds the KWin script that keeps the owner's Picture-in-Picture
/// windows above others on all desktops, and restores and reports their
/// bounds. KWin creates a new window each time one shows, so the script
/// also keeps the bounds for the rest of the session. `destination` is
/// the caller's unique D-Bus name, which bounds are reported to.
pub fn create_kwin_picture_in_picture_script(
    fit_source: &str,
    owner_check_source: &str,
    destination: &str,
    saved: Option<Rect>,
) -> String {
    let report = [destination, REPORT_PATH, REPORT_INTERFACE, "ReportBounds"]
        .iter()
        .map(|value| json_string(value))
        .collect::<Vec<_>>()
        .join(", ");
    let saved = match saved {
        Some(rect) => format!(
            "{{\"x\":{},\"y\":{},\"width\":{},\"height\":{}}}",
            js_number_string(rect.x),
            js_number_string(rect.y),
            js_number_string(rect.width),
            js_number_string(rect.height)
        ),
        None => "null".to_string(),
    };
    format!(
        r#"
const fit = {fit_source}
const isOwn = {owner_check_source}
let saved = {saved}
const rect = geometry => ({{ x: geometry.x, y: geometry.y, width: geometry.width, height: geometry.height }})
const workAreas = () => workspace.screens.map(output => rect(workspace.clientArea(KWin.MaximizeArea, output, workspace.currentDesktop)))
const report = window => {{
  saved = rect(window.frameGeometry)
  callDBus({report}, Math.round(saved.x), Math.round(saved.y), Math.round(saved.width), Math.round(saved.height))
}}
const restore = window => {{
  let placed = null
  const place = bounds => {{
    placed = bounds
    window.frameGeometry = bounds
  }}
  const bounds = saved && fit(saved, rect(window.frameGeometry), workAreas())
  if (bounds) {{
    // Wayland applies a resize after the client agrees to it and drops a
    // move that comes with it, so move first.
    place({{ x: bounds.x, y: bounds.y, width: window.frameGeometry.width, height: window.frameGeometry.height }})
    place(bounds)
  }}
  // Only report where the user puts the window, not where the script or
  // Chromium does.
  window.frameGeometryChanged.connect(old => {{
    if (window.move || window.resize) return
    const current = rect(window.frameGeometry)
    if (current.width !== old.width || current.height !== old.height) {{
      // Chromium resizes the window for a video with another aspect ratio,
      // and may adjust the size the script asked for.
      const moved = saved && fit(saved, current, workAreas(), true)
      if (moved) place(moved)
    }} else if (!placed || Math.abs(current.x - placed.x) >= 1 || Math.abs(current.y - placed.y) >= 1) {{
      placed = null
      report(window)
    }}
  }})
  window.interactiveMoveResizeFinished.connect(() => {{
    placed = null
    report(window)
  }})
}}
// Chromium's Picture-in-Picture window has no desktop file name, and Chromium
// keeps it smaller than the screen. Electron's detached DevTools window has no
// desktop file name either, but no maximum size. The caption is translated,
// and without an app ID users can't match the window with a window rule.
const fitsOnScreen = size => workspace.screens.some(output => size.width <= output.geometry.width && size.height <= output.geometry.height)
const track = window => {{
  if (window.desktopFileName === '' && window.normalWindow && fitsOnScreen(window.maxSize) && isOwn(window)) {{
    // Chromium asks for this on other platforms, but Wayland ignores it
    window.keepAbove = true
    window.onAllDesktops = true
    restore(window)
  }}
}}
workspace.stackingOrder.forEach(track)
workspace.windowAdded.connect(track)
"#
    )
}

/// Whether KWin accepted the script: `loadScript` answers a
/// non-negative integer script id, anything else (a negative id, or a
/// value that is not an integer at all, which the caller reports as
/// `None`) rejects it.
pub fn kwin_script_accepted(script_id: Option<i64>) -> bool {
    matches!(script_id, Some(id) if id >= 0)
}

/// `JSON.stringify` of a string.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// JavaScript's number-to-string, as `JSON.stringify` writes a number;
/// a non-finite bound, which JSON writes as `null`, is `null` here too.
fn js_number_string(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    if value != 0.0 && !(1e-6..1e21).contains(&value.abs()) {
        let exponential = format!("{value:e}");
        return match exponential.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => exponential,
        };
    }
    format!("{value}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(saved: Option<Rect>) -> String {
        create_kwin_picture_in_picture_script(
            "fitSource",
            "window => window.pid === 42",
            ":1.5",
            saved,
        )
    }

    #[test]
    fn the_script_embeds_the_fit_owner_check_and_saved_bounds() {
        let script = script(Some(Rect {
            x: 40.0,
            y: 50.0,
            width: 640.0,
            height: 360.0,
        }));
        assert!(script.starts_with("\nconst fit = fitSource\n"));
        assert!(script.contains("const isOwn = window => window.pid === 42\n"));
        assert!(script.contains("let saved = {\"x\":40,\"y\":50,\"width\":640,\"height\":360}\n"));
        assert!(script.ends_with("workspace.windowAdded.connect(track)\n"));
    }

    #[test]
    fn without_saved_bounds_the_script_starts_from_null() {
        assert!(script(None).contains("let saved = null\n"));
    }

    #[test]
    fn bounds_are_reported_to_the_callers_bus_name() {
        // The report the KWin-script tests observe: destination, path,
        // interface, method, then the rounded bounds.
        assert!(script(None).contains(
            "callDBus(\":1.5\", \"/io/github/OpenTubeX/KWinPictureInPicture\", \
             \"io.github.OpenTubeX.KWinPictureInPicture\", \"ReportBounds\", \
             Math.round(saved.x), Math.round(saved.y), \
             Math.round(saved.width), Math.round(saved.height))"
        ));
    }

    #[test]
    fn only_the_picture_in_picture_window_is_kept_above_others() {
        let script = script(None);
        assert!(script.contains(
            "if (window.desktopFileName === '' && window.normalWindow && \
             fitsOnScreen(window.maxSize) && isOwn(window))"
        ));
        assert!(script.contains("window.keepAbove = true"));
        assert!(script.contains("window.onAllDesktops = true"));
        // Restoring moves first, then resizes, as Wayland drops a move
        // that comes with a resize.
        let move_first = script.find("place({ x: bounds.x, y: bounds.y").unwrap();
        let resize = script.find("place(bounds)").unwrap();
        assert!(move_first < resize);
    }

    #[test]
    fn the_destination_is_json_escaped() {
        let script = create_kwin_picture_in_picture_script("fit", "own", ":1.\"5\\", None);
        assert!(script.contains("callDBus(\":1.\\\"5\\\\\","));
    }

    #[test]
    fn kwin_accepts_only_a_non_negative_integer_script_id() {
        assert!(kwin_script_accepted(Some(0)));
        assert!(kwin_script_accepted(Some(1)));
        assert!(!kwin_script_accepted(Some(-1)));
        assert!(!kwin_script_accepted(None));
    }
}
