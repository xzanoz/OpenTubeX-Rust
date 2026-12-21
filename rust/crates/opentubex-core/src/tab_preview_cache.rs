//! Port of `src/main/tabs/tabPreviewCache.js`. The unit tests below
//! mirror `tests/unit/tab-preview-cache.test.mjs`.
//!
//! Node's `crypto` becomes a local SHA-256 and `/dev/urandom` (with a
//! time-and-process fallback) for the random UUID; non-string values
//! other than `None` cannot be represented.

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

// Previews are lossy tolerant screenshots, and JPEG stores them at roughly a
// third of the PNG size, which pays for capturing them at a sharp resolution.
pub const TAB_PREVIEW_JPEG_QUALITY: u32 = 82;
pub const TAB_PREVIEW_FILE_EXTENSION: &str = ".jpg";
const TAB_AVATAR_HASH_LENGTH: usize = 32;
// Previews are written to a temporary name and renamed into place, so a failed
// write cannot truncate the entry that is already there.
const TAB_PREVIEW_TEMP_SUFFIX: &str = ".tmp";
const PNG_MAGIC: u32 = 0x8950_4e47;

fn is_hex(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`, case-insensitive.
fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(length, part)| part.len() == *length && is_hex(part))
        && matches!(parts[2].as_bytes()[0], b'1'..=b'5')
        && matches!(
            parts[3].as_bytes()[0].to_ascii_lowercase(),
            b'8' | b'9' | b'a' | b'b'
        )
}

fn strip_extension<'a>(value: &'a str, extensions: &[&str]) -> Option<&'a str> {
    let lower = value.to_ascii_lowercase();
    extensions
        .iter()
        .find(|extension| lower.ends_with(*extension))
        .map(|extension| &value[..value.len() - extension.len()])
}

/// `.png` is still accepted so caches written by older versions keep working.
fn is_tab_preview_file_name(value: &str) -> bool {
    strip_extension(value, &[".jpg", ".png"]).is_some_and(is_uuid)
        // Avatars are named after their contents so that every tab of the same
        // channel points at one file instead of storing a byte identical copy
        // each. Older caches still hold per tab avatars under the random name
        // above, which stay valid.
        || value
            .to_ascii_lowercase()
            .strip_prefix("avatar-")
            .and_then(|rest| rest.strip_suffix(".jpg"))
            .is_some_and(|hash| hash.len() == 32 && is_hex(hash))
}

/// The file name, or `None` when it is not one of ours.
pub fn normalize_tab_preview_file_name(value: Option<&str>) -> Option<String> {
    value
        .filter(|value| is_tab_preview_file_name(value))
        .map(str::to_string)
}

fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();
    if !filled {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0)
            ^ (u64::from(std::process::id()) << 32)
            ^ COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
        for byte in &mut bytes {
            // xorshift64*
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            *byte = (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 56) as u8;
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().fold(String::new(), |mut acc, byte| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{byte:02x}");
        acc
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

pub fn create_tab_preview_file_name() -> String {
    random_uuid() + TAB_PREVIEW_FILE_EXTENSION
}

/// The name of the cache entry that holds these exact avatar bytes. Tabs of the
/// same channel resolve to the same name and therefore share a single file.
pub fn create_tab_avatar_file_name(buffer: &[u8]) -> String {
    let hash: String = sha256(buffer).iter().fold(String::new(), |mut acc, byte| {
        use std::fmt::Write as _;
        let _ = write!(acc, "{byte:02x}");
        acc
    });
    format!(
        "avatar-{}{}",
        &hash[..TAB_AVATAR_HASH_LENGTH],
        TAB_PREVIEW_FILE_EXTENSION
    )
}

/// A scratch name to write to before renaming over the real entry.
pub fn create_tab_preview_temp_file_name() -> String {
    create_tab_preview_file_name() + TAB_PREVIEW_TEMP_SUFFIX
}

pub fn is_tab_preview_temp_file_name(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        value
            .to_ascii_lowercase()
            .strip_suffix(TAB_PREVIEW_TEMP_SUFFIX)
            .is_some_and(|name| strip_extension(name, &[".jpg", ".png"]).is_some_and(is_uuid))
    })
}

/// Whether a cached file can be overwritten in place, which is only true when
/// its extension matches what this version writes.
pub fn is_reusable_tab_preview_file_name(file_name: Option<&str>) -> bool {
    file_name.is_some_and(|file_name| {
        file_name
            .to_ascii_lowercase()
            .ends_with(TAB_PREVIEW_FILE_EXTENSION)
    })
}

pub fn is_tab_preview_data_url(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        ["data:image/jpeg;base64,", "data:image/png;base64,"]
            .iter()
            .find_map(|prefix| value.strip_prefix(prefix))
            .is_some_and(|data| {
                !data.is_empty()
                    && data.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
                    })
            })
    })
}

/// The grayscale filter a preview was captured with: '' for none, otherwise the
/// grayscale scope. Anything else counts as none.
pub fn normalize_tab_preview_filter(value: Option<&str>) -> String {
    match value {
        Some(value)
            if value.len() <= 32
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') =>
        {
            value.to_string()
        }
        _ => String::new(),
    }
}

pub fn tab_preview_buffer_to_data_url(buffer: &[u8]) -> String {
    // Caches can hold PNGs written by older versions, so the type comes from the
    // file's magic bytes rather than from what this version writes.
    let is_png = buffer.len() >= 4
        && u32::from_be_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) == PNG_MAGIC;
    format!(
        "data:image/{};base64,{}",
        if is_png { "png" } else { "jpeg" },
        base64_encode(buffer)
    )
}

/// Picks the cached previews that no tab refers to any more. Tabs delete their
/// own preview when they close, so these are the ones left behind by a crash or
/// a forced quit, with nothing left to point at them.
///
/// Scratch files are always stale here: this runs before any window exists, so
/// one can only be left over from a write that never finished.
///
/// Anything else that is not a preview file name is left alone rather than
/// deleted, so an unrelated file that ends up in the directory survives.
pub fn select_orphaned_tab_previews(
    file_names: &[String],
    referenced_file_names: &[Option<String>],
) -> Vec<String> {
    let referenced: Vec<String> = referenced_file_names
        .iter()
        .filter_map(|file_name| normalize_tab_preview_file_name(file_name.as_deref()))
        .map(|file_name| file_name.to_ascii_lowercase())
        .collect();
    file_names
        .iter()
        .filter(|file_name| {
            is_tab_preview_temp_file_name(Some(file_name))
                || (normalize_tab_preview_file_name(Some(file_name)).is_some()
                    && !referenced.contains(&file_name.to_ascii_lowercase()))
        })
        .cloned()
        .collect()
}

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bytes = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for index in 0..4 {
            encoded.push(if index <= chunk.len() {
                ALPHABET[(value >> (18 - 6 * index)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    encoded
}

fn sha256(data: &[u8]) -> [u8; 32] {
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
    let bit_length = (data.len() as u64) * 8;
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut words = [0u32; 64];
        for (index, word) in words.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[index * 4],
                block[index * 4 + 1],
                block[index * 4 + 2],
                block[index * 4 + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = words[index - 15].rotate_right(7)
                ^ words[index - 15].rotate_right(18)
                ^ (words[index - 15] >> 3);
            let s1 = words[index - 2].rotate_right(17)
                ^ words[index - 2].rotate_right(19)
                ^ (words[index - 2] >> 10);
            words[index] = words[index - 16]
                .wrapping_add(s0)
                .wrapping_add(words[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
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
    let mut digest = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: [u8; 6] = [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10];
    const PNG: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn rejects_file_names_that_are_not_previews() {
        // The JS list's `42` is unrepresentable in the Rust signature.
        for value in [
            Some("../escape.jpg"),
            Some("notauuid.jpg"),
            Some("x.svg"),
            Some(""),
            None,
        ] {
            assert_eq!(normalize_tab_preview_file_name(value), None);
        }
    }

    #[test]
    fn accepts_both_preview_data_url_types_and_nothing_else() {
        assert!(is_tab_preview_data_url(Some(
            &tab_preview_buffer_to_data_url(&JPEG)
        )));
        assert!(is_tab_preview_data_url(Some(
            &tab_preview_buffer_to_data_url(&PNG)
        )));
        assert!(!is_tab_preview_data_url(Some(
            "data:image/svg+xml;base64,PHN2Zy8+"
        )));
        assert!(!is_tab_preview_data_url(Some(
            "https://i.ytimg.com/vi/x/mqdefault.jpg"
        )));
        assert!(!is_tab_preview_data_url(None));
    }

    #[test]
    fn deletes_only_previews_no_tab_refers_to() {
        let kept = "1c2f1f8e-4c9c-4f0e-8f1a-2b3c4d5e6f70.jpg";
        let legacy_kept = "2c2f1f8e-4c9c-4f0e-8f1a-2b3c4d5e6f71.png";
        let orphan = "3c2f1f8e-4c9c-4f0e-8f1a-2b3c4d5e6f72.jpg";
        let orphans = select_orphaned_tab_previews(
            &names(&[kept, legacy_kept, orphan]),
            &[
                Some(kept.into()),
                Some(legacy_kept.into()),
                None,
                None,
                Some("not-a-preview.jpg".into()),
            ],
        );
        assert_eq!(orphans, [orphan]);
    }

    #[test]
    fn leaves_unrelated_files_in_the_cache_directory_alone() {
        let orphans =
            select_orphaned_tab_previews(&names(&["README.md", ".keep", "thumbs.db"]), &[]);
        assert_eq!(orphans, Vec::<String>::new());
    }

    #[test]
    fn sweeps_up_scratch_files_left_by_an_interrupted_write() {
        let kept = "1c2f1f8e-4c9c-4f0e-8f1a-2b3c4d5e6f70.jpg";
        let temp = create_tab_preview_temp_file_name();
        // Pruning runs before any window exists, so a scratch file can only be
        // left over from a write that never finished - even for a referenced tab.
        assert_eq!(
            select_orphaned_tab_previews(&names(&[kept, &temp]), &[Some(kept.into())]),
            [temp]
        );
    }

    #[test]
    fn accepts_content_addressed_avatars_alongside_the_random_names() {
        let avatar_file_name = create_tab_avatar_file_name(b"channel avatar bytes");
        // SHA-256 of the bytes, truncated, as Node's crypto produces.
        assert_eq!(
            avatar_file_name,
            "avatar-daac6885e1bb725223cd446f0fe10ef9.jpg"
        );
        assert_eq!(
            normalize_tab_preview_file_name(Some(&avatar_file_name)).as_deref(),
            Some(avatar_file_name.as_str())
        );
        assert!(is_reusable_tab_preview_file_name(Some(&avatar_file_name)));
        assert!(!is_tab_preview_temp_file_name(Some(&avatar_file_name)));
        // Path traversal stays rejected
        assert_eq!(
            normalize_tab_preview_file_name(Some("avatar-../../etc/passwd.jpg")),
            None
        );
        assert_eq!(normalize_tab_preview_file_name(Some("avatar-zz.jpg")), None);
    }

    #[test]
    fn keeps_an_avatar_that_a_tab_still_refers_to_and_prunes_the_rest() {
        let shared = create_tab_avatar_file_name(b"channel avatar bytes");
        let stale = create_tab_avatar_file_name(b"an avatar nothing points at");
        assert_eq!(
            select_orphaned_tab_previews(&[shared.clone(), stale.clone()], &[Some(shared)]),
            [stale]
        );
    }
}
