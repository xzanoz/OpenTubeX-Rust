//! SQLite database file reader, ported from
//! `src/renderer/helpers/sqlite-file-reader.js`.
//!
//! Caller boundary: the caller owns reading the file bytes and
//! mapping row values into its import format. This module walks the
//! table b-trees and skips indexes, so it supports neither WITHOUT
//! ROWID tables nor changes still in a write-ahead log, exactly like
//! the JavaScript. Integers keep their exact 64-bit value here,
//! where JavaScript numbers lose precision past 2^53.
//! <https://www.sqlite.org/fileformat2.html>

use std::collections::{HashMap, HashSet};

const MAGIC: &[u8] = b"SQLite format 3\0";
const TABLE_INTERIOR: u8 = 0x05;
const TABLE_LEAF: u8 = 0x0D;
/// The value sizes of the serial types below 10.
const FIXED_SIZES: [usize; 10] = [0, 1, 2, 3, 4, 6, 8, 8, 0, 0];

/// One record value.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

/// A column default literal: text or a number, after affinity.
#[derive(Debug, Clone, PartialEq)]
pub enum DefaultValue {
    Text(String),
    Number(f64),
}

impl From<DefaultValue> for SqlValue {
    fn from(value: DefaultValue) -> Self {
        match value {
            DefaultValue::Text(text) => SqlValue::Text(text),
            DefaultValue::Number(number) => SqlValue::Real(number),
        }
    }
}

/// One table column, in record order.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    /// An INTEGER PRIMARY KEY column stores the row ID instead of a value.
    pub row_id: bool,
    pub default_value: Option<DefaultValue>,
    /// Records leave out virtual generated columns.
    pub virtual_column: bool,
}

#[must_use]
pub fn is_sqlite_database(bytes: &[u8]) -> bool {
    bytes.len() >= 100 && &bytes[..16] == MAGIC
}

/// Replaces quoted strings and identifiers with spaces of the same
/// length, so keywords inside them are not found.
fn blank_quoted_text(definition: &str) -> String {
    let chars: Vec<char> = definition.chars().collect();
    let mut out: Vec<char> = chars.clone();
    let mut index = 0;
    while index < chars.len() {
        let close = match chars[index] {
            '\'' | '"' | '`' => Some(chars[index]),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close) = close {
            let start = index;
            index += 1;
            while index < chars.len() {
                if chars[index] == close {
                    // A doubled quote inside is an escaped quote,
                    // except in bracket quoting.
                    if close != ']' && chars.get(index + 1) == Some(&close) {
                        index += 2;
                        continue;
                    }
                    index += 1;
                    break;
                }
                index += 1;
            }
            for slot in &mut out[start..index.min(chars.len())] {
                *slot = ' ';
            }
        } else {
            index += 1;
        }
    }
    out.into_iter().collect()
}

/// Whether `word` occurs in `text` (already lowercased) at a word
/// boundary, returning the byte index of the first occurrence.
fn find_word(text: &str, word: &str) -> Option<usize> {
    text.match_indices(word).find_map(|(index, _)| {
        let before_ok = index == 0
            || !text[..index]
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let after = &text[index + word.len()..];
        let after_ok = after
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        (before_ok && after_ok).then_some(index)
    })
}

/// Whether a column definition makes a virtual generated column,
/// ignoring quoted text such as `DEFAULT 'saved as (copy)'`.
fn is_virtual_generated(definition: &str) -> bool {
    let unquoted = blank_quoted_text(definition).to_lowercase();
    // (?:^|\s)(?:generated\s+always\s+)?as\s*\(
    let has_as = unquoted.match_indices("as").any(|(index, _)| {
        let before_ok = index == 0
            || unquoted[..index]
                .chars()
                .last()
                .is_some_and(char::is_whitespace);
        before_ok && unquoted[index + 2..].trim_start().starts_with('(')
    });
    if !has_as {
        return false;
    }
    // !/\)\s*stored\b/
    !unquoted.match_indices(')').any(|(index, _)| {
        let rest = unquoted[index + 1..].trim_start();
        rest.starts_with("stored")
            && rest[6..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
    })
}

/// The text that rows written before ALTER TABLE added a TEXT column
/// read for its numeric default: reals as written without a unary
/// plus, such as `1e20` or `7.0`, and integers without leading zeros.
fn numeric_literal_text(literal: &str) -> String {
    let unsigned = literal.strip_prefix('+').unwrap_or(literal);
    if literal.contains(['.', 'e', 'E']) {
        unsigned.to_string()
    } else {
        unsigned
            .parse::<i128>()
            .map_or_else(|_| unsigned.to_string(), |value| value.to_string())
    }
}

fn is_decimal_text(text: &str) -> bool {
    let trimmed = text.trim_matches([' ', '\t', '\n', '\r', '\x0c', '\x0b']);
    if trimmed.is_empty() {
        return false;
    }
    let body = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(index) => (&body[..index], Some(&body[index + 1..])),
        None => (body, None),
    };
    let mantissa_ok = {
        let mut parts = mantissa.splitn(2, '.');
        let whole = parts.next().unwrap_or("");
        match parts.next() {
            None => !whole.is_empty() && whole.chars().all(|c| c.is_ascii_digit()),
            Some(fraction) => {
                (whole.chars().all(|c| c.is_ascii_digit())
                    && fraction.chars().all(|c| c.is_ascii_digit()))
                    && (!whole.is_empty() || !fraction.is_empty())
            }
        }
    };
    let exponent_ok = exponent.is_none_or(|exponent| {
        let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
    });
    mantissa_ok && exponent_ok
}

const COLUMN_CONSTRAINTS: [&str; 10] = [
    "constraint",
    "primary",
    "not",
    "null",
    "unique",
    "check",
    "default",
    "collate",
    "references",
    "generated",
];

fn starts_with_constraint(definition: &str) -> bool {
    let lower = definition.trim_start().to_lowercase();
    COLUMN_CONSTRAINTS.iter().chain(&["as"]).any(|keyword| {
        lower.starts_with(keyword)
            && lower[keyword.len()..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
    })
}

/// Converts a default to the column's type affinity, as SQLite does
/// when it stores the value.
/// <https://www.sqlite.org/datatype3.html#type_affinity>
fn apply_affinity(value: DefaultValue, definition: &str, text: &str) -> DefaultValue {
    // A column without a declared type starts with its first
    // constraint and has BLOB affinity.
    let declared = if starts_with_constraint(definition) {
        String::new()
    } else {
        let lower = definition.to_lowercase();
        let end = COLUMN_CONSTRAINTS
            .iter()
            .chain(&["as"])
            .filter_map(|keyword| {
                lower.match_indices(keyword).find_map(|(index, _)| {
                    let before_ok = index > 0
                        && lower[..index]
                            .chars()
                            .last()
                            .is_some_and(char::is_whitespace);
                    let after_ok = lower[index + keyword.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
                    (before_ok && after_ok).then_some(index)
                })
            })
            .min()
            .unwrap_or(definition.len());
        definition[..end].to_uppercase()
    };
    let numeric_affinity = declared.contains("INT")
        || (!declared.is_empty()
            && !["CHAR", "CLOB", "TEXT", "BLOB"]
                .iter()
                .any(|part| declared.contains(part)));
    if numeric_affinity {
        // INTEGER, REAL and NUMERIC affinity store decimal text as
        // a number, but keep `0x10`.
        return match value {
            DefaultValue::Text(text_value) if is_decimal_text(&text_value) => {
                DefaultValue::Number(text_value.trim().parse().unwrap_or(f64::NAN))
            }
            other => other,
        };
    }
    if ["CHAR", "CLOB", "TEXT"]
        .iter()
        .any(|part| declared.contains(part))
    {
        return match value {
            DefaultValue::Text(_) => value,
            DefaultValue::Number(_) => DefaultValue::Text(text.to_string()),
        };
    }
    value
}

/// The literal value of a column definition's DEFAULT clause, which
/// rows written before ALTER TABLE added the column read as. ALTER
/// TABLE accepts only constant defaults; other expressions read as
/// none.
fn parse_default_value(definition: &str) -> Option<DefaultValue> {
    // The DEFAULT keyword outside quoted text.
    let blanked = blank_quoted_text(definition).to_lowercase();
    let start = find_word(&blanked, "default")?;
    let rest = &definition[start..];
    let after_keyword = rest[7..].trim_start();
    if after_keyword.len() == rest[7..].len() {
        return None; // \bdefault\s requires whitespace
    }
    let mut literal_text = after_keyword;
    if let Some(stripped) = literal_text.strip_prefix('(') {
        literal_text = stripped.trim_start();
    }
    let (literal, consumed) = if let Some(quoted) = literal_text.strip_prefix('\'') {
        let mut end = 0;
        let bytes = quoted.as_bytes();
        loop {
            match bytes.get(end) {
                None => return None,
                Some(b'\'') if bytes.get(end + 1) == Some(&b'\'') => end += 2,
                Some(b'\'') => break,
                Some(_) => end += 1,
            }
        }
        (&literal_text[..end + 2], end + 2)
    } else {
        let end = literal_text
            .find(|c: char| c.is_whitespace() || c == ')')
            .unwrap_or(literal_text.len());
        let token = &literal_text[..end];
        let numeric = {
            let body = token.strip_prefix(['+', '-']).unwrap_or(token);
            !body.is_empty()
                && body
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit() || c == '.')
                && is_decimal_text(token)
        };
        if !numeric && !token.eq_ignore_ascii_case("true") && !token.eq_ignore_ascii_case("false") {
            return None;
        }
        (token, end)
    };
    // The literal must end at a closing parenthesis, whitespace or
    // the end of the definition.
    match literal_text[consumed..].chars().next() {
        None => {}
        Some(c) if c.is_whitespace() || c == ')' => {}
        Some(_) => return None,
    }
    if let Some(quoted) = literal.strip_prefix('\'') {
        let value = quoted[..quoted.len() - 1].replace("''", "'");
        let text = value.clone();
        Some(apply_affinity(DefaultValue::Text(value), definition, &text))
    } else if literal.eq_ignore_ascii_case("true") {
        Some(apply_affinity(DefaultValue::Number(1.0), definition, "1"))
    } else if literal.eq_ignore_ascii_case("false") {
        Some(apply_affinity(DefaultValue::Number(0.0), definition, "0"))
    } else {
        Some(apply_affinity(
            DefaultValue::Number(literal.parse().ok()?),
            definition,
            &numeric_literal_text(literal),
        ))
    }
}

/// Splits a CREATE TABLE body into column definitions, keeping
/// quoted text and dropping comments, as SQLite keeps the statement
/// as written.
fn split_definitions(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let mut definitions = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    let mut comment: Option<&str> = None;
    let mut position = 0;
    while position < chars.len() {
        let ch = chars[position];
        if let Some(kind) = comment {
            if (kind == "--" && ch == '\n')
                || (kind == "/*" && ch == '*' && chars.get(position + 1) == Some(&'/'))
            {
                if kind == "/*" {
                    position += 1;
                }
                comment = None;
            }
            position += 1;
            continue;
        }
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            }
        } else if ch == '-' && chars.get(position + 1) == Some(&'-') {
            comment = Some("--");
            position += 1;
            current.push(' ');
            position += 1;
            continue;
        } else if ch == '/' && chars.get(position + 1) == Some(&'*') {
            comment = Some("/*");
            position += 1;
            current.push(' ');
            position += 1;
            continue;
        } else if matches!(ch, '"' | '`' | '\'') {
            quote = Some(ch);
        } else if ch == '[' {
            quote = Some(']');
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            definitions.push(current.trim().to_string());
            current = String::new();
            position += 1;
            continue;
        }
        current.push(ch);
        position += 1;
    }
    definitions.push(current.trim().to_string());
    definitions
}

/// Parses one definition's name: quoted (with doubled-quote escapes)
/// or a bare word. Returns the name, whether it was bare, and the
/// rest of the definition.
fn parse_definition_name(definition: &str) -> Option<(String, bool, &str)> {
    let first = definition.chars().next()?;
    if matches!(first, '"' | '`' | '\'') {
        let mut name = String::new();
        let mut chars = definition[1..].char_indices();
        while let Some((index, ch)) = chars.next() {
            if ch == first {
                if definition[1 + index + 1..].starts_with(first) {
                    name.push(first);
                    chars.next();
                    continue;
                }
                let rest = definition[1 + index + 1..].trim_start();
                return Some((name, false, rest));
            }
            name.push(ch);
        }
        None
    } else if first == '[' {
        let end = definition.find(']')?;
        Some((
            definition[1..end].to_string(),
            false,
            definition[end + 1..].trim_start(),
        ))
    } else {
        let end = definition
            .find(char::is_whitespace)
            .unwrap_or(definition.len());
        if end == 0 {
            return None;
        }
        Some((
            definition[..end].to_string(),
            true,
            definition[end..].trim_start(),
        ))
    }
}

/// The names of a table's columns, in the order of its records'
/// values, from the table's CREATE TABLE statement.
#[must_use]
pub fn parse_column_names(sql: &str) -> Vec<Column> {
    let (Some(open), Some(close)) = (sql.find('('), sql.rfind(')')) else {
        return Vec::new();
    };
    if close <= open {
        return Vec::new();
    }
    let definitions = split_definitions(&sql[open + 1..close]);
    let mut columns: Vec<(Column, bool)> = Vec::new();
    let mut index = 0;
    while index < definitions.len() {
        let Some((name, bare, rest)) = parse_definition_name(&definitions[index]) else {
            index += 1;
            continue;
        };
        // Table constraints follow the columns.
        if bare
            && ["constraint", "primary", "unique", "check", "foreign"]
                .iter()
                .any(|keyword| name.eq_ignore_ascii_case(keyword))
        {
            break;
        }
        let integer = rest.len() >= 7
            && rest[..7].eq_ignore_ascii_case("integer")
            && rest[7..].chars().next().is_none_or(char::is_whitespace);
        let lower_rest = blank_quoted_text(rest).to_lowercase();
        let row_id = integer
            && find_word(&lower_rest, "primary").is_some_and(|at| {
                let after = lower_rest[at + 7..].trim_start();
                after.starts_with("key") && !after[3..].trim_start().starts_with("desc")
            });
        columns.push((
            Column {
                name,
                row_id,
                default_value: parse_default_value(rest),
                virtual_column: is_virtual_generated(rest),
            },
            integer,
        ));
        index += 1;
    }
    // So does an INTEGER column that a table constraint makes the
    // only primary key column.
    for constraint in &definitions[index.min(definitions.len())..] {
        let lower = constraint.to_lowercase();
        let Some(primary) = find_word(&lower, "primary") else {
            continue;
        };
        // Only a leading [CONSTRAINT name] PRIMARY KEY (...) counts.
        let before = lower[..primary].trim();
        if !before.is_empty()
            && (!before.starts_with("constraint") || before.split_whitespace().count() != 2)
        {
            continue;
        }
        let after = lower[primary + 7..].trim_start();
        let Some(after_key) = after.strip_prefix("key") else {
            continue;
        };
        let Some(paren) = after_key.trim_start().strip_prefix('(') else {
            continue;
        };
        let Some(end) = paren.find([',', ')']) else {
            continue;
        };
        if paren.as_bytes()[end] != b')' {
            continue;
        }
        let mut key = paren[..end].trim().to_string();
        for suffix in [" asc", " desc"] {
            if key.ends_with(suffix) {
                key.truncate(key.len() - suffix.len());
                key = key.trim_end().to_string();
            }
        }
        let key = key.trim_matches(['"', '`', '[', ']']);
        if let Some((column, integer)) = columns
            .iter_mut()
            .find(|(column, _)| column.name.eq_ignore_ascii_case(key))
        {
            if *integer {
                column.row_id = true;
            }
        }
    }
    columns.into_iter().map(|(column, _)| column).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqliteError {
    NotSqlite,
    Damaged,
}

struct Reader<'a> {
    bytes: &'a [u8],
    page_size: usize,
    usable_size: usize,
    page_count: usize,
    encoding: u32,
}

impl Reader<'_> {
    fn u16_at(&self, offset: usize) -> Result<u16, SqliteError> {
        self.bytes
            .get(offset..offset + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
            .ok_or(SqliteError::Damaged)
    }

    fn u32_at(&self, offset: usize) -> Result<u32, SqliteError> {
        self.bytes
            .get(offset..offset + 4)
            .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            .ok_or(SqliteError::Damaged)
    }

    fn page_offset(&self, page: u32) -> Result<usize, SqliteError> {
        if page < 1 || page as usize > self.page_count {
            return Err(SqliteError::Damaged);
        }
        Ok((page as usize - 1) * self.page_size)
    }

    fn read_varint(&self, source: &[u8], offset: usize) -> Result<(i64, usize), SqliteError> {
        let mut value: i64 = 0;
        for i in 0..9 {
            let byte = *source.get(offset + i).ok_or(SqliteError::Damaged)?;
            if i == 8 {
                return Ok((value * 256 + i64::from(byte), offset + 9));
            }
            value = value * 128 + i64::from(byte & 0x7F);
            if byte < 0x80 {
                return Ok((value, offset + i + 1));
            }
        }
        Err(SqliteError::Damaged)
    }

    /// A cell's payload, joined with the overflow pages it continues on.
    fn read_payload(&self, offset: usize, size: usize) -> Result<Vec<u8>, SqliteError> {
        let max_local = self.usable_size - 35;
        if size <= max_local {
            return self
                .bytes
                .get(offset..offset + size)
                .map(<[u8]>::to_vec)
                .ok_or(SqliteError::Damaged);
        }
        let min_local = (self.usable_size - 12) * 32 / 255 - 23;
        let surplus = min_local + (size - min_local) % (self.usable_size - 4);
        let local = if surplus <= max_local {
            surplus
        } else {
            min_local
        };
        let mut payload = vec![0u8; size];
        let first = self
            .bytes
            .get(offset..offset + local)
            .ok_or(SqliteError::Damaged)?;
        payload[..local].copy_from_slice(first);
        let mut written = local;
        let mut page = self.u32_at(offset + local)?;
        let mut seen = HashSet::new();
        while written < size {
            if !seen.insert(page) {
                return Err(SqliteError::Damaged);
            }
            let start = self.page_offset(page)?;
            let chunk_len = (self.usable_size - 4).min(size - written);
            let chunk = self
                .bytes
                .get(start + 4..start + 4 + chunk_len)
                .ok_or(SqliteError::Damaged)?;
            payload[written..written + chunk_len].copy_from_slice(chunk);
            written += chunk_len;
            page = self.u32_at(start)?;
        }
        Ok(payload)
    }

    fn decode_text(&self, bytes: &[u8]) -> String {
        match self.encoding {
            2 | 3 => {
                let units: Vec<u16> = bytes
                    .chunks(2)
                    .filter(|pair| pair.len() == 2)
                    .map(|pair| {
                        if self.encoding == 2 {
                            u16::from_le_bytes([pair[0], pair[1]])
                        } else {
                            u16::from_be_bytes([pair[0], pair[1]])
                        }
                    })
                    .collect();
                String::from_utf16_lossy(&units)
            }
            _ => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    fn decode_record(&self, record: &[u8]) -> Result<Vec<SqlValue>, SqliteError> {
        let mut values = Vec::new();
        let (header_size, mut header_offset) = self.read_varint(record, 0)?;
        let header_size = usize::try_from(header_size).map_err(|_| SqliteError::Damaged)?;
        let mut offset = header_size;
        while header_offset < header_size {
            let (serial_type, next) = self.read_varint(record, header_offset)?;
            header_offset = next;
            let size = if serial_type < 10 {
                FIXED_SIZES[usize::try_from(serial_type).map_err(|_| SqliteError::Damaged)?]
            } else if serial_type >= 12 {
                usize::try_from((serial_type - 12) / 2).map_err(|_| SqliteError::Damaged)?
            } else {
                0
            };
            let raw = record
                .get(offset..offset + size)
                .ok_or(SqliteError::Damaged)?;
            let int = |bytes: &[u8]| -> i64 {
                let mut value: i64 = if bytes.first().is_some_and(|byte| byte & 0x80 != 0) {
                    -1
                } else {
                    0
                };
                for byte in bytes {
                    value = (value << 8) | i64::from(*byte);
                }
                value
            };
            values.push(match serial_type {
                0 => SqlValue::Null,
                1..=6 => SqlValue::Integer(int(raw)),
                7 => SqlValue::Real(f64::from_be_bytes(
                    raw.try_into().map_err(|_| SqliteError::Damaged)?,
                )),
                8 => SqlValue::Integer(0),
                9 => SqlValue::Integer(1),
                10 | 11 => return Err(SqliteError::Damaged),
                _ if serial_type % 2 == 0 => SqlValue::Blob(raw.to_vec()),
                _ => SqlValue::Text(self.decode_text(raw)),
            });
            offset += size;
        }
        Ok(values)
    }

    /// Every row of a table b-tree in row ID order.
    fn read_table_tree(&self, root_page: u32) -> Result<Vec<(i64, Vec<SqlValue>)>, SqliteError> {
        let mut rows = Vec::new();
        let mut stack = vec![root_page];
        let mut seen = HashSet::new();
        while let Some(page) = stack.pop() {
            if !seen.insert(page) {
                return Err(SqliteError::Damaged);
            }
            let start = self.page_offset(page)?;
            let header = start + if page == 1 { 100 } else { 0 };
            let page_type = *self.bytes.get(header).ok_or(SqliteError::Damaged)?;
            let cell_count = usize::from(self.u16_at(header + 3)?);
            if page_type == TABLE_INTERIOR {
                let mut children = Vec::new();
                for i in 0..cell_count {
                    let cell = start + usize::from(self.u16_at(header + 12 + 2 * i)?);
                    children.push(self.u32_at(cell)?);
                }
                children.push(self.u32_at(header + 8)?);
                // Last in, first out: the leftmost child, which has
                // the lowest row IDs, comes next.
                stack.extend(children.into_iter().rev());
            } else if page_type == TABLE_LEAF {
                for i in 0..cell_count {
                    let cell = start + usize::from(self.u16_at(header + 8 + 2 * i)?);
                    let (payload_size, row_id_offset) = self.read_varint(self.bytes, cell)?;
                    let (row_id, payload_offset) = self.read_varint(self.bytes, row_id_offset)?;
                    let payload = self.read_payload(
                        payload_offset,
                        usize::try_from(payload_size).map_err(|_| SqliteError::Damaged)?,
                    )?;
                    rows.push((row_id, self.decode_record(&payload)?));
                }
            } else {
                return Err(SqliteError::Damaged);
            }
        }
        Ok(rows)
    }
}

/// An opened database: its tables by lowercase name.
pub struct SqliteDatabase<'a> {
    reader: Reader<'a>,
    tables: HashMap<String, (u32, Vec<Column>)>,
}

/// Opens a database file, reading its schema table.
///
/// # Errors
/// [`SqliteError::NotSqlite`] when the header does not match,
/// [`SqliteError::Damaged`] when the schema b-tree is unreadable.
pub fn open_sqlite_database(bytes: &[u8]) -> Result<SqliteDatabase<'_>, SqliteError> {
    if !is_sqlite_database(bytes) {
        return Err(SqliteError::NotSqlite);
    }
    let page_size_field = u16::from_be_bytes([bytes[16], bytes[17]]);
    let page_size = if page_size_field == 1 {
        65536
    } else {
        usize::from(page_size_field)
    };
    let reader = Reader {
        bytes,
        page_size,
        usable_size: page_size - usize::from(bytes[20]),
        page_count: bytes.len() / page_size,
        encoding: u32::from_be_bytes([bytes[56], bytes[57], bytes[58], bytes[59]]),
    };
    let mut tables = HashMap::new();
    for (_, values) in reader.read_table_tree(1)? {
        if let [SqlValue::Text(kind), SqlValue::Text(name), _, SqlValue::Integer(root_page), SqlValue::Text(sql), ..] =
            values.as_slice()
        {
            if kind == "table" && *root_page > 0 {
                if let Ok(root_page) = u32::try_from(*root_page) {
                    tables.insert(name.to_lowercase(), (root_page, parse_column_names(sql)));
                }
            }
        }
    }
    Ok(SqliteDatabase { reader, tables })
}

impl SqliteDatabase<'_> {
    #[must_use]
    pub fn has_table(&self, name: &str) -> bool {
        self.tables.contains_key(&name.to_lowercase())
    }

    /// The rows of a table in row ID order, as name/value pairs.
    /// Columns added after a row was written read as their literal
    /// default or null, and virtual generated columns as null. An
    /// unknown table has no rows.
    ///
    /// # Errors
    /// [`SqliteError::Damaged`] when the table b-tree is unreadable.
    pub fn rows(&self, name: &str) -> Result<Vec<Vec<(String, SqlValue)>>, SqliteError> {
        let Some((root_page, columns)) = self.tables.get(&name.to_lowercase()) else {
            return Ok(Vec::new());
        };
        Ok(self
            .reader
            .read_table_tree(*root_page)?
            .into_iter()
            .map(|(row_id, values)| {
                let mut index = 0;
                columns
                    .iter()
                    .map(|column| {
                        if column.virtual_column {
                            return (column.name.clone(), SqlValue::Null);
                        }
                        let value = values
                            .get(index)
                            .cloned()
                            .or_else(|| column.default_value.clone().map(SqlValue::from))
                            .unwrap_or(SqlValue::Null);
                        index += 1;
                        let value = if column.row_id {
                            SqlValue::Integer(row_id)
                        } else {
                            value
                        };
                        (column.name.clone(), value)
                    })
                    .collect()
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names_and_defaults() {
        let columns = parse_column_names(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT DEFAULT 'it''s', \
             score REAL DEFAULT 1.50, count INTEGER DEFAULT '42', \
             ratio TEXT DEFAULT 7.0, flag BOOLEAN DEFAULT true, \
             doubled AS (id * 2), stored_col INTEGER GENERATED ALWAYS AS (id + 1) STORED, \
             PRIMARY KEY (id))",
        );
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "id",
                "name",
                "score",
                "count",
                "ratio",
                "flag",
                "doubled",
                "stored_col"
            ]
        );
        assert!(columns[0].row_id);
        assert_eq!(
            columns[1].default_value,
            Some(DefaultValue::Text("it's".to_string()))
        );
        assert_eq!(columns[2].default_value, Some(DefaultValue::Number(1.5)));
        assert_eq!(columns[3].default_value, Some(DefaultValue::Number(42.0)));
        assert_eq!(
            columns[4].default_value,
            Some(DefaultValue::Text("7.0".to_string()))
        );
        assert_eq!(columns[5].default_value, Some(DefaultValue::Number(1.0)));
        assert!(columns[6].virtual_column);
        assert!(!columns[7].virtual_column);
    }

    #[test]
    fn quoted_names_comments_and_table_key() {
        let columns = parse_column_names(
            "CREATE TABLE \"odd name\" ([a,b] INTEGER, `tick` TEXT /* note, with comma */, \
             'single' TEXT, -- trailing\n other INTEGER, CONSTRAINT pk PRIMARY KEY (other))",
        );
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(names, ["a,b", "tick", "single", "other"]);
        assert!(columns[3].row_id);
    }

    fn varint(mut value: u64) -> Vec<u8> {
        let mut bytes = vec![(value & 0x7F) as u8];
        value >>= 7;
        while value > 0 {
            bytes.push(((value & 0x7F) as u8) | 0x80);
            value >>= 7;
        }
        bytes.reverse();
        bytes
    }

    fn record(values: &[SqlValue]) -> Vec<u8> {
        let mut header = Vec::new();
        let mut body = Vec::new();
        for value in values {
            match value {
                SqlValue::Null => header.extend(varint(0)),
                SqlValue::Integer(number) => {
                    header.extend(varint(4));
                    body.extend((*number as i32).to_be_bytes());
                }
                SqlValue::Text(text) => {
                    header.extend(varint(13 + 2 * text.len() as u64));
                    body.extend(text.as_bytes());
                }
                _ => unreachable!(),
            }
        }
        let mut out = varint((header.len() + 1) as u64);
        out.extend(header);
        out.extend(body);
        out
    }

    fn leaf_page(page_size: usize, header_offset: usize, cells: &[(i64, Vec<u8>)]) -> Vec<u8> {
        let mut page = vec![0u8; page_size];
        page[header_offset] = TABLE_LEAF;
        page[header_offset + 3..header_offset + 5]
            .copy_from_slice(&(cells.len() as u16).to_be_bytes());
        let mut content = page_size;
        for (index, (row_id, payload)) in cells.iter().enumerate() {
            let mut cell = varint(payload.len() as u64);
            cell.extend(varint(*row_id as u64));
            cell.extend(payload);
            content -= cell.len();
            page[content..content + cell.len()].copy_from_slice(&cell);
            let pointer = header_offset + 8 + 2 * index;
            page[pointer..pointer + 2].copy_from_slice(&(content as u16).to_be_bytes());
        }
        page[header_offset + 5..header_offset + 7].copy_from_slice(&(content as u16).to_be_bytes());
        page
    }

    #[test]
    fn reads_rows() {
        let page_size = 512;
        let sql =
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, note TEXT DEFAULT 'later')";
        let schema = record(&[
            SqlValue::Text("table".to_string()),
            SqlValue::Text("items".to_string()),
            SqlValue::Text("items".to_string()),
            SqlValue::Integer(2),
            SqlValue::Text(sql.to_string()),
        ]);
        let mut page1 = leaf_page(page_size, 100, &[(1, schema)]);
        page1[..16].copy_from_slice(MAGIC);
        page1[16..18].copy_from_slice(&(page_size as u16).to_be_bytes());
        page1[56..60].copy_from_slice(&1u32.to_be_bytes());
        // Second row predates the `note` column: only two values.
        let page2 = leaf_page(
            page_size,
            0,
            &[
                (
                    1,
                    record(&[
                        SqlValue::Null,
                        SqlValue::Text("one".to_string()),
                        SqlValue::Text("n".to_string()),
                    ]),
                ),
                (
                    2,
                    record(&[SqlValue::Null, SqlValue::Text("two".to_string())]),
                ),
            ],
        );
        let mut bytes = page1;
        bytes.extend(page2);
        assert!(is_sqlite_database(&bytes));
        let database = open_sqlite_database(&bytes).unwrap();
        assert!(database.has_table("ITEMS"));
        assert!(!database.has_table("missing"));
        let rows = database.rows("items").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], ("id".to_string(), SqlValue::Integer(1)));
        assert_eq!(rows[0][1].1, SqlValue::Text("one".to_string()));
        assert_eq!(rows[1][0].1, SqlValue::Integer(2));
        assert_eq!(rows[1][2].1, SqlValue::Text("later".to_string()));
        assert!(database.rows("missing").unwrap().is_empty());
        assert!(matches!(
            open_sqlite_database(b"nope"),
            Err(SqliteError::NotSqlite)
        ));
    }
}
