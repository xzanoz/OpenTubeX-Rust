//! Port of `src/renderer/helpers/translation/modelFiles.js`.
//!
//! Caller boundary: the origin private file system directory stays with
//! the caller, which supplies reading, removing, and listing its entries
//! and the file writer as closures; contents are always bytes here,
//! where JavaScript also passes the description as a string. The
//! transaction that keeps a stored model version readable through a
//! failed update, and the JSON reading and writing of its description,
//! are the module's own. Object key order is insertion order, without
//! JavaScript's reordering of integer-like keys, and a lone surrogate in
//! a JSON string becomes the replacement character, which a Rust string
//! cannot hold otherwise. The tests below mirror
//! `tests/unit/device-translation-files.test.mjs`.
type FileWriter<'a> = dyn Fn(&str, &[u8]) -> Result<(), String> + 'a;

// Written after the other files of a download, so its presence marks a complete one.
pub const INFO_FILE: &str = "info.json";
// The description of the stored version while an update replaces it, which
// readers fall back to when the new one couldn't be written.
pub const PREVIOUS_INFO_FILE: &str = "info.previous.json";

/// A directory of stored model files, as the caller provides it.
pub struct ModelDirectory<R, D, K>
where
    R: Fn(&str) -> Result<Vec<u8>, String>,
    D: Fn(&str) -> Result<(), String>,
    K: Fn() -> Vec<String>,
{
    /// The bytes of a file, or an error when it is missing or unreadable.
    pub read_file: R,
    pub remove_entry: D,
    /// The names in the directory.
    pub keys: K,
}

/// One file of a download: its name in the download, its compressed
/// size, and its size once decompressed.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    pub name: String,
    pub size: f64,
    pub decompressed_size: f64,
}

/// A JSON value, as a model description holds. Object entries keep
/// their order.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// Sets an object entry, keeping its place when it already exists,
    /// as spreading a later object over an earlier one does.
    fn set(entries: &mut Vec<(String, JsonValue)>, key: &str, value: JsonValue) {
        match entries.iter_mut().find(|(name, _)| name == key) {
            Some((_, existing)) => *existing = value,
            None => entries.push((key.to_string(), value)),
        }
    }

    fn to_json(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(true) => out.push_str("true"),
            JsonValue::Bool(false) => out.push_str("false"),
            JsonValue::Number(value) => out.push_str(&js_number_string(*value)),
            JsonValue::String(value) => json_string(value, out),
            JsonValue::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.to_json(out);
                }
                out.push(']');
            }
            JsonValue::Object(entries) => {
                out.push('{');
                for (index, (name, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    json_string(name, out);
                    out.push(':');
                    value.to_json(out);
                }
                out.push('}');
            }
        }
    }
}

/// The description of the stored version, `None` for incomplete and
/// missing downloads.
pub fn read_info<R, D, K>(directory: &ModelDirectory<R, D, K>) -> Option<JsonValue>
where
    R: Fn(&str) -> Result<Vec<u8>, String>,
    D: Fn(&str) -> Result<(), String>,
    K: Fn() -> Vec<String>,
{
    for name in [INFO_FILE, PREVIOUS_INFO_FILE] {
        if let Some(bytes) = read_valid_info(directory, name) {
            return parse_json(&decode_text(&bytes));
        }
    }
    None
}

/// The bytes of a readable description, `None` for missing and partly
/// written ones.
fn read_valid_info<R, D, K>(directory: &ModelDirectory<R, D, K>, name: &str) -> Option<Vec<u8>>
where
    R: Fn(&str) -> Result<Vec<u8>, String>,
    D: Fn(&str) -> Result<(), String>,
    K: Fn() -> Vec<String>,
{
    let bytes = (directory.read_file)(name).ok()?;
    parse_json(&decode_text(&bytes))?;
    Some(bytes)
}

/// `TextDecoder` decoding: a leading byte order mark is dropped and
/// invalid UTF-8 becomes replacement characters.
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// Writes downloaded files next to the stored version, and then their
/// description, which switches to them and marks them as complete. The
/// stored version keeps working until then, so a failed update doesn't
/// remove it.
///
/// `files` and `contents` are keyed by file type, in download order;
/// `info` is the new description's fields, including its `version`,
/// which names the stored files. `write_file` writes one file's bytes.
pub fn write_files<R, D, K>(
    directory: &ModelDirectory<R, D, K>,
    files: &[(String, ModelFile)],
    contents: &[(String, Vec<u8>)],
    info: &[(String, JsonValue)],
    write_file: &FileWriter<'_>,
) -> Result<(), String>
where
    R: Fn(&str) -> Result<Vec<u8>, String>,
    D: Fn(&str) -> Result<(), String>,
    K: Fn() -> Vec<String>,
{
    let total: f64 = files.iter().map(|(_, file)| file.size).sum();
    let version = match info.iter().find(|(name, _)| name == "version") {
        Some((_, JsonValue::String(version))) => version.clone(),
        Some((_, JsonValue::Number(version))) => js_number_string(*version),
        Some((_, JsonValue::Bool(true))) => "true".to_string(),
        Some((_, JsonValue::Bool(false))) => "false".to_string(),
        Some((_, JsonValue::Null)) => "null".to_string(),
        Some(_) => "[object Object]".to_string(),
        None => "undefined".to_string(),
    };
    // (type, stored name, decompressed size, stored file name)
    let mut stored: Vec<(String, String, f64, String)> = Vec::new();
    let remove_new_files = |stored: &[(String, String, f64, String)]| {
        for (_, _, _, file) in stored {
            let _ = (directory.remove_entry)(file);
        }
    };
    for (file_type, file) in files {
        let file_name = format!("{file_type}-{version}");
        stored.push((
            file_type.clone(),
            file.name.clone(),
            file.decompressed_size,
            file_name.clone(),
        ));
        let written = contents
            .iter()
            .find(|(name, _)| name == file_type)
            .map(|(_, bytes)| bytes.as_slice())
            .ok_or_else(|| format!("no contents for {file_type}"))
            .and_then(|bytes| write_file(&file_name, bytes));
        if let Err(error) = written {
            remove_new_files(&stored);
            return Err(error);
        }
    }

    // A copy of the stored description stays until the new one is complete. After
    // an update that failed, the copy is the readable one, which stays as it is.
    let current_info = read_valid_info(directory, INFO_FILE);
    let previous_info = current_info
        .clone()
        .or_else(|| read_valid_info(directory, PREVIOUS_INFO_FILE));
    if let Some(current_info) = &current_info {
        if let Err(error) = write_file(PREVIOUS_INFO_FILE, current_info) {
            // The stored description is unchanged.
            remove_new_files(&stored);
            return Err(error);
        }
    }
    let mut description: Vec<(String, JsonValue)> = info.to_vec();
    let stored_files = JsonValue::Object(
        stored
            .iter()
            .map(|(file_type, name, size, file)| {
                (
                    file_type.clone(),
                    JsonValue::Object(vec![
                        ("name".to_string(), JsonValue::String(name.clone())),
                        ("size".to_string(), JsonValue::Number(*size)),
                        ("file".to_string(), JsonValue::String(file.clone())),
                    ]),
                )
            })
            .collect(),
    );
    JsonValue::set(&mut description, "files", stored_files);
    JsonValue::set(&mut description, "downloadSize", JsonValue::Number(total));
    let mut description_json = String::new();
    JsonValue::Object(description).to_json(&mut description_json);
    if let Err(error) = write_file(INFO_FILE, description_json.as_bytes()) {
        if let Some(previous_info) = &previous_info {
            let _ = write_file(INFO_FILE, previous_info);
        }
        remove_new_files(&stored);
        return Err(error);
    }

    // The files of the replaced version, and the copy of its description
    let current: Vec<&str> = std::iter::once(INFO_FILE)
        .chain(stored.iter().map(|(_, _, _, file)| file.as_str()))
        .collect();
    let replaced: Vec<String> = (directory.keys)()
        .into_iter()
        .filter(|name| !current.contains(&name.as_str()))
        .collect();
    for name in replaced {
        let _ = (directory.remove_entry)(&name);
    }
    Ok(())
}

/// `JSON.stringify` of a string, appended to `out`.
fn json_string(value: &str, out: &mut String) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// JavaScript's number-to-string, as `JSON.stringify` writes a number;
/// a non-finite number is `null` there.
fn js_number_string(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if !(1e-6..1e21).contains(&value.abs()) {
        let exponential = format!("{value:e}");
        return match exponential.split_once('e') {
            Some((mantissa, exponent)) if !exponent.starts_with('-') => {
                format!("{mantissa}e+{exponent}")
            }
            _ => exponential,
        };
    }
    format!("{value}")
}

/// `JSON.parse`: one value and nothing but whitespace around it.
fn parse_json(text: &str) -> Option<JsonValue> {
    let mut parser = JsonParser {
        chars: text.chars().peekable(),
        depth: 0,
    };
    parser.skip_whitespace();
    let value = parser.value()?;
    parser.skip_whitespace();
    if parser.chars.next().is_some() {
        return None;
    }
    Some(value)
}

struct JsonParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    depth: usize,
}

impl JsonParser<'_> {
    fn skip_whitespace(&mut self) {
        while matches!(self.chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
        }
    }

    fn value(&mut self) -> Option<JsonValue> {
        self.depth += 1;
        if self.depth > 512 {
            return None;
        }
        let value = match self.chars.peek()? {
            '{' => self.object(),
            '[' => self.array(),
            '"' => self.string().map(JsonValue::String),
            't' => self.literal("true", JsonValue::Bool(true)),
            'f' => self.literal("false", JsonValue::Bool(false)),
            'n' => self.literal("null", JsonValue::Null),
            _ => self.number(),
        };
        self.depth -= 1;
        value
    }

    fn literal(&mut self, word: &str, value: JsonValue) -> Option<JsonValue> {
        for expected in word.chars() {
            if self.chars.next() != Some(expected) {
                return None;
            }
        }
        Some(value)
    }

    fn object(&mut self) -> Option<JsonValue> {
        self.chars.next();
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        self.skip_whitespace();
        if self.chars.peek() == Some(&'}') {
            self.chars.next();
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_whitespace();
            let name = self.string()?;
            self.skip_whitespace();
            if self.chars.next() != Some(':') {
                return None;
            }
            self.skip_whitespace();
            let value = self.value()?;
            JsonValue::set(&mut entries, &name, value);
            self.skip_whitespace();
            match self.chars.next()? {
                ',' => {}
                '}' => return Some(JsonValue::Object(entries)),
                _ => return None,
            }
        }
    }

    fn array(&mut self) -> Option<JsonValue> {
        self.chars.next();
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.chars.peek() == Some(&']') {
            self.chars.next();
            return Some(JsonValue::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.value()?);
            self.skip_whitespace();
            match self.chars.next()? {
                ',' => {}
                ']' => return Some(JsonValue::Array(items)),
                _ => return None,
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.chars.next() != Some('"') {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.chars.next()? {
                '"' => return Some(out),
                '\\' => match self.chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => out.push(self.unicode_escape()?),
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if (0xD800..0xDC00).contains(&first) {
            // A high surrogate pairs with a following low one; alone it
            // becomes the replacement character.
            let mut lookahead = self.chars.clone();
            if lookahead.next() == Some('\\') && lookahead.next() == Some('u') {
                let mut pair = JsonParser {
                    chars: lookahead,
                    depth: self.depth,
                };
                if let Some(second) = pair.hex4() {
                    if (0xDC00..0xE000).contains(&second) {
                        self.chars = pair.chars;
                        let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                        return char::from_u32(code);
                    }
                }
            }
            return Some('\u{FFFD}');
        }
        if (0xDC00..0xE000).contains(&first) {
            return Some('\u{FFFD}');
        }
        char::from_u32(first)
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0;
        for _ in 0..4 {
            value = value * 16 + self.chars.next()?.to_digit(16)?;
        }
        Some(value)
    }

    fn number(&mut self) -> Option<JsonValue> {
        let mut text = String::new();
        if self.chars.peek() == Some(&'-') {
            text.push(self.chars.next()?);
        }
        match self.chars.peek()? {
            '0' => text.push(self.chars.next()?),
            '1'..='9' => {
                while matches!(self.chars.peek(), Some(c) if c.is_ascii_digit()) {
                    text.push(self.chars.next()?);
                }
            }
            _ => return None,
        }
        if self.chars.peek() == Some(&'.') {
            text.push(self.chars.next()?);
            if !matches!(self.chars.peek(), Some(c) if c.is_ascii_digit()) {
                return None;
            }
            while matches!(self.chars.peek(), Some(c) if c.is_ascii_digit()) {
                text.push(self.chars.next()?);
            }
        }
        if matches!(self.chars.peek(), Some('e' | 'E')) {
            text.push(self.chars.next()?);
            if matches!(self.chars.peek(), Some('+' | '-')) {
                text.push(self.chars.next()?);
            }
            if !matches!(self.chars.peek(), Some(c) if c.is_ascii_digit()) {
                return None;
            }
            while matches!(self.chars.peek(), Some(c) if c.is_ascii_digit()) {
                text.push(self.chars.next()?);
            }
        }
        text.parse().ok().map(JsonValue::Number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;

    /// A directory of the origin private file system, in memory
    #[derive(Default)]
    struct MemoryDirectory {
        files: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl MemoryDirectory {
        fn new(entries: &[(&str, &str)]) -> Self {
            Self {
                files: RefCell::new(
                    entries
                        .iter()
                        .map(|(name, text)| (name.to_string(), text.as_bytes().to_vec()))
                        .collect(),
                ),
            }
        }

        #[allow(clippy::type_complexity)]
        fn directory(
            &self,
        ) -> ModelDirectory<
            impl Fn(&str) -> Result<Vec<u8>, String> + '_,
            impl Fn(&str) -> Result<(), String> + '_,
            impl Fn() -> Vec<String> + '_,
        > {
            ModelDirectory {
                read_file: |name| {
                    self.files
                        .borrow()
                        .iter()
                        .find(|(file, _)| file == name)
                        .map(|(_, bytes)| bytes.clone())
                        .ok_or_else(|| "Not found".to_string())
                },
                remove_entry: |name| {
                    self.files.borrow_mut().retain(|(file, _)| file != name);
                    Ok(())
                },
                keys: || {
                    self.files
                        .borrow()
                        .iter()
                        .map(|(name, _)| name.clone())
                        .collect()
                },
            }
        }

        fn set(&self, name: &str, bytes: Vec<u8>) {
            let mut files = self.files.borrow_mut();
            match files.iter_mut().find(|(file, _)| file == name) {
                Some((_, existing)) => *existing = bytes,
                None => files.push((name.to_string(), bytes)),
            }
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = self
                .files
                .borrow()
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            names.sort();
            names
        }

        fn text(&self, name: &str) -> Option<String> {
            self.files
                .borrow()
                .iter()
                .find(|(file, _)| file == name)
                .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        }
    }

    /// Writes like the worker, failing for the given names, also on later attempts
    fn writer<'a>(
        directory: &'a MemoryDirectory,
        failing: &'a HashSet<&'a str>,
    ) -> impl Fn(&str, &[u8]) -> Result<(), String> + 'a {
        move |name, contents| {
            if failing.contains(name) {
                // A write that fails after truncating the file
                directory.set(name, Vec::new());
                return Err("The file could not be written completely".to_string());
            }
            directory.set(name, contents.to_vec());
            Ok(())
        }
    }

    fn stored() -> MemoryDirectory {
        MemoryDirectory::new(&[
            (
                INFO_FILE,
                r#"{"version":"3.0","files":{"model":{"name":"model.bin","size":2,"file":"model-3.0"}}}"#,
            ),
            ("model-3.0", "old"),
        ])
    }

    #[allow(clippy::type_complexity)]
    fn update() -> (
        Vec<(String, ModelFile)>,
        Vec<(String, Vec<u8>)>,
        Vec<(String, JsonValue)>,
    ) {
        (
            vec![(
                "model".to_string(),
                ModelFile {
                    name: "model.bin".to_string(),
                    size: 1.0,
                    decompressed_size: 3.0,
                },
            )],
            vec![("model".to_string(), b"new".to_vec())],
            vec![("version".to_string(), JsonValue::String("3.1".to_string()))],
        )
    }

    fn version_of(directory: &MemoryDirectory) -> Option<String> {
        match read_info(&directory.directory())?.get("version") {
            Some(JsonValue::String(version)) => Some(version.clone()),
            _ => None,
        }
    }

    #[test]
    fn an_update_replaces_the_stored_version_and_its_files() {
        let directory = stored();
        let (files, contents, info) = update();
        let failing = HashSet::new();
        write_files(
            &directory.directory(),
            &files,
            &contents,
            &info,
            &writer(&directory, &failing),
        )
        .unwrap();
        assert_eq!(version_of(&directory).as_deref(), Some("3.1"));
        assert_eq!(directory.names(), vec![INFO_FILE, "model-3.1"]);
        // The description records the stored file and the download size.
        assert_eq!(
            directory.text(INFO_FILE).as_deref(),
            Some(
                r#"{"version":"3.1","files":{"model":{"name":"model.bin","size":3,"file":"model-3.1"}},"downloadSize":1}"#
            )
        );
    }

    #[test]
    fn an_update_whose_description_and_its_restore_both_fail_keeps_the_stored_version_readable() {
        let directory = stored();
        let (files, contents, info) = update();
        let failing = HashSet::from([INFO_FILE]);
        assert!(write_files(
            &directory.directory(),
            &files,
            &contents,
            &info,
            &writer(&directory, &failing),
        )
        .is_err());
        let info = read_info(&directory.directory()).unwrap();
        assert_eq!(
            info.get("version"),
            Some(&JsonValue::String("3.0".to_string()))
        );
        let file = match info.get("files").and_then(|files| files.get("model")) {
            Some(model) => match model.get("file") {
                Some(JsonValue::String(file)) => file.clone(),
                _ => panic!("stored file name"),
            },
            _ => panic!("stored model"),
        };
        assert_eq!(directory.text(&file).as_deref(), Some("old"));
        assert!(!directory.names().contains(&"model-3.1".to_string()));
    }

    #[test]
    fn an_update_whose_copy_of_the_stored_description_fails_keeps_the_stored_version_readable() {
        let directory = stored();
        let (files, contents, info) = update();
        let failing = HashSet::from([PREVIOUS_INFO_FILE, INFO_FILE]);
        assert!(write_files(
            &directory.directory(),
            &files,
            &contents,
            &info,
            &writer(&directory, &failing),
        )
        .is_err());
        assert_eq!(version_of(&directory).as_deref(), Some("3.0"));
        assert!(directory.names().contains(&"model-3.0".to_string()));
    }

    #[test]
    fn a_retry_after_an_update_that_failed_keeps_the_readable_copy_of_the_stored_description() {
        let directory = stored();
        let (files, contents, info) = update();
        let failing = HashSet::from([INFO_FILE]);
        for _ in 0..2 {
            assert!(write_files(
                &directory.directory(),
                &files,
                &contents,
                &info,
                &writer(&directory, &failing),
            )
            .is_err());
            assert_eq!(version_of(&directory).as_deref(), Some("3.0"));
            assert!(directory.names().contains(&"model-3.0".to_string()));
        }
        // Once writing works again, the update completes.
        let working = HashSet::new();
        write_files(
            &directory.directory(),
            &files,
            &contents,
            &info,
            &writer(&directory, &working),
        )
        .unwrap();
        assert_eq!(version_of(&directory).as_deref(), Some("3.1"));
        assert_eq!(directory.names(), vec![INFO_FILE, "model-3.1"]);
    }

    #[test]
    fn a_failed_file_write_removes_the_new_files() {
        let directory = stored();
        let (files, contents, info) = update();
        let failing = HashSet::from(["model-3.1"]);
        assert!(write_files(
            &directory.directory(),
            &files,
            &contents,
            &info,
            &writer(&directory, &failing),
        )
        .is_err());
        assert_eq!(version_of(&directory).as_deref(), Some("3.0"));
        assert_eq!(directory.names(), vec![INFO_FILE, "model-3.0"]);
    }

    #[test]
    fn read_info_falls_back_to_the_previous_description() {
        let directory = MemoryDirectory::new(&[
            (INFO_FILE, "{ partly written"),
            (PREVIOUS_INFO_FILE, r#"{"version":"3.0"}"#),
        ]);
        assert_eq!(version_of(&directory).as_deref(), Some("3.0"));

        let directory = MemoryDirectory::new(&[(INFO_FILE, "not json")]);
        assert_eq!(read_info(&directory.directory()), None);
        assert_eq!(read_info(&MemoryDirectory::default().directory()), None);
    }
}
