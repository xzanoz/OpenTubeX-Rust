//! Protobuf request parameters, ported from
//! `src/renderer/helpers/api/protobufParams.js`: the fields YouTube's
//! request parameters use (a varint, a string, or a nested message,
//! written in the order given), as standard base64, URL-encoded. There
//! is no JavaScript unit test for this module, so the tests below cover
//! the source branches, with the expected strings worked out from the
//! wire format.
//!
//! The caller builds the field list. A JavaScript number value is
//! written with `uint32`, which truncates it; here the value already is
//! a `u32`, so a caller holding a wider or fractional number truncates
//! it the same way before handing it over.

/// One protobuf field: its number and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtoField<'a> {
    pub field: u32,
    pub value: ProtoValue<'a>,
}

/// A field value: a varint, a string, or a nested message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtoValue<'a> {
    Varint(u32),
    Text(&'a str),
    Message(&'a [ProtoField<'a>]),
}

impl<'a> ProtoField<'a> {
    pub fn varint(field: u32, value: u32) -> Self {
        Self {
            field,
            value: ProtoValue::Varint(value),
        }
    }

    pub fn text(field: u32, value: &'a str) -> Self {
        Self {
            field,
            value: ProtoValue::Text(value),
        }
    }

    pub fn message(field: u32, value: &'a [ProtoField<'a>]) -> Self {
        Self {
            field,
            value: ProtoValue::Message(value),
        }
    }
}

/// Standard base64, URL-encoded, as YouTube's clients send these
/// parameters: `encodeURIComponent(btoa(...))` over the wire bytes.
pub fn encode_proto_params(fields: &[ProtoField]) -> String {
    let mut bytes = Vec::new();
    write_fields(&mut bytes, fields);
    encode_uri_component(&base64(&bytes))
}

fn write_fields(out: &mut Vec<u8>, fields: &[ProtoField]) {
    for field in fields {
        match field.value {
            ProtoValue::Varint(value) => {
                write_varint(out, (field.field << 3) as u64);
                write_varint(out, value as u64);
            }
            ProtoValue::Text(value) => {
                write_varint(out, ((field.field << 3) | 2) as u64);
                write_varint(out, value.len() as u64);
                out.extend_from_slice(value.as_bytes());
            }
            ProtoValue::Message(nested) => {
                let mut inner = Vec::new();
                write_fields(&mut inner, nested);
                write_varint(out, ((field.field << 3) | 2) as u64);
                write_varint(out, inner.len() as u64);
                out.extend_from_slice(&inner);
            }
        }
    }
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let padded = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let triple = u32::from_be_bytes([0, padded[0], padded[1], padded[2]]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(triple >> (18 - 6 * index)) as usize & 0x3f] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// becomes `%XX` of its UTF-8 bytes. Of the base64 alphabet only `+`,
/// `/` and `=` are escaped, but the whole rule is kept so the function
/// means what its name says.
fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_field() {
        // 08 96 01, the protobuf documentation's example.
        assert_eq!(encode_proto_params(&[ProtoField::varint(1, 150)]), "CJYB");
        assert_eq!(encode_proto_params(&[ProtoField::varint(3, 6)]), "GAY%3D");
    }

    #[test]
    fn string_field() {
        // 12 07 "testing", the other documentation example.
        assert_eq!(
            encode_proto_params(&[ProtoField::text(2, "testing")]),
            "Egd0ZXN0aW5n"
        );
        // A string is written as its UTF-8 bytes: 0a 02 c3 a9.
        assert_eq!(
            encode_proto_params(&[ProtoField::text(1, "é")]),
            "CgLDqQ%3D%3D"
        );
    }

    #[test]
    fn nested_message_field() {
        // 1a 03 08 96 01; the base64 padding is URL-encoded.
        let inner = [ProtoField::varint(1, 150)];
        assert_eq!(
            encode_proto_params(&[ProtoField::message(3, &inner)]),
            "GgMIlgE%3D"
        );
    }

    #[test]
    fn fields_are_written_in_the_order_given() {
        let fields = [ProtoField::varint(3, 6), ProtoField::varint(1, 150)];
        // 18 06 08 96 01.
        assert_eq!(encode_proto_params(&fields), "GAYIlgE%3D");
    }

    #[test]
    fn no_fields_is_the_empty_string() {
        assert_eq!(encode_proto_params(&[]), "");
    }
}
