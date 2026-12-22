//! Port of `src/renderer/helpers/ambientBackdrop.js`.
//!
//! Caller boundary: the caller owns the actual canvas element (the JS
//! `shallowRef`) and the Vue reactivity; this holds only the two shared
//! values, the canvas slot (`None` mirrors the initial `null`) and whether
//! the glow comes from a downloaded video.

/// The window-wide ambient backdrop state shared between the presented
/// player and the backdrop component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmbientBackdrop<T> {
    /// The backdrop canvas, `None` until the component mounts one.
    pub canvas: Option<T>,
    /// Whether the glow comes from a downloaded video, which content
    /// grayscale can spare.
    pub downloaded: bool,
}

impl<T> AmbientBackdrop<T> {
    pub fn new() -> Self {
        AmbientBackdrop {
            canvas: None,
            downloaded: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_without_a_canvas_and_not_downloaded() {
        let backdrop = AmbientBackdrop::<u32>::new();
        assert_eq!(backdrop.canvas, None);
        assert!(!backdrop.downloaded);
        assert_eq!(backdrop, AmbientBackdrop::default());
    }

    #[test]
    fn canvas_and_downloaded_flag_are_set_independently() {
        let mut backdrop = AmbientBackdrop::new();
        backdrop.canvas = Some("canvas");
        assert_eq!(backdrop.canvas, Some("canvas"));
        assert!(!backdrop.downloaded);

        backdrop.downloaded = true;
        backdrop.canvas = None;
        assert_eq!(backdrop.canvas, None);
        assert!(backdrop.downloaded);
    }
}
