//! Playlist thumbnail normalization decisions, ported from
//! `src/renderer/helpers/playlist-thumbnails.js`
//! (`normalizePlaylistThumbnail`). No JavaScript parity test exists for
//! this module, so the tests below cover the branches of the source
//! directly.
//!
//! Caller boundary: the caller owns the `Blob`/object URL, image
//! decoding, the canvas, and the WebP encoding at quality 0.9. It
//! validates an imported data URL with [`validate_imported_thumbnail`]
//! (a selected file skips validation, as in the source), decodes the
//! image, asks [`plan_thumbnail`] what to do with its natural size,
//! encodes at the planned canvas size, and checks the result with
//! [`check_encoded_thumbnail`]. For a selected file it revokes the
//! object URL in a `finally`, including when decoding or encoding
//! fails; [`revoke_object_url_after`] records that rule. Lengths are
//! JavaScript string lengths; a data URL is ASCII, so byte length
//! matches.

/// Longest accepted thumbnail data URL, imported or encoded.
pub const MAX_THUMBNAIL_DATA_URL_LENGTH: usize = 2_000_000;

/// Largest canvas width a thumbnail is scaled down to.
pub const MAX_THUMBNAIL_WIDTH: u32 = 1280;

/// Largest canvas height a thumbnail is scaled down to.
pub const MAX_THUMBNAIL_HEIGHT: u32 = 720;

/// The errors `normalizePlaylistThumbnail` throws, with its messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbnailError {
    /// An imported source that is not a bounded raster data URL.
    InvalidData,
    /// A decoded image with a zero natural width or height.
    NoDimensions,
    /// The encoded thumbnail is longer than the limit.
    TooLarge,
}

impl ThumbnailError {
    /// The message of the JavaScript `Error` this stands for.
    pub fn message(self) -> &'static str {
        match self {
            ThumbnailError::InvalidData => "Invalid playlist thumbnail data",
            ThumbnailError::NoDimensions => "Image has no dimensions",
            ThumbnailError::TooLarge => "Playlist thumbnail is too large",
        }
    }
}

/// Whether the source is a selected file (`Blob`) or an imported
/// data URL string. Anything else is invalid imported data in the
/// source, which the caller reports as [`ThumbnailError::InvalidData`]
/// without calling [`validate_imported_thumbnail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbnailSource {
    File,
    ImportedDataUrl,
}

/// Validate an imported thumbnail: a `data:image/webp`, `png`, or
/// `jpeg` base64 URL within the length limit, matching
/// `/^data:image\/(?:webp|png|jpeg);base64,[A-Za-z0-9+/]+={0,2}$/`.
pub fn validate_imported_thumbnail(source: &str) -> Result<(), ThumbnailError> {
    if source.len() > MAX_THUMBNAIL_DATA_URL_LENGTH {
        return Err(ThumbnailError::InvalidData);
    }
    let payload = ["webp", "png", "jpeg"]
        .iter()
        .find_map(|kind| source.strip_prefix(&format!("data:image/{kind};base64,")))
        .ok_or(ThumbnailError::InvalidData)?;
    let padding = payload.len() - payload.trim_end_matches('=').len();
    let body = &payload[..payload.len() - padding];
    let valid = padding <= 2
        && !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/');
    if valid {
        Ok(())
    } else {
        Err(ThumbnailError::InvalidData)
    }
}

/// What to do with a decoded thumbnail image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbnailPlan {
    /// An already bounded import, kept intact to avoid another lossy
    /// encoding. The caller returns the source string unchanged.
    KeepImported,
    /// Draw onto a canvas of this size and encode as WebP.
    Encode { width: u32, height: u32 },
}

/// Decide from the decoded natural size, as the source does: zero
/// dimensions are an error, the scale is
/// `min(1, 1280 / width, 720 / height)`, an unscaled import is kept,
/// and canvas dimensions are `max(1, round(size * scale))`.
pub fn plan_thumbnail(
    source: ThumbnailSource,
    natural_width: u32,
    natural_height: u32,
) -> Result<ThumbnailPlan, ThumbnailError> {
    if natural_width == 0 || natural_height == 0 {
        return Err(ThumbnailError::NoDimensions);
    }
    let scale = 1.0f64
        .min(MAX_THUMBNAIL_WIDTH as f64 / natural_width as f64)
        .min(MAX_THUMBNAIL_HEIGHT as f64 / natural_height as f64);
    if source == ThumbnailSource::ImportedDataUrl && scale == 1.0 {
        return Ok(ThumbnailPlan::KeepImported);
    }
    Ok(ThumbnailPlan::Encode {
        width: ((natural_width as f64 * scale).round() as u32).max(1),
        height: ((natural_height as f64 * scale).round() as u32).max(1),
    })
}

/// Accept an encoded thumbnail within the length limit.
pub fn check_encoded_thumbnail(encoded_length: usize) -> Result<(), ThumbnailError> {
    if encoded_length > MAX_THUMBNAIL_DATA_URL_LENGTH {
        Err(ThumbnailError::TooLarge)
    } else {
        Ok(())
    }
}

/// The source revokes the object URL in a `finally` for a selected
/// file, on success and on every failure after the URL was created.
/// An imported data URL creates none.
pub fn revoke_object_url_after(source: ThumbnailSource) -> bool {
    source == ThumbnailSource::File
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_data_urls_are_validated_like_the_regex() {
        for ok in [
            "data:image/webp;base64,AAAA",
            "data:image/png;base64,ab+/09==",
            "data:image/jpeg;base64,A=",
        ] {
            assert_eq!(validate_imported_thumbnail(ok), Ok(()), "{ok}");
        }
        for bad in [
            "",
            "data:image/gif;base64,AAAA",
            "data:image/png;base64,",
            "data:image/png;base64,===",
            "data:image/png;base64,AAA===",
            "data:image/png;base64,AA=A",
            "data:image/png;base64,AA A",
            "data:image/png,AAAA",
            "https://example.com/thumb.png",
        ] {
            assert_eq!(
                validate_imported_thumbnail(bad),
                Err(ThumbnailError::InvalidData),
                "{bad}"
            );
        }
        let prefix = "data:image/png;base64,";
        let at_limit = format!(
            "{prefix}{}",
            "A".repeat(MAX_THUMBNAIL_DATA_URL_LENGTH - prefix.len())
        );
        assert_eq!(validate_imported_thumbnail(&at_limit), Ok(()));
        assert_eq!(
            validate_imported_thumbnail(&format!("{at_limit}A")),
            Err(ThumbnailError::InvalidData)
        );
    }

    #[test]
    fn bounded_imports_are_kept_and_files_are_always_encoded() {
        assert_eq!(
            plan_thumbnail(ThumbnailSource::ImportedDataUrl, 1280, 720),
            Ok(ThumbnailPlan::KeepImported)
        );
        assert_eq!(
            plan_thumbnail(ThumbnailSource::ImportedDataUrl, 640, 360),
            Ok(ThumbnailPlan::KeepImported)
        );
        assert_eq!(
            plan_thumbnail(ThumbnailSource::File, 640, 360),
            Ok(ThumbnailPlan::Encode {
                width: 640,
                height: 360
            })
        );
    }

    #[test]
    fn oversized_images_scale_down_to_the_canvas_bounds() {
        assert_eq!(
            plan_thumbnail(ThumbnailSource::ImportedDataUrl, 2560, 1440),
            Ok(ThumbnailPlan::Encode {
                width: 1280,
                height: 720
            })
        );
        // Height is the limiting side here.
        assert_eq!(
            plan_thumbnail(ThumbnailSource::File, 1280, 1440),
            Ok(ThumbnailPlan::Encode {
                width: 640,
                height: 720
            })
        );
        // Rounding never produces a zero canvas side.
        assert_eq!(
            plan_thumbnail(ThumbnailSource::File, 100_000, 1),
            Ok(ThumbnailPlan::Encode {
                width: 1280,
                height: 1
            })
        );
    }

    #[test]
    fn zero_dimensions_and_oversized_encodings_are_errors() {
        assert_eq!(
            plan_thumbnail(ThumbnailSource::File, 0, 720),
            Err(ThumbnailError::NoDimensions)
        );
        assert_eq!(
            plan_thumbnail(ThumbnailSource::ImportedDataUrl, 1280, 0),
            Err(ThumbnailError::NoDimensions)
        );
        assert_eq!(
            check_encoded_thumbnail(MAX_THUMBNAIL_DATA_URL_LENGTH),
            Ok(())
        );
        assert_eq!(
            check_encoded_thumbnail(MAX_THUMBNAIL_DATA_URL_LENGTH + 1),
            Err(ThumbnailError::TooLarge)
        );
        assert_eq!(
            ThumbnailError::InvalidData.message(),
            "Invalid playlist thumbnail data"
        );
        assert_eq!(
            ThumbnailError::NoDimensions.message(),
            "Image has no dimensions"
        );
        assert_eq!(
            ThumbnailError::TooLarge.message(),
            "Playlist thumbnail is too large"
        );
    }

    #[test]
    fn only_files_have_an_object_url_to_revoke() {
        assert!(revoke_object_url_after(ThumbnailSource::File));
        assert!(!revoke_object_url_after(ThumbnailSource::ImportedDataUrl));
    }
}
