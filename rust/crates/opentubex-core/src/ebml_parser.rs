//! EBML element parsing, ported from
//! `src/renderer/helpers/player/EbmlParser.js` (itself adapted from
//! Shaka Player's `ebml_parser.js`).
//!
//! Caller boundary: Shaka's `BufferUtils`/`DataViewReader` and its
//! `shaka.util.Error` stay with the caller. This module parses over a
//! borrowed byte slice and reports the same failure classes as
//! [`EbmlError`]; a truncated variable-sized integer, which Shaka's
//! reader rejects as out of bounds, is [`EbmlError::Truncated`]. The
//! caller (the WebM segment index parser, behind the JS player bridge)
//! owns fetching the bytes. No JS unit test covers this module; the
//! tests below cover the branches of its source.

/// Why parsing or interpreting an element failed, mirroring the Shaka
/// error codes the original throws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EbmlError {
    /// `EBML_OVERFLOW`: a zero first vint byte, an ID wider than
    /// 7 bytes, or a uint wider than 8 bytes.
    EbmlOverflow,
    /// `JS_INTEGER_OVERFLOW`: a value that would need more than the
    /// 53 meaningful bits a JavaScript number holds exactly.
    JsIntegerOverflow,
    /// `EBML_BAD_FLOATING_POINT_SIZE`: a float that is neither
    /// 4 nor 8 bytes.
    BadFloatingPointSize,
    /// The buffer ends inside a variable-sized integer.
    Truncated,
}

/// A parser over EBML data, at a byte position.
#[derive(Debug, Clone)]
pub struct EbmlParser<'a> {
    data: &'a [u8],
    position: usize,
    /// Offset of `data` within the original buffer, for
    /// [`EbmlElement::offset`].
    base_offset: usize,
}

impl<'a> EbmlParser<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        EbmlParser {
            data,
            position: 0,
            base_offset: 0,
        }
    }

    /// True if the parser has more data, false otherwise.
    pub fn has_more_data(&self) -> bool {
        self.position < self.data.len()
    }

    /// Parses an EBML element from the current position and advances
    /// past it. An unknown (dynamic) size takes the rest of the data;
    /// a size larger than the buffer is clamped to what remains, as
    /// the original does for partial elements.
    pub fn parse_element(&mut self) -> Result<EbmlElement<'a>, EbmlError> {
        let id = self.parse_id()?;
        let vint = self.parse_vint()?;
        let size = if is_dynamic_size_value(vint) {
            self.data.len() - self.position
        } else {
            get_vint_value(vint)? as usize
        };
        let element_size = size.min(self.data.len() - self.position);
        let element = EbmlElement {
            id,
            data: &self.data[self.position..self.position + element_size],
            offset: self.base_offset + self.position,
        };
        self.position += element_size;
        Ok(element)
    }

    fn parse_id(&mut self) -> Result<u64, EbmlError> {
        let vint = self.parse_vint()?;
        if vint.len() > 7 {
            return Err(EbmlError::EbmlOverflow);
        }
        let mut id = 0u64;
        for &byte in vint {
            id = 256 * id + u64::from(byte);
        }
        Ok(id)
    }

    /// A variable-sized integer: the position of the highest set bit
    /// in the first byte gives its width (1 byte: `1xxx xxxx`,
    /// 2 bytes: `01xx xxxx xxxx xxxx`, and so on).
    fn parse_vint(&mut self) -> Result<&'a [u8], EbmlError> {
        let first_byte = *self.data.get(self.position).ok_or(EbmlError::Truncated)?;
        if first_byte == 0 {
            return Err(EbmlError::EbmlOverflow);
        }
        let num_bytes = first_byte.leading_zeros() as usize + 1;
        let end = self.position + num_bytes;
        let vint = self
            .data
            .get(self.position..end)
            .ok_or(EbmlError::Truncated)?;
        self.position = end;
        Ok(vint)
    }
}

/// One parsed EBML element: its ID and its data bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbmlElement<'a> {
    pub id: u64,
    data: &'a [u8],
    offset: usize,
}

impl<'a> EbmlElement<'a> {
    /// The element's data offset from the beginning of the buffer the
    /// outermost parser was created over.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The element's raw data bytes.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Interpret the element's data as a list of sub-elements.
    pub fn create_parser(&self) -> EbmlParser<'a> {
        EbmlParser {
            data: self.data,
            position: 0,
            base_offset: self.offset,
        }
    }

    /// Interpret the element's data as an unsigned integer.
    pub fn get_uint(&self) -> Result<u64, EbmlError> {
        if self.data.len() > 8 {
            return Err(EbmlError::EbmlOverflow);
        }
        // Ensure at most 53 meaningful bits, as the original does.
        if self.data.len() == 8 && self.data[0] & 0xe0 != 0 {
            return Err(EbmlError::JsIntegerOverflow);
        }
        let mut value = 0u64;
        for &byte in self.data {
            value = 256 * value + u64::from(byte);
        }
        Ok(value)
    }

    /// Interpret the element's data as a big-endian floating point
    /// number (32 or 64 bits; 80-bit is not supported).
    pub fn get_float(&self) -> Result<f64, EbmlError> {
        match self.data.len() {
            4 => Ok(f64::from(f32::from_be_bytes(
                self.data.try_into().expect("4 bytes"),
            ))),
            8 => Ok(f64::from_be_bytes(self.data.try_into().expect("8 bytes"))),
            _ => Err(EbmlError::BadFloatingPointSize),
        }
    }
}

/// The value of a variable-sized integer, with the width marker bits
/// of its first byte masked out.
fn get_vint_value(vint: &[u8]) -> Result<u64, EbmlError> {
    // An 8-byte vint must not have more than 53 meaningful bits: the
    // first 3 bits after its first byte must be 0.
    if vint.len() == 8 && vint[1] & 0xe0 != 0 {
        return Err(EbmlError::JsIntegerOverflow);
    }
    let mut value = 0u64;
    for (i, &item) in vint.iter().enumerate() {
        if i == 0 {
            let mask = 0x1u8 << (8 - vint.len());
            value = u64::from(item & (mask - 1));
        } else {
            value = 256 * value + u64::from(item);
        }
    }
    Ok(value)
}

const DYNAMIC_SIZES: [&[u8]; 8] = [
    &[0xff],
    &[0x7f, 0xff],
    &[0x3f, 0xff, 0xff],
    &[0x1f, 0xff, 0xff, 0xff],
    &[0x0f, 0xff, 0xff, 0xff, 0xff],
    &[0x07, 0xff, 0xff, 0xff, 0xff, 0xff],
    &[0x03, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    &[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
];

/// True if the vint is the all-ones unknown-size value for its width.
fn is_dynamic_size_value(vint: &[u8]) -> bool {
    DYNAMIC_SIZES.contains(&vint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_elements_in_order_with_offsets() {
        // ID 0xEC (void), size 2, then ID 0xBF, size 0.
        let data = [0xec, 0x82, 0x00, 0x00, 0xbf, 0x80];
        let mut parser = EbmlParser::new(&data);
        assert!(parser.has_more_data());
        let first = parser.parse_element().unwrap();
        assert_eq!(first.id, 0xec);
        assert_eq!(first.offset(), 2);
        assert_eq!(first.data(), &[0x00, 0x00]);
        let second = parser.parse_element().unwrap();
        assert_eq!(second.id, 0xbf);
        assert_eq!(second.data(), &[] as &[u8]);
        assert!(!parser.has_more_data());
    }

    #[test]
    fn multi_byte_id_and_size() {
        // ID 0x1A45DFA3 (EBML header), size 4.
        let data = [0x1a, 0x45, 0xdf, 0xa3, 0x84, 1, 2, 3, 4];
        let mut parser = EbmlParser::new(&data);
        let element = parser.parse_element().unwrap();
        assert_eq!(element.id, 0x1a45_dfa3);
        assert_eq!(element.offset(), 5);
        assert_eq!(element.data(), &[1, 2, 3, 4]);
    }

    #[test]
    fn unknown_size_takes_the_rest_and_oversize_clamps() {
        let data = [0xec, 0xff, 9, 8, 7];
        let element = EbmlParser::new(&data).parse_element().unwrap();
        assert_eq!(element.data(), &[9, 8, 7]);

        // Declared size 10, only 2 bytes remain: a partial element.
        let data = [0xec, 0x8a, 9, 8];
        let element = EbmlParser::new(&data).parse_element().unwrap();
        assert_eq!(element.data(), &[9, 8]);
    }

    #[test]
    fn sub_parser_offsets_are_relative_to_the_outer_buffer() {
        // Outer element wrapping one inner element (ID 0xEC, size 1).
        let data = [0x18, 0x53, 0x80, 0x67, 0x84, 0xec, 0x81, 0x2a, 0x00];
        let outer = EbmlParser::new(&data).parse_element().unwrap();
        let inner = outer.create_parser().parse_element().unwrap();
        assert_eq!(inner.id, 0xec);
        assert_eq!(inner.offset(), 7);
        assert_eq!(inner.get_uint().unwrap(), 0x2a);
    }

    #[test]
    fn get_uint_and_float() {
        let element = EbmlElement {
            id: 0,
            data: &[0x01, 0x00],
            offset: 0,
        };
        assert_eq!(element.get_uint().unwrap(), 256);
        let empty = EbmlElement {
            id: 0,
            data: &[],
            offset: 0,
        };
        assert_eq!(empty.get_uint().unwrap(), 0);

        let f32_element = EbmlElement {
            id: 0,
            data: &1.5f32.to_be_bytes(),
            offset: 0,
        };
        assert_eq!(f32_element.get_float().unwrap(), 1.5);
        let f64_element = EbmlElement {
            id: 0,
            data: &(-2.25f64).to_be_bytes(),
            offset: 0,
        };
        assert_eq!(f64_element.get_float().unwrap(), -2.25);
    }

    #[test]
    fn overflow_branches() {
        // Zero first byte.
        assert_eq!(
            EbmlParser::new(&[0x00]).parse_element().unwrap_err(),
            EbmlError::EbmlOverflow
        );
        // An 8-byte ID is wider than 7.
        let wide_id = [0x01, 0, 0, 0, 0, 0, 0, 0, 0x80];
        assert_eq!(
            EbmlParser::new(&wide_id).parse_element().unwrap_err(),
            EbmlError::EbmlOverflow
        );
        // An 8-byte size vint with bits above the 53-bit limit.
        let wide_size = [0xec, 0x01, 0xe0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            EbmlParser::new(&wide_size).parse_element().unwrap_err(),
            EbmlError::JsIntegerOverflow
        );
        // A uint wider than 8 bytes, and one over the 53-bit limit.
        let long = EbmlElement {
            id: 0,
            data: &[0; 9],
            offset: 0,
        };
        assert_eq!(long.get_uint().unwrap_err(), EbmlError::EbmlOverflow);
        let big = EbmlElement {
            id: 0,
            data: &[0xe0, 0, 0, 0, 0, 0, 0, 0],
            offset: 0,
        };
        assert_eq!(big.get_uint().unwrap_err(), EbmlError::JsIntegerOverflow);
        // Float sizes other than 4 and 8.
        let odd = EbmlElement {
            id: 0,
            data: &[0; 5],
            offset: 0,
        };
        assert_eq!(
            odd.get_float().unwrap_err(),
            EbmlError::BadFloatingPointSize
        );
    }

    #[test]
    fn truncated_vint_is_an_error_not_a_panic() {
        assert_eq!(
            EbmlParser::new(&[]).parse_element().unwrap_err(),
            EbmlError::Truncated
        );
        // ID claims 2 bytes, buffer has 1; size claims 2, buffer ends.
        assert_eq!(
            EbmlParser::new(&[0x40]).parse_element().unwrap_err(),
            EbmlError::Truncated
        );
        assert_eq!(
            EbmlParser::new(&[0xec, 0x40]).parse_element().unwrap_err(),
            EbmlError::Truncated
        );
    }

    #[test]
    fn dynamic_sizes_of_each_width() {
        for size in DYNAMIC_SIZES {
            assert!(is_dynamic_size_value(size));
        }
        assert!(!is_dynamic_size_value(&[0xfe]));
        assert!(!is_dynamic_size_value(&[0x7f, 0xfe]));
    }
}
