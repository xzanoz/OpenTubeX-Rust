//! Encoding a `_NET_WM_ICON` value, ported from `encodeNetWmIcon` and
//! the size choice of `encodeIcon` in `src/main/x11Windows.js`.
//!
//! Caller boundary: Electron's `nativeImage` resizing and the X11
//! connection stay with the caller, which supplies premultiplied BGRA
//! bitmaps (as `toBitmap` returns) and sends the encoded value. This
//! module un-premultiplies each pixel and lays the images out as
//! width, height, then non-premultiplied ARGB in client byte order.
//! No JavaScript unit test covers this module; the tests below cover
//! the branches of its source.

/// The square sizes, in pixels, the JavaScript offers the window.
pub const ICON_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 128];

/// One image to encode: its dimensions and its premultiplied BGRA
/// bitmap, four bytes per pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetWmIconImage<'a> {
    pub width: u32,
    pub height: u32,
    pub bitmap: &'a [u8],
}

/// The sizes from [`ICON_SIZES`] that fit a ChangeProperty request of
/// `max_request_length` four-byte units. The request has 6 units
/// besides the data, and each size adds its width and height words
/// plus one word per pixel; sizes are taken in order while they fit,
/// as the JavaScript filter with its running total does.
pub fn icon_sizes_within_request_limit(max_request_length: u64) -> Vec<u32> {
    let mut units = 6u64;
    ICON_SIZES
        .iter()
        .copied()
        .filter(|size| {
            units += 2 + u64::from(*size) * u64::from(*size);
            units <= max_request_length
        })
        .collect()
}

/// Encodes images as a `_NET_WM_ICON` value: for each size, its width
/// and height, then its pixels as non-premultiplied ARGB in client
/// byte order. A fully transparent pixel becomes zero in every
/// channel; other channels are scaled back up by the alpha, rounded
/// and clamped to 255, as the JavaScript does. The caller supplies a
/// bitmap of `width * height * 4` bytes; a shorter one reads as zeros
/// past its end, where the JavaScript would read `undefined` and
/// produce `NaN` channels.
pub fn encode_net_wm_icon(images: &[NetWmIconImage<'_>]) -> Vec<u8> {
    let total: usize = images
        .iter()
        .map(|image| 8 + image.width as usize * image.height as usize * 4)
        .sum();
    let mut result = Vec::with_capacity(total);
    for image in images {
        result.extend_from_slice(&image.width.to_le_bytes());
        result.extend_from_slice(&image.height.to_le_bytes());
        let pixels = image.width as usize * image.height as usize;
        for pixel in 0..pixels {
            let at = |channel: usize| image.bitmap.get(pixel * 4 + channel).copied().unwrap_or(0);
            let alpha = at(3);
            for channel in 0..3 {
                let value = if alpha == 0 {
                    0
                } else {
                    // Math.round(value * 255 / alpha), clamped to 255.
                    let scaled = (f64::from(at(channel)) * 255.0 / f64::from(alpha)).round();
                    scaled.min(255.0) as u8
                };
                result.push(value);
            }
            result.push(alpha);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_pixels_pass_through_with_their_alpha() {
        let bitmap = [10, 20, 30, 255, 40, 50, 60, 255];
        let encoded = encode_net_wm_icon(&[NetWmIconImage {
            width: 2,
            height: 1,
            bitmap: &bitmap,
        }]);
        assert_eq!(
            encoded,
            vec![2, 0, 0, 0, 1, 0, 0, 0, 10, 20, 30, 255, 40, 50, 60, 255]
        );
    }

    #[test]
    fn translucent_pixels_are_unpremultiplied_and_clamped() {
        // 64 at alpha 128 scales to 128 (127.5 rounds up); 200 at
        // alpha 128 would scale past 255 and clamps.
        let bitmap = [64, 200, 0, 128];
        let encoded = encode_net_wm_icon(&[NetWmIconImage {
            width: 1,
            height: 1,
            bitmap: &bitmap,
        }]);
        assert_eq!(&encoded[8..], &[128, 255, 0, 128]);
    }

    #[test]
    fn fully_transparent_pixels_become_zero() {
        let bitmap = [90, 80, 70, 0];
        let encoded = encode_net_wm_icon(&[NetWmIconImage {
            width: 1,
            height: 1,
            bitmap: &bitmap,
        }]);
        assert_eq!(&encoded[8..], &[0, 0, 0, 0]);
    }

    #[test]
    fn images_follow_each_other_and_empty_is_empty() {
        let one = [1, 2, 3, 255];
        let encoded = encode_net_wm_icon(&[
            NetWmIconImage {
                width: 1,
                height: 1,
                bitmap: &one,
            },
            NetWmIconImage {
                width: 1,
                height: 1,
                bitmap: &one,
            },
        ]);
        assert_eq!(encoded.len(), 24);
        assert_eq!(&encoded[12..16], &[1, 0, 0, 0]);
        assert!(encode_net_wm_icon(&[]).is_empty());
    }

    #[test]
    fn sizes_are_taken_while_the_request_fits() {
        // 6 + (2 + 16^2) = 264 units for the first size alone.
        assert!(icon_sizes_within_request_limit(263).is_empty());
        assert_eq!(icon_sizes_within_request_limit(264), vec![16]);
        // Adding 24 costs 578 more, 32 another 1026.
        assert_eq!(icon_sizes_within_request_limit(841), vec![16]);
        assert_eq!(icon_sizes_within_request_limit(842), vec![16, 24]);
        assert_eq!(
            icon_sizes_within_request_limit(u64::MAX),
            ICON_SIZES.to_vec()
        );
    }
}
