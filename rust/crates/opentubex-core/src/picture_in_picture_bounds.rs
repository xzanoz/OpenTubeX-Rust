//! Port of the pure decisions in `src/main/pictureInPictureBounds.js`.
//!
//! Caller boundary: reading and writing the bounds file, the serial
//! queue, the native window handles, polling, and loading the macOS
//! addon stay with the caller, which passes parsed values and window
//! bounds in and applies the bounds and saves these decisions name.
//! The tests mirror the pure cases of
//! `tests/unit/picture-in-picture-bounds.test.mjs`.

/// How often the native window's bounds are polled while it shows,
/// in milliseconds: moves raise no event.
pub const POLL_INTERVAL_MS: u64 = 1000;

/// Window bounds, as the store and the native side report them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `normalizePictureInPictureBounds`: only an object whose four fields
/// are finite numbers with a positive size is bounds. The caller
/// passes each field as `None` when it is missing or not a number, so
/// a numeric string is rejected exactly as in the source.
pub fn normalize_picture_in_picture_bounds(
    x: Option<f64>,
    y: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
) -> Option<Rect> {
    let rect = Rect {
        x: x?,
        y: y?,
        width: width?,
        height: height?,
    };
    let finite = [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.is_finite());
    if !finite || rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    Some(rect)
}

/// JavaScript's `Math.round`: halves round toward positive infinity,
/// unlike Rust's `f64::round`, which rounds them away from zero.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `fitPictureInPictureBounds`: the bounds to give a new
/// Picture-in-Picture window, or `None` when the saved ones are no
/// longer on a display. The window keeps the saved area but the
/// current video's aspect ratio, stays inside the work area it
/// overlaps most, and keeps to the work area edges nearest the saved
/// bounds, so a window placed in a corner stays there for a video
/// with another aspect ratio. With `keep_size` the window is only
/// moved, for a size Chromium chose.
pub fn fit_picture_in_picture_bounds(
    saved: Rect,
    current: Rect,
    work_areas: &[Rect],
    keep_size: bool,
) -> Option<Rect> {
    let overlap = |area: &Rect| {
        ((saved.x + saved.width).min(area.x + area.width) - saved.x.max(area.x)).max(0.0)
            * ((saved.y + saved.height).min(area.y + area.height) - saved.y.max(area.y)).max(0.0)
    };
    let mut area: Option<&Rect> = None;
    for candidate in work_areas {
        if overlap(candidate) > 0.0 && area.is_none_or(|best| overlap(candidate) > overlap(best)) {
            area = Some(candidate);
        }
    }
    let area = area?;
    if current.width <= 0.0 || current.height <= 0.0 {
        return None;
    }

    let scale = if keep_size {
        1.0
    } else {
        ((saved.width * saved.height) / (current.width * current.height))
            .sqrt()
            .min(area.width / current.width)
            .min(area.height / current.height)
    };
    let width = js_round(current.width * scale);
    let height = js_round(current.height * scale);
    let x = if saved.x + saved.width / 2.0 > area.x + area.width / 2.0 {
        saved.x + saved.width - width
    } else {
        saved.x
    };
    let y = if saved.y + saved.height / 2.0 > area.y + area.height / 2.0 {
        saved.y + saved.height - height
    } else {
        saved.y
    };
    Some(Rect {
        x: js_round(x.max(area.x).min(area.x + area.width - width)),
        y: js_round(y.max(area.y).min(area.y + area.height - height)),
        width,
        height,
    })
}

/// What a poll of the native window's bounds means, from the native
/// bounds keeper's `save` check. Only the user's changes are saved:
/// Chromium keeps the aspect ratio while the user resizes the window
/// and changes it only for a video with another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoundsObservation {
    /// The window could not be read; it is forgotten and the poll
    /// drops it from the visible windows.
    Unreadable,
    /// First sight of the window, or nothing changed.
    Unchanged,
    /// The aspect ratio moved by more than two percent: Chromium
    /// resized the window for another video, so it is moved back to
    /// the saved bounds at the size Chromium chose, when there are
    /// saved bounds to move it to.
    AspectChanged,
    /// The user moved or resized the window; these become the saved
    /// bounds.
    UserChanged(Rect),
}

/// Judges one poll: `previous` is what the window had when last
/// checked, `value` what it has now (`None` when unreadable).
pub fn observe_bounds(previous: Option<Rect>, value: Option<Rect>) -> BoundsObservation {
    let Some(value) = value else {
        return BoundsObservation::Unreadable;
    };
    let Some(previous) = previous else {
        return BoundsObservation::Unchanged;
    };
    let aspect_ratio = previous.width / previous.height;
    if (value.width / value.height - aspect_ratio).abs() > aspect_ratio * 0.02 {
        BoundsObservation::AspectChanged
    } else if value != previous {
        BoundsObservation::UserChanged(value)
    } else {
        BoundsObservation::Unchanged
    }
}

/// The macOS native addon path `loadMacosNative` resolves: beside the
/// given directory in a packaged build, and in the sibling `dist`
/// directory during development. The caller loads it.
pub fn macos_native_addon_path(directory: &str, development: bool) -> String {
    let directory = directory.trim_end_matches('/');
    if development {
        // path.resolve(directory, '../../dist/macos_native.node'),
        // resolved lexically.
        let mut parts: Vec<&str> = directory.split('/').collect();
        for _ in 0..2 {
            if parts.len() > 1 {
                parts.pop();
            }
        }
        format!("{}/dist/macos_native.node", parts.join("/"))
    } else {
        format!("{directory}/macos_native.node")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
    };

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn keeps_saved_bounds_for_a_video_with_the_same_aspect_ratio() {
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(40.0, 50.0, 640.0, 360.0),
                rect(1500.0, 800.0, 384.0, 216.0),
                &[DISPLAY],
                false
            ),
            Some(rect(40.0, 50.0, 640.0, 360.0))
        );
    }

    #[test]
    fn moves_saved_bounds_back_inside_the_work_area_they_overlap_most() {
        let second = rect(1920.0, 0.0, 1280.0, 1000.0);
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(2900.0, 900.0, 640.0, 360.0),
                rect(0.0, 0.0, 384.0, 216.0),
                &[DISPLAY, second],
                false
            ),
            Some(rect(2560.0, 640.0, 640.0, 360.0))
        );
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(0.0, 0.0, 4000.0, 2250.0),
                rect(0.0, 0.0, 384.0, 216.0),
                &[DISPLAY],
                false
            ),
            Some(rect(71.0, 0.0, 1849.0, 1040.0))
        );
    }

    #[test]
    fn keeps_a_window_in_its_corner_for_a_video_with_another_aspect_ratio() {
        let corner = rect(1520.0, 815.0, 400.0, 225.0);
        let portrait = rect(0.0, 0.0, 225.0, 400.0);
        assert_eq!(
            fit_picture_in_picture_bounds(corner, portrait, &[DISPLAY], false),
            Some(rect(1695.0, 640.0, 225.0, 400.0))
        );
        // A size Chromium chose is only moved.
        assert_eq!(
            fit_picture_in_picture_bounds(corner, rect(0.0, 0.0, 284.0, 400.0), &[DISPLAY], true),
            Some(rect(1636.0, 640.0, 284.0, 400.0))
        );
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(0.0, 0.0, 400.0, 225.0),
                portrait,
                &[DISPLAY],
                false
            ),
            Some(rect(0.0, 0.0, 225.0, 400.0))
        );
    }

    #[test]
    fn ignores_saved_bounds_on_a_disconnected_display() {
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(2000.0, 50.0, 640.0, 360.0),
                rect(0.0, 0.0, 384.0, 216.0),
                &[DISPLAY],
                false
            ),
            None
        );
        // Touching an edge is no overlap, and a sizeless current
        // window fits nowhere.
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(1920.0, 50.0, 640.0, 360.0),
                rect(0.0, 0.0, 384.0, 216.0),
                &[DISPLAY],
                false
            ),
            None
        );
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(40.0, 50.0, 640.0, 360.0),
                rect(0.0, 0.0, 0.0, 216.0),
                &[DISPLAY],
                false
            ),
            None
        );
        assert_eq!(
            fit_picture_in_picture_bounds(
                rect(40.0, 50.0, 640.0, 360.0),
                rect(0.0, 0.0, 384.0, 216.0),
                &[],
                false
            ),
            None
        );
    }

    #[test]
    fn accepts_only_finite_bounds_with_a_size() {
        assert_eq!(
            normalize_picture_in_picture_bounds(Some(-10.0), Some(5.0), Some(1.0), Some(2.0)),
            Some(rect(-10.0, 5.0, 1.0, 2.0))
        );
        // Missing or non-numeric fields arrive as None; NaN and a
        // zero size are rejected too.
        assert_eq!(
            normalize_picture_in_picture_bounds(None, Some(0.0), Some(1.0), Some(1.0)),
            None
        );
        assert_eq!(
            normalize_picture_in_picture_bounds(Some(f64::NAN), Some(0.0), Some(1.0), Some(1.0)),
            None
        );
        assert_eq!(
            normalize_picture_in_picture_bounds(Some(1.0), Some(2.0), Some(0.0), Some(2.0)),
            None
        );
        assert_eq!(
            normalize_picture_in_picture_bounds(
                Some(1.0),
                Some(2.0),
                Some(1.0),
                Some(f64::INFINITY)
            ),
            None
        );
    }

    #[test]
    fn only_the_users_changes_are_saved() {
        let before = rect(40.0, 50.0, 640.0, 360.0);
        assert_eq!(
            observe_bounds(None, Some(before)),
            BoundsObservation::Unchanged
        );
        assert_eq!(
            observe_bounds(Some(before), Some(before)),
            BoundsObservation::Unchanged
        );
        assert_eq!(
            observe_bounds(Some(before), None),
            BoundsObservation::Unreadable
        );
        // Moved at the same aspect ratio: the user's change.
        let moved = rect(80.0, 50.0, 640.0, 360.0);
        assert_eq!(
            observe_bounds(Some(before), Some(moved)),
            BoundsObservation::UserChanged(moved)
        );
        // A portrait video's aspect ratio is Chromium's doing.
        assert_eq!(
            observe_bounds(Some(before), Some(rect(40.0, 50.0, 225.0, 400.0))),
            BoundsObservation::AspectChanged
        );
        // Just under two percent is still the user's resize.
        let two_percent = rect(40.0, 50.0, 652.0, 360.0);
        assert_eq!(
            observe_bounds(Some(before), Some(two_percent)),
            BoundsObservation::UserChanged(two_percent)
        );
    }

    #[test]
    fn the_macos_addon_path_follows_the_build() {
        assert_eq!(
            macos_native_addon_path("/app/resources", false),
            "/app/resources/macos_native.node"
        );
        assert_eq!(
            macos_native_addon_path("/repo/src/main", true),
            "/repo/dist/macos_native.node"
        );
        assert_eq!(
            macos_native_addon_path("/repo/src/main/", true),
            "/repo/dist/macos_native.node"
        );
    }
}
