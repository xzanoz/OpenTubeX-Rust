//! Pinned FFmpeg builds, ported from `src/main/ffmpegBuilds.js`.
//!
//! The pins themselves (ffmpegBuilds.json) stay with the caller, as does
//! the download; the SHA-256 check is inlined so the module needs no
//! dependency. The unit tests mirror the FFmpeg cases in
//! `tests/unit/yt-dlp-managed-update.test.mjs`.

/// An archive that contains FFmpeg or FFprobe, pinned by checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedFfmpegArchive {
    pub url: String,
    pub sha256: String,
}

/// The archives that contain FFmpeg and FFprobe. On Windows both point to
/// the same archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedFfmpegBuild {
    pub ffmpeg: PinnedFfmpegArchive,
    pub ffprobe: PinnedFfmpegArchive,
}

/// Picks the build for this system from the pins, keyed `platform-arch`.
/// Windows on Arm runs the x64 build through emulation.
pub fn get_pinned_ffmpeg_build<'a>(
    pins: &[(&str, &'a PinnedFfmpegBuild)],
    platform: &str,
    arch: &str,
) -> Result<&'a PinnedFfmpegBuild, String> {
    let arch = if platform == "win32" && arch == "arm64" {
        "x64"
    } else {
        arch
    };
    let key = format!("{platform}-{arch}");
    pins.iter()
        .find(|(name, _)| *name == key)
        .map(|(_, build)| *build)
        .ok_or_else(|| format!("No FFmpeg build is available for {platform} {arch}"))
}

/// The error code a checksum mismatch carries.
pub const MANAGED_TOOL_VERIFICATION_FAILED: &str = "MANAGED_TOOL_VERIFICATION_FAILED";

/// A download that does not match its pinned checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegVerificationError {
    pub message: String,
    pub code: &'static str,
}

/// Checks a download against the hash pinned in the app, so a compromised
/// download host cannot serve a different build.
pub fn verify_pinned_ffmpeg_archive(
    data: &[u8],
    archive: &PinnedFfmpegArchive,
) -> Result<(), FfmpegVerificationError> {
    if sha256_hex(data) != archive.sha256 {
        return Err(FfmpegVerificationError {
            message: format!(
                "The downloaded {} does not match its pinned checksum",
                archive.url
            ),
            code: MANAGED_TOOL_VERIFICATION_FAILED,
        });
    }
    Ok(())
}

/// The SHA-256 of `data` as lowercase hex, as `createHash('sha256')` gives.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    state.iter().fold(String::new(), |mut acc, word| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{word:08x}");
        acc
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(url: &str, contents: &str) -> PinnedFfmpegArchive {
        PinnedFfmpegArchive {
            url: url.to_string(),
            sha256: sha256_hex(contents.as_bytes()),
        }
    }

    #[test]
    fn sha256_matches_the_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Longer than one block, so the padding crosses into a second.
        assert_eq!(
            sha256_hex(&[b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn windows_on_arm_picks_the_pinned_x64_archive() {
        let shared = archive("https://example.invalid/win64.zip", "win64");
        let build = PinnedFfmpegBuild {
            ffmpeg: shared.clone(),
            ffprobe: shared,
        };
        let pins = [("win32-x64", &build)];
        let picked = get_pinned_ffmpeg_build(&pins, "win32", "arm64").unwrap();
        assert_eq!(picked.ffmpeg, picked.ffprobe);
        assert_eq!(
            verify_pinned_ffmpeg_archive(b"win64", &picked.ffmpeg),
            Ok(())
        );
    }

    #[test]
    fn systems_without_a_pinned_build_get_the_named_error() {
        let build = PinnedFfmpegBuild {
            ffmpeg: archive("https://example.invalid/ffmpeg.zip", "ffmpeg"),
            ffprobe: archive("https://example.invalid/ffprobe.zip", "ffprobe"),
        };
        let pins = [("linux-x64", &build)];
        assert_eq!(
            get_pinned_ffmpeg_build(&pins, "linux", "ia32"),
            Err("No FFmpeg build is available for linux ia32".to_string())
        );
        // Only Windows on Arm is remapped.
        assert!(get_pinned_ffmpeg_build(&pins, "linux", "arm64").is_err());
    }

    #[test]
    fn a_tampered_download_does_not_match_its_pinned_checksum() {
        let pinned = archive("https://example.invalid/ffprobe.zip", "ffprobe");
        let error = verify_pinned_ffmpeg_archive(b"tampered", &pinned).unwrap_err();
        assert_eq!(error.code, "MANAGED_TOOL_VERIFICATION_FAILED");
        assert_eq!(
            error.message,
            "The downloaded https://example.invalid/ffprobe.zip does not match its pinned checksum"
        );
    }
}
