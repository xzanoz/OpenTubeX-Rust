//! Port of `src/main/ytDlpSignature.js`.
//!
//! Caller boundary: the RSA verification itself and hashing the download
//! with SHA-256 stay with the caller, which holds the yt-dlp release key.
//! This module parses the detached OpenPGP signature exactly as strictly
//! as the source, reads its creation time, builds the trailer and padding
//! the verification needs, and finds a file's entry in a `sha256sum` style
//! checksum file. Anything the source rejects or throws on comes back as
//! `None` or a named outcome here.

/// Error code the renderer translates for a failed verification.
pub const VERIFICATION_FAILED_CODE: &str = "MANAGED_TOOL_VERIFICATION_FAILED";
/// Error code for a signed release older than the installed one.
pub const DOWNGRADE_CODE: &str = "MANAGED_TOOL_DOWNGRADE";

/// The hash algorithms the source accepts, by OpenPGP algorithm id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgorithm {
    Sha256,
    Sha512,
}

impl HashAlgorithm {
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            8 => Some(Self::Sha256),
            10 => Some(Self::Sha512),
            _ => None,
        }
    }

    /// The name Node's crypto knows it by.
    pub fn node_name(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
        }
    }
}

fn read_u16_be(bytes: &[u8], offset: usize) -> Option<u16> {
    let pair = bytes.get(offset..offset + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

fn read_u32_be(bytes: &[u8], offset: usize) -> Option<u32> {
    let quad = bytes.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([quad[0], quad[1], quad[2], quad[3]]))
}

/// Reads the signature creation time, which RFC 4880 requires in the
/// hashed subpackets, in seconds since the Unix epoch. Subpacket lengths
/// use the same one, two, and five octet forms as packet lengths; the
/// critical bit of the type octet is masked off, as in the source.
pub fn signature_creation_time(subpackets: &[u8]) -> Option<u32> {
    let mut offset = 0usize;
    while offset < subpackets.len() {
        let first = subpackets[offset];
        offset += 1;
        let length = if first == 255 {
            let length = read_u32_be(subpackets, offset)? as usize;
            offset += 4;
            length
        } else if first >= 192 {
            let second = *subpackets.get(offset)? as usize;
            offset += 1;
            ((first as usize - 192) << 8) + second + 192
        } else {
            first as usize
        };
        let kind = subpackets.get(offset)?;
        if kind & 0x7f == 2 && length == 5 {
            return read_u32_be(subpackets, offset + 1);
        }
        offset += length;
    }
    None
}

/// A parsed detached binary OpenPGP v4 RSA signature, ready for the
/// caller's RSA verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedSignature {
    pub hash_algorithm: HashAlgorithm,
    /// Length of the hashed area: the six fixed octets plus the hashed
    /// subpackets. The signed bytes are the data, the body up to here,
    /// then [`ParsedSignature::trailer`].
    pub hashed_length: usize,
    /// Where the body starts in the signature packet.
    pub body_offset: usize,
    /// The signed creation time, when the hashed subpackets carry one.
    pub signed_at: Option<u32>,
    /// Where the RSA value starts in the signature packet.
    pub value_offset: usize,
    /// Length of the RSA value; OpenPGP strips its leading zero bytes, so
    /// the caller pads it back to the modulus length.
    pub value_length: usize,
}

impl ParsedSignature {
    /// The RFC 4880 trailer appended to the hashed area before hashing.
    pub fn trailer(&self) -> [u8; 6] {
        let mut trailer = [0u8; 6];
        trailer[0..2].copy_from_slice(&0x04ffu16.to_be_bytes());
        trailer[2..6].copy_from_slice(&(self.hashed_length as u32).to_be_bytes());
        trailer
    }

    /// Zero bytes to put back in front of the value for the modulus.
    pub fn value_padding(&self, modulus_bytes: usize) -> usize {
        modulus_bytes.saturating_sub(self.value_length)
    }
}

/// Parses a detached binary OpenPGP v4 RSA signature (RFC 4880 section
/// 5.2.4). Anything else is rejected rather than parsed, including a
/// partial body length, trailing bytes, and a value longer than the
/// modulus.
pub fn parse_openpgp_signature(signature: &[u8], modulus_bytes: usize) -> Option<ParsedSignature> {
    let header = *signature.first()?;
    if header & 0x80 == 0 {
        return None;
    }
    let mut offset = 1usize;
    let length = if header & 0x40 != 0 {
        if header & 0x3f != 2 {
            return None;
        }
        let first = *signature.get(offset)?;
        offset += 1;
        if first < 192 {
            first as usize
        } else if first < 224 {
            let second = *signature.get(offset)? as usize;
            offset += 1;
            ((first as usize - 192) << 8) + second + 192
        } else if first == 255 {
            let length = read_u32_be(signature, offset)? as usize;
            offset += 4;
            length
        } else {
            return None;
        }
    } else {
        if (header >> 2) & 0x0f != 2 {
            return None;
        }
        let length_bytes = match header & 0x03 {
            0 => 1,
            1 => 2,
            2 => 4,
            _ => return None,
        };
        let mut length = 0usize;
        for index in 0..length_bytes {
            length = (length << 8) | *signature.get(offset + index)? as usize;
        }
        offset += length_bytes;
        length
    };

    let body = signature.get(offset..)?;
    // A single version 4, binary document signature made with RSA.
    if body.len() != length || body.len() < 6 {
        return None;
    }
    if body[0] != 4 || body[1] != 0x00 || body[2] != 1 {
        return None;
    }
    let hash_algorithm = HashAlgorithm::from_id(body[3])?;

    let hashed_length = 6 + read_u16_be(body, 4)? as usize;
    let unhashed_length = read_u16_be(body, hashed_length)? as usize;
    // Skip the unhashed subpackets and the left 16 bits of the hash.
    let mpi_offset = hashed_length + 2 + unhashed_length + 2;
    let mpi_bits = read_u16_be(body, mpi_offset)? as usize;
    let mpi_bytes = mpi_bits.div_ceil(8);
    if mpi_offset + 2 + mpi_bytes != body.len() || mpi_bytes > modulus_bytes {
        return None;
    }

    Some(ParsedSignature {
        hash_algorithm,
        hashed_length,
        body_offset: offset,
        signed_at: signature_creation_time(body.get(6..hashed_length)?),
        value_offset: offset + mpi_offset + 2,
        value_length: mpi_bytes,
    })
}

/// The outcome of checking a release's signed creation time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseCheck {
    /// Signed at this time, in seconds, and not older than the installed
    /// release.
    SignedAt(u32),
    /// The checksum file is not signed by the yt-dlp release key.
    NotSigned,
    /// The downloaded release is older than the installed one.
    Downgrade,
}

/// Checks the verified signature's creation time against the installed
/// release's, so a compromised connection cannot roll the executable back
/// to an older signed release. `signed_at` is `None` when the signature
/// did not verify, or verified without a creation time; the source
/// rejects both, since `null` never passes its checks.
pub fn check_release(signed_at: Option<u32>, minimum_signed_at: u32) -> ReleaseCheck {
    match signed_at {
        None => ReleaseCheck::NotSigned,
        Some(signed_at) if signed_at < minimum_signed_at => ReleaseCheck::Downgrade,
        Some(signed_at) => ReleaseCheck::SignedAt(signed_at),
    }
}

/// The error code and message for a failed [`check_release`].
pub fn release_check_error(check: ReleaseCheck) -> Option<(&'static str, &'static str)> {
    match check {
        ReleaseCheck::SignedAt(_) => None,
        ReleaseCheck::NotSigned => Some((
            VERIFICATION_FAILED_CODE,
            "The yt-dlp checksum file is not signed by the yt-dlp release key",
        )),
        ReleaseCheck::Downgrade => Some((
            DOWNGRADE_CODE,
            "The downloaded yt-dlp release is older than the installed one",
        )),
    }
}

/// Finds a file's expected SHA-256 in a `sha256sum` style checksum file:
/// the first line of 64 hex digits, a space, a space or `*`, and the file
/// name, with an optional carriage return at the end. The hash comes back
/// lowercased, as the source compares it against the hex digest.
pub fn checksum_entry(checksums: &str, file_name: &str) -> Option<String> {
    for line in checksums.split('\n') {
        let bytes = line.as_bytes();
        if bytes.len() < 67 {
            continue;
        }
        if !bytes[..64].iter().all(|byte| byte.is_ascii_hexdigit()) {
            continue;
        }
        if bytes[64] != b' ' || !matches!(bytes[65], b' ' | b'*') {
            continue;
        }
        let name = &line[66..];
        let name = name.strip_suffix('\r').unwrap_or(name);
        // The source's `.` matches no carriage return, so one inside the
        // name (or a second at the end) keeps the line from matching.
        if name.is_empty() || name.contains('\r') {
            continue;
        }
        if name == file_name {
            return Some(line[..64].to_ascii_lowercase());
        }
    }
    None
}

/// The outcome of checking a download against its checksum entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksumCheck {
    Match,
    NoEntry,
    Mismatch,
}

/// Compares the entry from [`checksum_entry`] with the download's hex
/// digest, which the caller computes.
pub fn check_checksum(expected: Option<&str>, actual_hex: &str) -> ChecksumCheck {
    match expected {
        None => ChecksumCheck::NoEntry,
        Some(expected) if expected == actual_hex => ChecksumCheck::Match,
        Some(_) => ChecksumCheck::Mismatch,
    }
}

/// The error message for a failed [`check_checksum`]; the code is always
/// [`VERIFICATION_FAILED_CODE`].
pub fn checksum_error(check: ChecksumCheck, file_name: &str) -> Option<String> {
    match check {
        ChecksumCheck::Match => None,
        ChecksumCheck::NoEntry => Some(format!("The checksum file has no entry for {file_name}")),
        ChecksumCheck::Mismatch => Some(format!(
            "The downloaded {file_name} does not match its checksum"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// Builds a signature packet: hashed subpackets, unhashed subpackets,
    /// and an MPI of the given bit length and value bytes.
    fn signature(hashed: &[u8], unhashed: &[u8], mpi_bits: u16, value: &[u8]) -> Vec<u8> {
        let mut body = vec![4, 0x00, 1, 8];
        body.extend_from_slice(&(hashed.len() as u16).to_be_bytes());
        body.extend_from_slice(hashed);
        body.extend_from_slice(&(unhashed.len() as u16).to_be_bytes());
        body.extend_from_slice(unhashed);
        body.extend_from_slice(&[0xab, 0xcd]);
        body.extend_from_slice(&mpi_bits.to_be_bytes());
        body.extend_from_slice(value);
        let mut packet = vec![0xc2, body.len() as u8];
        packet.extend_from_slice(&body);
        packet
    }

    fn creation_subpacket(time: u32) -> Vec<u8> {
        let mut subpacket = vec![5, 2];
        subpacket.extend_from_slice(&time.to_be_bytes());
        subpacket
    }

    #[test]
    fn hash_algorithms_are_sha256_and_sha512_only() {
        assert_eq!(HashAlgorithm::from_id(8), Some(HashAlgorithm::Sha256));
        assert_eq!(HashAlgorithm::from_id(10), Some(HashAlgorithm::Sha512));
        assert_eq!(HashAlgorithm::from_id(2), None);
        assert_eq!(HashAlgorithm::Sha256.node_name(), "sha256");
        assert_eq!(HashAlgorithm::Sha512.node_name(), "sha512");
    }

    #[test]
    fn creation_time_is_read_past_other_subpackets() {
        let mut subpackets = vec![3, 16, 1, 2];
        subpackets.extend_from_slice(&creation_subpacket(1_700_000_000));
        assert_eq!(signature_creation_time(&subpackets), Some(1_700_000_000));
        assert_eq!(signature_creation_time(&[]), None);
        assert_eq!(signature_creation_time(&[3, 16, 1, 2]), None);
    }

    #[test]
    fn creation_time_masks_the_critical_bit_and_needs_length_five() {
        let mut critical = creation_subpacket(42);
        critical[1] |= 0x80;
        assert_eq!(signature_creation_time(&critical), Some(42));
        let mut wrong_length = vec![4, 2, 0, 0, 0];
        wrong_length.extend_from_slice(&creation_subpacket(7));
        assert_eq!(signature_creation_time(&wrong_length), Some(7));
    }

    #[test]
    fn subpacket_lengths_use_two_and_five_octet_forms() {
        let mut two_octet = vec![192, 0, 16];
        two_octet.resize(2 + 192, 0);
        two_octet.extend_from_slice(&creation_subpacket(9));
        assert_eq!(signature_creation_time(&two_octet), Some(9));
        let mut five_octet = vec![255, 0, 0, 0, 3, 16, 1, 2];
        five_octet.extend_from_slice(&creation_subpacket(11));
        assert_eq!(signature_creation_time(&five_octet), Some(11));
        // Truncated length forms end the search instead of throwing.
        assert_eq!(signature_creation_time(&[255, 0, 0]), None);
        assert_eq!(signature_creation_time(&[200]), None);
    }

    #[test]
    fn a_well_formed_signature_parses() {
        let packet = signature(&creation_subpacket(1_700_000_000), &[], 16, &[1, 2]);
        let parsed = parse_openpgp_signature(&packet, 512).expect("parses");
        assert_eq!(parsed.hash_algorithm, HashAlgorithm::Sha256);
        assert_eq!(parsed.hashed_length, 12);
        assert_eq!(parsed.body_offset, 2);
        assert_eq!(parsed.signed_at, Some(1_700_000_000));
        assert_eq!(&packet[parsed.value_offset..], &[1, 2]);
        assert_eq!(parsed.value_length, 2);
        assert_eq!(parsed.trailer(), [0x04, 0xff, 0, 0, 0, 12]);
        assert_eq!(parsed.value_padding(512), 510);
    }

    #[test]
    fn old_format_and_long_lengths_parse() {
        let packet = signature(&[], &[9, 9], 9, &[1, 2]);
        let mut old = vec![0x88, (packet.len() - 2) as u8];
        old.extend_from_slice(&packet[2..]);
        let parsed = parse_openpgp_signature(&old, 512).expect("old format parses");
        assert_eq!(parsed.signed_at, None);
        assert_eq!(parsed.value_length, 2);

        let mut five_octet = vec![0xc2, 255, 0, 0, 0, (packet.len() - 2) as u8];
        five_octet.extend_from_slice(&packet[2..]);
        assert!(parse_openpgp_signature(&five_octet, 512).is_some());
    }

    #[test]
    fn anything_but_a_v4_rsa_binary_signature_is_rejected() {
        let packet = signature(&[], &[], 8, &[1]);
        assert_eq!(parse_openpgp_signature(&[], 512), None);
        assert_eq!(parse_openpgp_signature(&[0x42, 0], 512), None);
        // Wrong packet tag, new and old format.
        let mut wrong_tag = packet.clone();
        wrong_tag[0] = 0xc3;
        assert_eq!(parse_openpgp_signature(&wrong_tag, 512), None);
        let mut wrong_old_tag = packet.clone();
        wrong_old_tag[0] = 0x8d;
        assert_eq!(parse_openpgp_signature(&wrong_old_tag, 512), None);
        // Indeterminate old-format length.
        let mut indeterminate = packet.clone();
        indeterminate[0] = 0x8b;
        assert_eq!(parse_openpgp_signature(&indeterminate, 512), None);
        // Partial body length.
        let mut partial = packet.clone();
        partial[1] = 224;
        assert_eq!(parse_openpgp_signature(&partial, 512), None);
        // Trailing and missing bytes.
        let mut trailing = packet.clone();
        trailing.push(0);
        assert_eq!(parse_openpgp_signature(&trailing, 512), None);
        assert_eq!(
            parse_openpgp_signature(&packet[..packet.len() - 1], 512),
            None
        );
        // Version, type, key algorithm, and hash algorithm.
        for (index, value) in [(2, 3), (3, 0x01), (4, 22), (5, 2)] {
            let mut altered = packet.clone();
            altered[index] = value;
            assert_eq!(parse_openpgp_signature(&altered, 512), None);
        }
        // A value longer than the modulus.
        assert_eq!(parse_openpgp_signature(&packet, 0), None);
    }

    #[test]
    fn release_check_rejects_unsigned_and_older() {
        assert_eq!(check_release(Some(100), 100), ReleaseCheck::SignedAt(100));
        assert_eq!(check_release(Some(101), 0), ReleaseCheck::SignedAt(101));
        assert_eq!(check_release(Some(99), 100), ReleaseCheck::Downgrade);
        assert_eq!(check_release(None, 0), ReleaseCheck::NotSigned);
        assert_eq!(release_check_error(ReleaseCheck::SignedAt(1)), None);
        assert_eq!(
            release_check_error(ReleaseCheck::Downgrade).map(|(code, _)| code),
            Some(DOWNGRADE_CODE)
        );
        assert_eq!(
            release_check_error(ReleaseCheck::NotSigned).map(|(code, _)| code),
            Some(VERIFICATION_FAILED_CODE)
        );
    }

    #[test]
    fn checksum_entry_finds_the_named_file() {
        let file = format!("{HASH}  yt-dlp\n{HASH} *yt-dlp.exe\r\n");
        assert_eq!(checksum_entry(&file, "yt-dlp").as_deref(), Some(HASH));
        assert_eq!(checksum_entry(&file, "yt-dlp.exe").as_deref(), Some(HASH));
        assert_eq!(checksum_entry(&file, "yt-dlp_linux"), None);
        // Uppercase hex comes back lowercased.
        let upper = format!("{}  yt-dlp", HASH.to_ascii_uppercase());
        assert_eq!(checksum_entry(&upper, "yt-dlp").as_deref(), Some(HASH));
        // The first matching line wins.
        let other = "f".repeat(64);
        let doubled = format!("{HASH}  yt-dlp\n{other}  yt-dlp");
        assert_eq!(checksum_entry(&doubled, "yt-dlp").as_deref(), Some(HASH));
    }

    #[test]
    fn checksum_entry_rejects_malformed_lines() {
        assert_eq!(checksum_entry(&format!("{HASH} yt-dlp"), "yt-dlp"), None);
        assert_eq!(checksum_entry(&format!("{HASH}\t yt-dlp"), "yt-dlp"), None);
        assert_eq!(
            checksum_entry(&format!("{}  yt-dlp", &HASH[..63]), "yt-dlp"),
            None
        );
        assert_eq!(
            checksum_entry(&format!("{}g  yt-dlp", &HASH[..63]), "yt-dlp"),
            None
        );
        assert_eq!(checksum_entry(&format!("{HASH}  "), ""), None);
        assert_eq!(
            checksum_entry(&format!("{HASH}  yt-dlp\r\r"), "yt-dlp"),
            None
        );
        assert_eq!(checksum_entry("", "yt-dlp"), None);
        // A name with spaces still matches whole.
        assert_eq!(
            checksum_entry(&format!("{HASH}  my file.bin"), "my file.bin").as_deref(),
            Some(HASH)
        );
    }

    #[test]
    fn checksum_check_names_each_outcome() {
        assert_eq!(check_checksum(Some(HASH), HASH), ChecksumCheck::Match);
        assert_eq!(check_checksum(Some(HASH), "0"), ChecksumCheck::Mismatch);
        assert_eq!(check_checksum(None, HASH), ChecksumCheck::NoEntry);
        assert_eq!(checksum_error(ChecksumCheck::Match, "yt-dlp"), None);
        assert_eq!(
            checksum_error(ChecksumCheck::NoEntry, "yt-dlp").as_deref(),
            Some("The checksum file has no entry for yt-dlp")
        );
        assert_eq!(
            checksum_error(ChecksumCheck::Mismatch, "yt-dlp").as_deref(),
            Some("The downloaded yt-dlp does not match its checksum")
        );
    }
}
