//! Port of `src/ytDlpPlaybackCacheSettings.js`. There is no JS unit test
//! for this module itself (`tests/unit/yt-dlp-playback-cache.test.mjs`
//! only injects it into the cache handler); the tests below cover the
//! branches of the source function.
//!
//! The caller converts the stored setting with the JS `Number(value)` and
//! passes the result, so a missing or non-numeric setting arrives as
//! `f64::NAN` and `null`/empty values arrive as `0.0`, as in the JS.

pub const DEFAULT_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB: i64 = 5;
pub const MIN_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB: i64 = 0;
pub const MAX_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB: i64 = 16;

pub fn normalize_yt_dlp_playback_cache_max_entry_size(value: f64) -> i64 {
    if value.is_finite()
        && value.fract() == 0.0
        && value >= MIN_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB as f64
        && value <= MAX_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB as f64
    {
        value as i64
    } else {
        DEFAULT_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_inside_the_range_are_kept() {
        assert_eq!(normalize_yt_dlp_playback_cache_max_entry_size(0.0), 0);
        assert_eq!(normalize_yt_dlp_playback_cache_max_entry_size(5.0), 5);
        assert_eq!(normalize_yt_dlp_playback_cache_max_entry_size(16.0), 16);
        assert_eq!(normalize_yt_dlp_playback_cache_max_entry_size(-0.0), 0);
    }

    #[test]
    fn anything_else_falls_back_to_the_default() {
        for value in [-1.0, 17.0, 5.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                normalize_yt_dlp_playback_cache_max_entry_size(value),
                DEFAULT_YT_DLP_PLAYBACK_CACHE_MAX_ENTRY_SIZE_MB,
                "{value}"
            );
        }
    }
}
