//! UTF-8/UTF-16/windows-1252 text encoding and base64, ported from
//! `src/tvos/runtime/encoding.js` (the `TextEncoder`, `TextDecoder`, `atob`
//! and `btoa` JavaScriptCore leaves to its embedder).
//!
//! JavaScript strings are UTF-16 and can hold lone surrogates, which a Rust
//! `&str` cannot, so the encoder also takes `&[u16]` code units. `atob`
//! returns the bytes of the JavaScript binary string instead of the string
//! itself. The unit tests mirror the encoding cases in
//! `tests/unit/tvos-runtime.test.mjs` plus the source's other branches.

/// The `DOMException`-like error `atob`/`btoa` throw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidCharacterError {
    pub message: &'static str,
    pub name: &'static str,
}

fn invalid_character(message: &'static str) -> InvalidCharacterError {
    InvalidCharacterError {
        message,
        name: "InvalidCharacterError",
    }
}

/// `TextEncoder`: always UTF-8.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextEncoder;

impl TextEncoder {
    pub const fn new() -> Self {
        Self
    }

    pub fn encoding(&self) -> &'static str {
        "utf-8"
    }

    /// Encodes a string, replacing lone surrogates with U+FFFD.
    pub fn encode(&self, input: &str) -> Vec<u8> {
        self.encode_utf16(&input.encode_utf16().collect::<Vec<_>>())
    }

    /// `encode` over raw UTF-16 code units, as a JavaScript string holds
    /// them: a surrogate pair is one code point, a lone surrogate is U+FFFD.
    pub fn encode_utf16(&self, input: &[u16]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(input.len() * 3);
        let mut index = 0;
        while index < input.len() {
            let mut code = u32::from(input[index]);
            if (0xd800..=0xdbff).contains(&code) && index + 1 < input.len() {
                let next = u32::from(input[index + 1]);
                if (0xdc00..=0xdfff).contains(&next) {
                    code = 0x10000 + ((code - 0xd800) << 10) + (next - 0xdc00);
                    index += 1;
                }
            }
            if (0xd800..=0xdfff).contains(&code) {
                code = 0xfffd;
            }
            if code < 0x80 {
                bytes.push(code as u8);
            } else if code < 0x800 {
                bytes.push(0xc0 | (code >> 6) as u8);
                bytes.push(0x80 | (code & 0x3f) as u8);
            } else if code < 0x10000 {
                bytes.push(0xe0 | (code >> 12) as u8);
                bytes.push(0x80 | ((code >> 6) & 0x3f) as u8);
                bytes.push(0x80 | (code & 0x3f) as u8);
            } else {
                bytes.push(0xf0 | (code >> 18) as u8);
                bytes.push(0x80 | ((code >> 12) & 0x3f) as u8);
                bytes.push(0x80 | ((code >> 6) & 0x3f) as u8);
                bytes.push(0x80 | (code & 0x3f) as u8);
            }
            index += 1;
        }
        bytes
    }

    /// `encodeInto`: writes whole characters only, and reports how many
    /// UTF-16 code units were read and how many bytes were written.
    pub fn encode_into(&self, source: &str, destination: &mut [u8]) -> EncodeIntoResult {
        self.encode_into_utf16(&source.encode_utf16().collect::<Vec<_>>(), destination)
    }

    /// `encodeInto` over raw UTF-16 code units; a surrogate pair counts as
    /// one character of two code units, a lone surrogate as one of one.
    pub fn encode_into_utf16(&self, source: &[u16], destination: &mut [u8]) -> EncodeIntoResult {
        let mut read = 0;
        let mut written = 0;
        while read < source.len() {
            let pair = (0xd800..=0xdbff).contains(&u32::from(source[read]))
                && read + 1 < source.len()
                && (0xdc00..=0xdfff).contains(&u32::from(source[read + 1]));
            let units = if pair { 2 } else { 1 };
            let bytes = self.encode_utf16(&source[read..read + units]);
            if written + bytes.len() > destination.len() {
                break;
            }
            destination[written..written + bytes.len()].copy_from_slice(&bytes);
            written += bytes.len();
            read += units;
        }
        EncodeIntoResult { read, written }
    }
}

/// What `encodeInto` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeIntoResult {
    pub read: usize,
    pub written: usize,
}

/// The encodings `TextDecoder` supports, by their canonical name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl TextEncoding {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Windows1252 => "windows-1252",
        }
    }
}

/// `TextDecoder` for the labels the JavaScript accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextDecoder {
    encoding: TextEncoding,
    fatal: bool,
    ignore_bom: bool,
}

impl Default for TextDecoder {
    fn default() -> Self {
        Self {
            encoding: TextEncoding::Utf8,
            fatal: false,
            ignore_bom: false,
        }
    }
}

impl TextDecoder {
    /// An unsupported label is the JavaScript `RangeError` message.
    pub fn new(label: &str, fatal: bool, ignore_bom: bool) -> Result<Self, String> {
        let normalized = label.trim().to_lowercase();
        let encoding = match normalized.as_str() {
            "utf-16le" | "utf-16" => TextEncoding::Utf16Le,
            "utf-16be" => TextEncoding::Utf16Be,
            "latin1" | "iso-8859-1" | "windows-1252" | "ascii" => TextEncoding::Windows1252,
            "utf-8" | "utf8" | "unicode-1-1-utf-8" => TextEncoding::Utf8,
            _ => return Err(format!("The \"{label}\" encoding is not supported")),
        };
        Ok(Self {
            encoding,
            fatal,
            ignore_bom,
        })
    }

    pub fn encoding(&self) -> &'static str {
        self.encoding.name()
    }

    pub fn fatal(&self) -> bool {
        self.fatal
    }

    pub fn ignore_bom(&self) -> bool {
        self.ignore_bom
    }

    /// Decodes bytes; `None` is the JavaScript `decode()` without input,
    /// which returns the empty string. In fatal mode invalid data is the
    /// JavaScript `TypeError` message instead of U+FFFD replacements.
    pub fn decode(&self, input: Option<&[u8]>) -> Result<String, String> {
        let Some(bytes) = input else {
            return Ok(String::new());
        };
        match self.encoding {
            TextEncoding::Utf16Le => decode_utf16(bytes, false, self.fatal, self.ignore_bom),
            TextEncoding::Utf16Be => decode_utf16(bytes, true, self.fatal, self.ignore_bom),
            TextEncoding::Windows1252 => Ok(bytes
                .iter()
                .map(|&byte| {
                    let code = if (0x80..=0x9f).contains(&byte) {
                        WINDOWS_1252[usize::from(byte - 0x80)]
                    } else {
                        u32::from(byte)
                    };
                    char::from_u32(code).expect("windows-1252 maps to a character")
                })
                .collect()),
            TextEncoding::Utf8 => decode_utf8(bytes, self.fatal, self.ignore_bom),
        }
    }
}

/// What windows-1252 maps the bytes 0x80 to 0x9f to.
const WINDOWS_1252: [u32; 32] = [
    0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039,
    0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc,
    0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
];

fn decode_utf16(
    bytes: &[u8],
    big_endian: bool,
    fatal: bool,
    ignore_bom: bool,
) -> Result<String, String> {
    let high = if big_endian { 0 } else { 1 };
    let unit_at = |index: usize| -> u32 {
        (u32::from(bytes[index + high]) << 8) | u32::from(bytes[index + 1 - high])
    };
    let mut result = String::new();
    let invalid = |result: &mut String| -> Result<(), String> {
        if fatal {
            Err("The encoded data was not valid utf-16".to_string())
        } else {
            result.push('\u{fffd}');
            Ok(())
        }
    };
    let mut index = if !ignore_bom && bytes.len() >= 2 && unit_at(0) == 0xfeff {
        2
    } else {
        0
    };
    while index + 1 < bytes.len() {
        let unit = unit_at(index);
        if (0xd800..=0xdbff).contains(&unit) {
            let next = if index + 3 < bytes.len() {
                unit_at(index + 2) as i64
            } else {
                -1
            };
            if (0xdc00..=0xdfff).contains(&next) {
                let code = 0x10000 + ((unit - 0xd800) << 10) + (next as u32 - 0xdc00);
                result.push(char::from_u32(code).expect("a surrogate pair is a character"));
                index += 2;
            } else {
                invalid(&mut result)?;
                // A lead surrogate and the odd byte after it end the input
                // as one incomplete sequence, with one replacement character.
                if index + 3 == bytes.len() {
                    index += 1;
                }
            }
        } else if (0xdc00..=0xdfff).contains(&unit) {
            invalid(&mut result)?;
        } else {
            result.push(char::from_u32(unit).expect("a BMP unit is a character"));
        }
        index += 2;
    }
    // An odd byte at the end is an incomplete code unit.
    if index < bytes.len() {
        invalid(&mut result)?;
    }
    Ok(result)
}

fn decode_utf8(bytes: &[u8], fatal: bool, ignore_bom: bool) -> Result<String, String> {
    let mut result = String::new();
    let invalid = |result: &mut String| -> Result<(), String> {
        if fatal {
            Err("The encoded data was not valid utf-8".to_string())
        } else {
            result.push('\u{fffd}');
            Ok(())
        }
    };
    let mut index = if !ignore_bom
        && bytes.first() == Some(&0xef)
        && bytes.get(1) == Some(&0xbb)
        && bytes.get(2) == Some(&0xbf)
    {
        3
    } else {
        0
    };
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < 0x80 {
            result.push(char::from(byte));
            index += 1;
            continue;
        }
        let (needed, mut code, mut lower, mut upper) = if (0xc2..=0xdf).contains(&byte) {
            (1, u32::from(byte & 0x1f), 0x80, 0xbf)
        } else if (0xe0..=0xef).contains(&byte) {
            let lower = if byte == 0xe0 { 0xa0 } else { 0x80 };
            let upper = if byte == 0xed { 0x9f } else { 0xbf };
            (2, u32::from(byte & 0xf), lower, upper)
        } else if (0xf0..=0xf4).contains(&byte) {
            let lower = if byte == 0xf0 { 0x90 } else { 0x80 };
            let upper = if byte == 0xf4 { 0x8f } else { 0xbf };
            (3, u32::from(byte & 0x7), lower, upper)
        } else {
            invalid(&mut result)?;
            index += 1;
            continue;
        };
        let mut offset = 1;
        while offset <= needed {
            match bytes.get(index + offset) {
                Some(&next) if (lower..=upper).contains(&next) => {
                    lower = 0x80;
                    upper = 0xbf;
                    code = (code << 6) | u32::from(next & 0x3f);
                    offset += 1;
                }
                _ => break,
            }
        }
        if offset <= needed {
            invalid(&mut result)?;
            index += offset;
            continue;
        }
        index += needed + 1;
        result.push(char::from_u32(code).expect("a checked sequence is a character"));
    }
    Ok(result)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `btoa`: base64 of a Latin-1 string.
pub fn btoa(data: &str) -> Result<String, InvalidCharacterError> {
    let units: Vec<u32> = data.chars().map(u32::from).collect();
    let mut result = String::new();
    for chunk in units.chunks(3) {
        let at = |offset: usize| chunk.get(offset).copied();
        if chunk.iter().any(|&code| code > 0xff) {
            return Err(invalid_character(
                "The string contains characters outside of the Latin1 range",
            ));
        }
        let triple = (chunk[0] << 16) | (at(1).unwrap_or(0) << 8) | at(2).unwrap_or(0);
        result.push(char::from(BASE64[((triple >> 18) & 63) as usize]));
        result.push(char::from(BASE64[((triple >> 12) & 63) as usize]));
        result.push(if at(1).is_some() {
            char::from(BASE64[((triple >> 6) & 63) as usize])
        } else {
            '='
        });
        result.push(if at(2).is_some() {
            char::from(BASE64[(triple & 63) as usize])
        } else {
            '='
        });
    }
    Ok(result)
}

/// `atob`: the bytes of the decoded binary string.
pub fn atob(data: &str) -> Result<Vec<u8>, InvalidCharacterError> {
    let mut string: String = data
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\x0c' | '\r' | ' '))
        .collect();
    // Padding is only valid when it completes the last group of four.
    if string.len() % 4 == 0 {
        let padding = string
            .bytes()
            .rev()
            .take_while(|&byte| byte == b'=')
            .count();
        if (1..=2).contains(&padding) {
            string.truncate(string.len() - padding);
        }
    }
    if string.len() % 4 == 1 {
        return Err(invalid_character(
            "The string to be decoded is not correctly encoded",
        ));
    }
    let mut result = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for character in string.chars() {
        let Some(value) = BASE64.iter().position(|&byte| byte == character as u8) else {
            return Err(invalid_character(
                "The string to be decoded is not correctly encoded",
            ));
        };
        // A non-ASCII character can never be in the alphabet; the cast above
        // could only match by truncation, so reject it explicitly.
        if !character.is_ascii() {
            return Err(invalid_character(
                "The string to be decoded is not correctly encoded",
            ));
        }
        buffer = (buffer << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            result.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_utf8_including_surrogate_pairs_and_invalid_bytes() {
        let text = "Ünïcödé 日本語 🎬 \0 end";
        let bytes = TextEncoder::new().encode(text);
        assert_eq!(bytes, text.as_bytes());
        assert_eq!(TextDecoder::default().decode(Some(&bytes)).unwrap(), text);
        assert_eq!(
            TextDecoder::default()
                .decode(Some(&[0xef, 0xbb, 0xbf, 0x61]))
                .unwrap(),
            "a"
        );
        assert_eq!(
            TextDecoder::default()
                .decode(Some(&[0x61, 0xff, 0xe2, 0x82]))
                .unwrap(),
            "a\u{fffd}\u{fffd}"
        );
        assert!(TextDecoder::new("utf-8", true, false)
            .unwrap()
            .decode(Some(&[0xc3]))
            .is_err());
        // A large malformed body decodes as one replacement per byte.
        let malformed = vec![0xff; 300_000];
        assert_eq!(
            TextDecoder::default().decode(Some(&malformed)).unwrap(),
            "\u{fffd}".repeat(300_000)
        );
        assert_eq!(
            TextDecoder::new("utf-16be", false, false)
                .unwrap()
                .decode(Some(&[0, 0x41, 0x30, 0x42]))
                .unwrap(),
            "Aあ"
        );
        assert_eq!(btoa("ÿab").unwrap(), "/2Fi");
        assert_eq!(atob("/2Fi").unwrap(), vec![0xff, 0x61, 0x62]);
    }

    #[test]
    fn lone_surrogates_encode_as_the_replacement_character() {
        let encoder = TextEncoder::new();
        assert_eq!(encoder.encoding(), "utf-8");
        assert_eq!(
            encoder.encode_utf16(&[0xd800, 0x61]),
            "\u{fffd}a".as_bytes()
        );
        assert_eq!(encoder.encode_utf16(&[0xdc00]), "\u{fffd}".as_bytes());
        assert_eq!(encoder.encode_utf16(&[0xd83c, 0xdfac]), "🎬".as_bytes());
        let mut destination = [0u8; 5];
        assert_eq!(
            encoder.encode_into("a🎬b", &mut destination),
            EncodeIntoResult {
                read: 3,
                written: 5
            }
        );
        let mut destination = [0u8; 4];
        assert_eq!(
            encoder.encode_into_utf16(&[0xd800, 0x61], &mut destination),
            EncodeIntoResult {
                read: 2,
                written: 4
            }
        );
    }

    #[test]
    fn decoder_labels_and_bom_handling() {
        assert_eq!(
            TextDecoder::new(" UTF-16 ", false, false)
                .unwrap()
                .encoding(),
            "utf-16le"
        );
        assert_eq!(
            TextDecoder::new("latin1", false, false).unwrap().encoding(),
            "windows-1252"
        );
        assert_eq!(
            TextDecoder::new("unicode-1-1-utf-8", true, true)
                .unwrap()
                .encoding(),
            "utf-8"
        );
        assert_eq!(
            TextDecoder::new("shift_jis", false, false).unwrap_err(),
            "The \"shift_jis\" encoding is not supported"
        );
        let decoder = TextDecoder::new("utf-8", false, true).unwrap();
        assert!(decoder.ignore_bom());
        assert_eq!(
            decoder.decode(Some(&[0xef, 0xbb, 0xbf, 0x61])).unwrap(),
            "\u{feff}a"
        );
        assert_eq!(decoder.decode(None).unwrap(), "");
        // windows-1252 maps 0x80..0x9f through its table, the rest as Latin-1.
        let decoder = TextDecoder::new("windows-1252", false, false).unwrap();
        assert_eq!(decoder.decode(Some(&[0x80, 0x93, 0xe9])).unwrap(), "€“é");
    }

    #[test]
    fn utf16_incomplete_sequences() {
        let le = TextDecoder::new("utf-16le", false, false).unwrap();
        assert_eq!(le.decode(Some(&[0xff, 0xfe, 0x41, 0x00])).unwrap(), "A");
        assert_eq!(le.decode(Some(&[0x41])).unwrap(), "\u{fffd}");
        // A lead surrogate plus one odd byte is one replacement, not two.
        assert_eq!(le.decode(Some(&[0x00, 0xd8, 0x41])).unwrap(), "\u{fffd}");
        assert_eq!(le.decode(Some(&[0x00, 0xdc])).unwrap(), "\u{fffd}");
        assert!(TextDecoder::new("utf-16le", true, false)
            .unwrap()
            .decode(Some(&[0x41]))
            .is_err());
    }

    #[test]
    fn base64_padding_whitespace_and_errors() {
        assert_eq!(btoa("").unwrap(), "");
        assert_eq!(btoa("a").unwrap(), "YQ==");
        assert_eq!(btoa("ab").unwrap(), "YWI=");
        assert_eq!(atob(" Y Q ==\n").unwrap(), b"a");
        assert_eq!(atob("YWI").unwrap(), b"ab");
        assert_eq!(atob("").unwrap(), Vec::<u8>::new());
        assert_eq!(btoa("Ā").unwrap_err().name, "InvalidCharacterError");
        assert!(atob("Y").is_err());
        assert!(atob("YQ===").is_err());
        assert!(atob("Y*==").is_err());
    }
}
