//! Port of `src/renderer/helpers/player/manifestTypes.js`.
//!
//! The JavaScript module is kept apart from `./utils`, which loads Shaka
//! Player, so callers can name a manifest type without loading the player.
//! There is no direct JavaScript unit test for these constants; other unit
//! tests stub them with the same values. The tests below are written from
//! the source constants.

/// The MIME type of a DASH manifest.
pub const MANIFEST_TYPE_DASH: &str = "application/dash+xml";

/// The MIME type of an HLS manifest.
pub const MANIFEST_TYPE_HLS: &str = "application/x-mpegurl";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_types_match_the_javascript_constants() {
        assert_eq!(MANIFEST_TYPE_DASH, "application/dash+xml");
        assert_eq!(MANIFEST_TYPE_HLS, "application/x-mpegurl");
        assert_ne!(MANIFEST_TYPE_DASH, MANIFEST_TYPE_HLS);
    }
}
