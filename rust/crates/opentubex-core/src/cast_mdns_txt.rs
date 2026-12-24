//! Pure Google Cast mDNS TXT parsing, mirroring `googleCastDevice` in
//! `_scripts/go/cast-sender/main.go` (the Electron shell's discovery
//! helper). This is the one parser: the Tauri shell's
//! `shell/src/native_media.rs` (`cast_device`) hands it the raw TXT
//! rdata instead of keeping an inline copy.
//!
//! Caller boundary: browsing `_googlecast._tcp` / `_fcast._tcp`,
//! assembling PTR/SRV/TXT records, the sender address, port and
//! 256-character id/name caps, and any cast session stay with the
//! caller. This module only turns one TXT record's rdata into the
//! device fields, or refuses it; by itself it discovers nothing and
//! makes no claim that casting works from any UI.

/// The TXT fields a usable Google Cast receiver must send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleCastTxt {
    /// TXT `id`.
    pub id: String,
    /// TXT `fn`, the friendly name shown in the device picker.
    pub name: String,
    /// TXT `md` model, when present and non-empty.
    pub model: Option<String>,
}

/// Splits TXT rdata (length-prefixed character-strings, RFC 6763)
/// into `key=value` fields in wire order. A truncated final string
/// ends the parse and keeps the fields before it; strings without
/// `=` or valid UTF-8 are skipped, as the Go helper skips them.
/// Duplicate keys are kept; lookups take the last one, matching its
/// map inserts.
pub fn parse_txt_fields(rdata: &[u8]) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut at = 0;
    while at < rdata.len() {
        let len = rdata[at] as usize;
        let Some(text) = rdata.get(at + 1..at + 1 + len) else {
            break;
        };
        if let Ok(text) = std::str::from_utf8(text) {
            if let Some((key, value)) = text.split_once('=') {
                fields.push((key.to_owned(), value.to_owned()));
            }
        }
        at += 1 + len;
    }
    fields
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .rev()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// A Google Cast receiver from its TXT rdata, with the helper's
/// rules: `id` and `fn` must be non-empty and capability bit 0 of
/// `ca` (video out) must be set, so audio-only devices are refused.
/// A missing or unparsable `ca` counts as 0, as `strconv.Atoi`'s
/// ignored error does in the helper; an overflowing one clamps
/// to the nearest `i64` bound, as `Atoi` also does, so a huge
/// positive value still reads as video-capable.
pub fn google_cast_txt(rdata: &[u8]) -> Option<GoogleCastTxt> {
    let fields = parse_txt_fields(rdata);
    let capabilities: i64 = field(&fields, "ca")
        .and_then(|value| match value.parse::<i64>() {
            Ok(parsed) => Some(parsed),
            // `Atoi` clamps on range errors and the helper
            // ignores the error, keeping the clamped value.
            Err(error) if *error.kind() == std::num::IntErrorKind::PosOverflow => Some(i64::MAX),
            Err(error) if *error.kind() == std::num::IntErrorKind::NegOverflow => Some(i64::MIN),
            Err(_) => None,
        })
        .unwrap_or(0);
    let id = field(&fields, "id").filter(|id| !id.is_empty())?;
    let name = field(&fields, "fn").filter(|name| !name.is_empty())?;
    if capabilities & 1 == 0 {
        return None;
    }
    Some(GoogleCastTxt {
        id: id.to_owned(),
        name: name.to_owned(),
        model: field(&fields, "md")
            .filter(|model| !model.is_empty())
            .map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rdata(strings: &[&[u8]]) -> Vec<u8> {
        strings
            .iter()
            .flat_map(|text| std::iter::once(text.len() as u8).chain(text.iter().copied()))
            .collect()
    }

    #[test]
    fn video_receiver_yields_id_name_and_model() {
        let txt = google_cast_txt(&rdata(&[
            b"id=abc123",
            b"fn=Living room TV",
            b"md=Chromecast",
            b"ca=5",
        ]))
        .unwrap();
        assert_eq!(txt.id, "abc123");
        assert_eq!(txt.name, "Living room TV");
        assert_eq!(txt.model.as_deref(), Some("Chromecast"));
    }

    #[test]
    fn audio_only_and_missing_fields_are_refused() {
        // ca bit 0 clear, missing, and unparsable all refuse.
        for ca in [&b"ca=4"[..], b"ca=loud", b"ca="] {
            assert!(google_cast_txt(&rdata(&[b"id=a", b"fn=Speaker", ca])).is_none());
        }
        assert!(google_cast_txt(&rdata(&[b"fn=TV", b"ca=1"])).is_none());
        assert!(google_cast_txt(&rdata(&[b"id=", b"fn=TV", b"ca=1"])).is_none());
        assert!(google_cast_txt(&rdata(&[b"id=a", b"ca=1"])).is_none());
        // Overflow clamps like `Atoi`: huge positive keeps bit 0
        // set, huge negative clamps to an even bound and refuses.
        assert!(
            google_cast_txt(&rdata(&[b"id=a", b"fn=TV", b"ca=99999999999999999999999",])).is_some()
        );
        assert!(google_cast_txt(&rdata(
            &[b"id=a", b"fn=TV", b"ca=-99999999999999999999999",]
        ))
        .is_none());
        assert!(google_cast_txt(&[]).is_none());
        assert!(google_cast_txt(&[0]).is_none());
    }

    #[test]
    fn last_duplicate_wins_and_values_may_contain_equals() {
        let txt = google_cast_txt(&rdata(&[
            b"id=old",
            b"fn=TV=room",
            b"id=new",
            b"ca=1",
            b"md=",
        ]))
        .unwrap();
        assert_eq!(txt.id, "new");
        assert_eq!(txt.name, "TV=room");
        assert_eq!(txt.model, None);
    }

    #[test]
    fn truncated_tail_keeps_prior_fields_and_junk_is_skipped() {
        let mut data = rdata(&[b"noequals", b"id=a", b"fn=TV", b"ca=1", b"\xff\xfe=x"]);
        data.extend_from_slice(&[9, b'm', b'd']); // claims 9 bytes, sends 2
        let txt = google_cast_txt(&data).unwrap();
        assert_eq!(txt.id, "a");
        assert_eq!(txt.model, None);
        assert_eq!(
            parse_txt_fields(&data),
            [
                ("id".to_owned(), "a".to_owned()),
                ("fn".to_owned(), "TV".to_owned()),
                ("ca".to_owned(), "1".to_owned()),
            ]
        );
    }
}
