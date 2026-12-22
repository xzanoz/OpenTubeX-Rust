//! Pure decision core of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useAmbientMode.js`:
//! when to draw a low-resolution frame for the ambient glow and the
//! expanded backdrop, and with what blend and transform.
//!
//! Caller boundary: Vue refs and watchers, canvas and video elements,
//! timers, IntersectionObserver, visibility events, and the shared
//! backdrop canvas stay with the caller. No JS unit test was mirrored;
//! tests follow the source rules.

pub const FRAME_INTERVAL_MS: u64 = 100;
pub const FRAME_BLEND_ALPHA: f64 = 0.14;
pub const FRAME_SETTLE_TICKS: u32 = 16;
pub const FRAME_WIDTH: u32 = 80;
pub const FRAME_HEIGHT: u32 = 45;
/// The blurred glow reaches past its canvas.
pub const VISIBILITY_MARGIN_PX: u32 = 64;
/// The window backdrop is blurred on its small canvas and scaled up.
pub const BACKDROP_WIDTH: u32 = 48;
pub const BACKDROP_HEIGHT: u32 = 27;
pub const BACKDROP_BLUR_PX: u32 = 3;
pub const BACKDROP_SATURATE: f64 = 1.05;
/// HTMLMediaElement.HAVE_CURRENT_DATA.
pub const HAVE_CURRENT_DATA: u32 = 2;

/// Glow or backdrop on means ambient rendering is enabled.
pub fn is_enabled(glow_enabled: bool, backdrop_enabled: bool) -> bool {
    glow_enabled || backdrop_enabled
}

/// A player scrolled off the page draws no glow; the backdrop fills the
/// window, so it is always on screen. Unknown visibility counts as on.
pub fn is_off_screen(
    backdrop_enabled: bool,
    visibility_known: bool,
    visible_canvases: usize,
) -> bool {
    !backdrop_enabled && visibility_known && visible_canvases == 0
}

/// The inputs one tick decides on.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameState {
    pub enabled: bool,
    pub app_hidden: bool,
    pub off_screen: bool,
    pub has_canvas: bool,
    pub has_video: bool,
    pub ready_state: u32,
    pub video_time_changed: bool,
    pub blend_ticks_remaining: u32,
    pub frame_pending: bool,
}

/// Whether this tick draws: enabled, visible, ready, and either the
/// video time moved or the blend is still settling.
pub fn should_draw(state: &FrameState) -> bool {
    !state.frame_pending
        && state.enabled
        && !state.app_hidden
        && !state.off_screen
        && state.has_canvas
        && state.has_video
        && state.ready_state >= HAVE_CURRENT_DATA
        && (state.video_time_changed || state.blend_ticks_remaining > 0)
}

/// Whether a tick that drew nothing stops the timer: hidden, off screen,
/// or paused with the blend settled. Playing or seeking restarts it.
pub fn should_pause_ticking(
    app_hidden: bool,
    off_screen: bool,
    listeners_attached: bool,
    video_paused: bool,
    blend_ticks_remaining: u32,
) -> bool {
    app_hidden || off_screen || (listeners_attached && video_paused && blend_ticks_remaining == 0)
}

/// Whether the timer may (re)start.
pub fn can_resume_ticking(
    timer_running: bool,
    enabled: bool,
    app_hidden: bool,
    off_screen: bool,
) -> bool {
    !timer_running && enabled && !app_hidden && !off_screen
}

/// Blend state after a drawn frame: a time change re-arms the settle
/// ticks; each blended frame spends one; the first frame draws opaque
/// and settles at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlendStep {
    pub alpha: f64,
    pub ticks_remaining: u32,
}

pub fn blend_step(
    has_ambient_frame: bool,
    video_time_changed: bool,
    blend_ticks_remaining: u32,
) -> BlendStep {
    let ticks = if video_time_changed {
        FRAME_SETTLE_TICKS
    } else {
        blend_ticks_remaining
    };
    if has_ambient_frame {
        BlendStep {
            alpha: FRAME_BLEND_ALPHA,
            ticks_remaining: ticks.saturating_sub(1),
        }
    } else {
        BlendStep {
            alpha: 1.0,
            ticks_remaining: 0,
        }
    }
}

/// Draw size for a rotation: a quarter turn stretches over the whole
/// canvas with width and height swapped, like any other frame.
pub fn draw_size(canvas_width: f64, canvas_height: f64, rotation_deg: f64) -> (f64, f64) {
    if rotation_deg % 180.0 != 0.0 {
        (canvas_height, canvas_width)
    } else {
        (canvas_width, canvas_height)
    }
}

/// Canvas transform: mirror scale, center translation, rotation radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTransform {
    pub scale_x: f64,
    pub translate_x: f64,
    pub translate_y: f64,
    pub rotation_rad: f64,
}

pub fn frame_transform(
    canvas_width: f64,
    canvas_height: f64,
    mirrored: bool,
    rotation_deg: f64,
) -> FrameTransform {
    FrameTransform {
        scale_x: if mirrored { -1.0 } else { 1.0 },
        translate_x: canvas_width / 2.0,
        translate_y: canvas_height / 2.0,
        rotation_rad: rotation_deg * std::f64::consts::PI / 180.0,
    }
}

/// Backdrop draw rect: overscanned by twice the blur on every side,
/// where the blur would otherwise fade out at the edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackdropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn backdrop_rect(backdrop_width: f64, backdrop_height: f64) -> BackdropRect {
    let overscan = f64::from(BACKDROP_BLUR_PX) * 2.0;
    BackdropRect {
        x: -overscan,
        y: -overscan,
        width: backdrop_width + 2.0 * overscan,
        height: backdrop_height + 2.0 * overscan,
    }
}

/// Whether starting clears a predecessor's backdrop frame first, so a
/// new player never shows the previous player's frame.
pub fn should_clear_backdrop_on_start(backdrop_enabled: bool, owns_backdrop: bool) -> bool {
    backdrop_enabled && !owns_backdrop
}

/// Whether unmounting clears the backdrop: only its owner does.
pub fn should_clear_backdrop_on_unmount(owns_backdrop: bool) -> bool {
    owns_backdrop
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> FrameState {
        FrameState {
            enabled: true,
            has_canvas: true,
            has_video: true,
            ready_state: HAVE_CURRENT_DATA,
            video_time_changed: true,
            ..FrameState::default()
        }
    }

    #[test]
    fn draw_gates() {
        assert!(should_draw(&ready()));
        assert!(!should_draw(&FrameState {
            frame_pending: true,
            ..ready()
        }));
        assert!(!should_draw(&FrameState {
            app_hidden: true,
            ..ready()
        }));
        assert!(!should_draw(&FrameState {
            ready_state: 1,
            ..ready()
        }));
        // Settled blend and same time: nothing to draw.
        assert!(!should_draw(&FrameState {
            video_time_changed: false,
            blend_ticks_remaining: 0,
            ..ready()
        }));
        assert!(should_draw(&FrameState {
            video_time_changed: false,
            blend_ticks_remaining: 3,
            ..ready()
        }));
    }

    #[test]
    fn off_screen_and_ticking() {
        assert!(is_off_screen(false, true, 0));
        assert!(!is_off_screen(true, true, 0));
        assert!(!is_off_screen(false, false, 0));
        assert!(should_pause_ticking(false, false, true, true, 0));
        assert!(!should_pause_ticking(false, false, true, true, 2));
        assert!(can_resume_ticking(false, true, false, false));
        assert!(!can_resume_ticking(true, true, false, false));
    }

    #[test]
    fn blend_settles() {
        assert_eq!(
            blend_step(false, true, 0),
            BlendStep {
                alpha: 1.0,
                ticks_remaining: 0
            }
        );
        assert_eq!(
            blend_step(true, true, 0).ticks_remaining,
            FRAME_SETTLE_TICKS - 1
        );
        assert_eq!(blend_step(true, false, 1).ticks_remaining, 0);
    }

    #[test]
    fn transform_and_backdrop() {
        assert_eq!(draw_size(80.0, 45.0, 90.0), (45.0, 80.0));
        assert_eq!(draw_size(80.0, 45.0, 180.0), (80.0, 45.0));
        let transform = frame_transform(80.0, 45.0, true, 90.0);
        assert_eq!(transform.scale_x, -1.0);
        assert_eq!(transform.translate_x, 40.0);
        let rect = backdrop_rect(f64::from(BACKDROP_WIDTH), f64::from(BACKDROP_HEIGHT));
        assert_eq!(rect.x, -6.0);
        assert_eq!(rect.width, 60.0);
        assert_eq!(rect.height, 39.0);
        assert!(should_clear_backdrop_on_start(true, false));
        assert!(!should_clear_backdrop_on_start(true, true));
    }
}
