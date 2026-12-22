//! Port of the pure naming logic of `src/main/writeNewFile.js`, with
//! the `writeNewFile` cases in `tests/unit/thumbnail-saving.test.mjs`
//! mirrored below as candidate names.
//!
//! Caller boundary: the caller owns the filesystem. It joins the
//! directory with each candidate name, opens it exclusively (`wx`),
//! and writes the data. An `EEXIST` advances to the next candidate;
//! any other open error is thrown, and a failed write closes and
//! unlinks the partial file before throwing, so a retry does not save
//! beside it. Joining is the platform path join, so a directory part
//! inside `file_name` behaves as the source's `path.join` does; the
//! candidates here are names only. File names are split into name and
//! extension as Node's `path.parse` splits a base name.

/// The largest duplicate suffix tried: `" (1000)"`.
pub const MAX_DUPLICATE_SUFFIX: u32 = 1000;
/// Most file systems limit names to 255 bytes, or UTF-16 units on
/// Windows, which a suffix could push a long name past.
pub const MAX_FILE_NAME_BYTES: usize = 255;
/// The error once every candidate name exists.
pub const TOO_MANY_FILES_ERROR: &str = "Too many files of the same name";

/// Split a base name into name and extension as `path.parse` does:
/// the extension runs from the last dot, unless that dot leads the
/// name (a dotfile has no extension).
fn parse_name(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(index) if index > 0 => file_name.split_at(index),
        _ => (file_name, ""),
    }
}

/// `name` plus `suffix` and `ext`, dropping characters (Unicode code
/// points, as `Array.from` iterates) from the end of `name` until the
/// result fits the byte limit. If the suffix and extension alone pass
/// the limit the name empties and the result stays over it, as in the
/// source.
pub fn name_with_suffix(name: &str, suffix: &str, ext: &str) -> String {
    let mut characters: Vec<char> = name.chars().collect();
    while !characters.is_empty()
        && characters.iter().map(|c| c.len_utf8()).sum::<usize>() + suffix.len() + ext.len()
            > MAX_FILE_NAME_BYTES
    {
        characters.pop();
    }
    let mut result: String = characters.into_iter().collect();
    result.push_str(suffix);
    result.push_str(ext);
    result
}

/// The candidate file name for `suffix`: the name itself at 0, then
/// `" (1)"`, `" (2)"` and so on before the extension, shortened to
/// fit. `None` past [`MAX_DUPLICATE_SUFFIX`].
pub fn candidate_file_name(file_name: &str, suffix: u32) -> Option<String> {
    if suffix > MAX_DUPLICATE_SUFFIX {
        return None;
    }
    if suffix == 0 {
        return Some(file_name.to_owned());
    }
    let (name, ext) = parse_name(file_name);
    Some(name_with_suffix(name, &format!(" ({suffix})"), ext))
}

/// The candidates for one file, in the order the caller tries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteNewFilePlan {
    file_name: String,
    suffix: u32,
}

impl WriteNewFilePlan {
    pub fn new(file_name: &str) -> Self {
        Self {
            file_name: file_name.to_owned(),
            suffix: 0,
        }
    }

    /// The name to open exclusively next, or `None` when every
    /// candidate exists and the caller throws
    /// [`TOO_MANY_FILES_ERROR`].
    pub fn candidate(&self) -> Option<String> {
        candidate_file_name(&self.file_name, self.suffix)
    }

    /// The candidate already existed (`EEXIST`): move to the next
    /// one. Returns whether a candidate remains.
    pub fn advance_after_exists(&mut self) -> bool {
        self.suffix += 1;
        self.candidate().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_never_replaces_an_existing_file() {
        // Mirrors the JS test: the plain name exists, so the first
        // save lands at (1) and the second at (2).
        let mut plan = WriteNewFilePlan::new("Channel - Title.jpg");
        assert_eq!(plan.candidate().as_deref(), Some("Channel - Title.jpg"));
        assert!(plan.advance_after_exists());
        assert_eq!(plan.candidate().as_deref(), Some("Channel - Title (1).jpg"));
        let mut plan = WriteNewFilePlan::new("Channel - Title.jpg");
        plan.advance_after_exists();
        plan.advance_after_exists();
        assert_eq!(plan.candidate().as_deref(), Some("Channel - Title (2).jpg"));
    }

    #[test]
    fn a_name_at_the_length_limit_is_shortened_to_fit_its_suffix() {
        // Mirrors the JS test's multibyte case.
        let long_name = format!("{}a.jpg", "ä".repeat(125));
        let shortened = candidate_file_name(&long_name, 1).unwrap();
        assert_eq!(shortened, format!("{} (1).jpg", "ä".repeat(123)));
        assert!(shortened.len() <= MAX_FILE_NAME_BYTES);
    }

    #[test]
    fn the_first_candidate_is_the_name_itself_even_over_the_limit() {
        let long_name = format!("{}.jpg", "a".repeat(300));
        assert_eq!(candidate_file_name(&long_name, 0), Some(long_name));
    }

    #[test]
    fn suffixes_stop_at_the_maximum() {
        assert_eq!(
            candidate_file_name("a.jpg", MAX_DUPLICATE_SUFFIX).as_deref(),
            Some("a (1000).jpg")
        );
        assert_eq!(candidate_file_name("a.jpg", MAX_DUPLICATE_SUFFIX + 1), None);
        let mut plan = WriteNewFilePlan::new("a.jpg");
        for _ in 0..=MAX_DUPLICATE_SUFFIX {
            assert!(plan.candidate().is_some());
            plan.advance_after_exists();
        }
        assert_eq!(plan.candidate(), None);
    }

    #[test]
    fn names_without_an_extension_take_the_suffix_at_the_end() {
        assert_eq!(
            candidate_file_name("README", 1).as_deref(),
            Some("README (1)")
        );
        assert_eq!(
            candidate_file_name(".hidden", 1).as_deref(),
            Some(".hidden (1)")
        );
        assert_eq!(
            candidate_file_name("archive.tar.gz", 1).as_deref(),
            Some("archive.tar (1).gz")
        );
        assert_eq!(
            candidate_file_name("trailing.", 1).as_deref(),
            Some("trailing (1).")
        );
    }

    #[test]
    fn shortening_drops_whole_characters() {
        // Each crab is 4 bytes; 63 fit beside " (1).jpg" (8 bytes).
        let long_name = format!("{}.jpg", "🦀".repeat(100));
        let shortened = candidate_file_name(&long_name, 1).unwrap();
        assert_eq!(shortened, format!("{} (1).jpg", "🦀".repeat(61)));
        assert!(shortened.len() <= MAX_FILE_NAME_BYTES);
    }

    #[test]
    fn a_suffix_and_extension_over_the_limit_empty_the_name() {
        let ext = format!(".{}", "e".repeat(300));
        assert_eq!(name_with_suffix("name", " (1)", &ext), format!(" (1){ext}"));
    }
}
