//! Packing PNG images into an ICO file, ported from `encodeIco` in
//! `src/main/appIcon.js`.
//!
//! Caller boundary: Electron's `nativeImage` resizing stays with the
//! caller, which supplies one PNG per size in [`ICO_SIZES`], in order.
//! This module only writes the ICO header and directory entries around
//! those PNG bytes. No JavaScript unit test covers `encodeIco`
//! directly (`tests/unit/app-icon.test.mjs` exercises the icon manager
//! around it); the tests below cover the branches of its source.

/// The square sizes, in pixels, the JavaScript packs into the ICO.
pub const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// Packs `images` (a square size in pixels and its PNG bytes) into an
/// ICO file, which Windows reads since Vista. A size of 256 is stored
/// as 0, as the format requires; other sizes are stored modulo 256,
/// as the JavaScript `ICO_SIZES[index] % 256` does.
pub fn encode_ico(images: &[(u32, &[u8])]) -> Vec<u8> {
    let header_length = 6 + 16 * images.len();
    let mut ico = vec![0u8; header_length];
    // Reserved word stays 0; type 1 is an icon, then the image count.
    ico[2..4].copy_from_slice(&1u16.to_le_bytes());
    ico[4..6].copy_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = header_length;
    for (index, (size, png)) in images.iter().enumerate() {
        let entry = 6 + 16 * index;
        // A size of 0 stands for 256 pixels.
        ico[entry] = (size % 256) as u8;
        ico[entry + 1] = (size % 256) as u8;
        // Color count and reserved byte stay 0; one color plane, 32 bpp.
        ico[entry + 4..entry + 6].copy_from_slice(&1u16.to_le_bytes());
        ico[entry + 6..entry + 8].copy_from_slice(&32u16.to_le_bytes());
        ico[entry + 8..entry + 12].copy_from_slice(&(png.len() as u32).to_le_bytes());
        ico[entry + 12..entry + 16].copy_from_slice(&(offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        ico.extend_from_slice(png);
    }
    ico
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_the_sizes_the_javascript_packs() {
        let pngs: Vec<Vec<u8>> = ICO_SIZES.iter().map(|size| vec![*size as u8; 3]).collect();
        let images: Vec<(u32, &[u8])> = ICO_SIZES
            .iter()
            .copied()
            .zip(pngs.iter().map(Vec::as_slice))
            .collect();
        let ico = encode_ico(&images);
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 6, 0]);
        assert_eq!(ico.len(), 6 + 16 * 6 + 18);
        // The 256-pixel entry stores 0 for width and height.
        let last = 6 + 16 * 5;
        assert_eq!(&ico[last..last + 2], &[0, 0]);
        assert_eq!(&ico[6..8], &[16, 16]);
        // Entries point past the header, each after the previous PNG.
        let first_offset = u32::from_le_bytes(ico[18..22].try_into().unwrap());
        assert_eq!(first_offset, 6 + 16 * 6);
        let second_offset = u32::from_le_bytes(ico[34..38].try_into().unwrap());
        assert_eq!(second_offset, first_offset + 3);
        assert_eq!(&ico[ico.len() - 3..], &[0, 0, 0]);
    }

    #[test]
    fn writes_plane_depth_and_png_lengths() {
        let ico = encode_ico(&[(32, b"png!".as_slice())]);
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(
            &ico[6..22],
            &[32, 32, 0, 0, 1, 0, 32, 0, 4, 0, 0, 0, 22, 0, 0, 0]
        );
        assert_eq!(&ico[22..], b"png!");
    }

    #[test]
    fn an_empty_list_is_just_the_header() {
        assert_eq!(encode_ico(&[]), vec![0, 0, 1, 0, 0, 0]);
    }
}
