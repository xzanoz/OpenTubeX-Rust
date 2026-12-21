//! Port of `src/renderer/helpers/player/segmentPrefetch.js`.

/// shaka-player's default, which means that segments are fetched one after another.
pub const DEFAULT_SEGMENT_PREFETCH_LIMIT: u32 = 1;

pub const MAX_SEGMENT_PREFETCH_LIMIT: u32 = 10;

/// How many segments per stream shaka-player may download in parallel ahead of the playhead.
///
/// SABR is a stateful protocol, where every request depends on the state that the server
/// returned for the previous one, so parallel segment requests aren't possible there
/// and we have to stick with shaka-player's default.
///
/// `configured_limit` is the user's setting, a JavaScript number, so it
/// arrives as an `f64` and can be fractional or non-finite.
pub fn resolve_segment_prefetch_limit(configured_limit: f64, is_sabr: bool) -> u32 {
    if is_sabr || !configured_limit.is_finite() {
        return DEFAULT_SEGMENT_PREFETCH_LIMIT;
    }

    // The cast saturates, so a huge finite limit clamps instead of wrapping.
    (configured_limit.trunc() as i64).clamp(
        i64::from(DEFAULT_SEGMENT_PREFETCH_LIMIT),
        i64::from(MAX_SEGMENT_PREFETCH_LIMIT),
    ) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/segment-prefetch.test.mjs.
    #[test]
    fn sabr_always_falls_back_to_sequential_fetching() {
        // SABR requests depend on the state returned by the previous request,
        // so they can't be run in parallel
        assert_eq!(
            resolve_segment_prefetch_limit(8.0, true),
            DEFAULT_SEGMENT_PREFETCH_LIMIT
        );
    }

    #[test]
    fn truncates_and_clamps_the_configured_limit() {
        assert_eq!(resolve_segment_prefetch_limit(8.0, false), 8);
        assert_eq!(resolve_segment_prefetch_limit(3.9, false), 3);
        assert_eq!(resolve_segment_prefetch_limit(0.0, false), 1);
        assert_eq!(resolve_segment_prefetch_limit(-3.9, false), 1);
        assert_eq!(resolve_segment_prefetch_limit(11.0, false), 10);
        assert_eq!(resolve_segment_prefetch_limit(1e30, false), 10);
    }

    #[test]
    fn non_finite_limits_fall_back_to_sequential_fetching() {
        for limit in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(resolve_segment_prefetch_limit(limit, false), 1, "{limit}");
        }
    }
}
