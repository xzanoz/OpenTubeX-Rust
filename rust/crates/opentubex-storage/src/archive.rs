//! ZIP container for backups, the part [`crate::backup`] leaves to the
//! caller: packing the unified backup's entries (`createUnifiedBackup`'s
//! `zipSync(files, { level: 6 })` in `unifiedBackup.js`), unpacking them
//! (`readUnifiedBackup` over `zip-reader.js`), and pulling `newpipe.db`
//! out of a NewPipe backup (`readNewPipeBackup` in `import/newpipe.js`).
//! The caller reads that database's tables with rusqlite.
//!
//! Limits and error messages match the source: a packed archive over
//! [`MAX_ARCHIVE_SIZE`], an entry over [`MAX_ENTRY_SIZE`], or entries
//! totaling over [`MAX_TOTAL_SIZE`] are refused, as are duplicate names,
//! password-protected entries, compression other than stored/deflate,
//! and entries whose checksum does not match. Names must be UTF-8 and
//! stay inside the archive (no absolute paths, `..`, `.` or empty
//! components, or backslashes); the source reaches the same refusal
//! through its expected-files check, and entry contents must be UTF-8
//! JSON text, as `read_unified_backup_entries` takes.
//!
//! NewPipe extraction mirrors its source, which sets no size limit and
//! answers "not a NewPipe backup" (`None`) for any unreadable archive
//! or a missing `newpipe.db`; other entries are ignored unread.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::backup::{BackupError, BackupResult, MAX_ARCHIVE_SIZE};

/// Largest single entry the source accepts, packed or unpacked.
pub const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;
/// Largest total of entry sizes the source accepts.
pub const MAX_TOTAL_SIZE: usize = 256 * 1024 * 1024;

fn err(message: String) -> BackupError {
    BackupError(message)
}

fn invalid() -> BackupError {
    err("Invalid backup archive".to_owned())
}

/// A name the archive may hold: relative, `/`-separated, no component
/// that climbs out or means nothing.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Packs backup entries into a deflate ZIP archive, in entry order.
pub fn pack_backup_entries(entries: &[(String, String)]) -> BackupResult<Vec<u8>> {
    pack(entries, MAX_ARCHIVE_SIZE, MAX_ENTRY_SIZE, MAX_TOTAL_SIZE)
}

fn pack(
    entries: &[(String, String)],
    max_archive: usize,
    max_entry: usize,
    max_total: usize,
) -> BackupResult<Vec<u8>> {
    let mut seen = HashSet::new();
    let mut total_size = 0usize;
    for (name, text) in entries {
        if !valid_name(name) || !seen.insert(name.as_str()) {
            return Err(invalid());
        }
        if text.len() > max_entry {
            return Err(err("Backup entry is too large".to_owned()));
        }
        total_size += text.len();
        if total_size > max_total {
            return Err(err("Backup data is too large".to_owned()));
        }
    }
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6));
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in entries {
        writer.start_file(name, options).map_err(|_| invalid())?;
        writer.write_all(text.as_bytes()).map_err(|_| invalid())?;
    }
    let archive = writer.finish().map_err(|_| invalid())?.into_inner();
    if archive.len() > max_archive {
        return Err(err("Backup archive is too large".to_owned()));
    }
    Ok(archive)
}

/// Unpacks a backup archive into its entries, in archive order, ready
/// for [`crate::backup::read_unified_backup_entries`].
pub fn unpack_backup_entries(archive: &[u8]) -> BackupResult<Vec<(String, String)>> {
    unpack(archive, MAX_ARCHIVE_SIZE, MAX_ENTRY_SIZE, MAX_TOTAL_SIZE)
}

fn unpack(
    archive: &[u8],
    max_archive: usize,
    max_entry: usize,
    max_total: usize,
) -> BackupResult<Vec<(String, String)>> {
    if archive.len() > max_archive {
        return Err(err("Backup archive is too large".to_owned()));
    }
    let mut zip =
        ZipArchive::new(Cursor::new(archive)).map_err(|_| err("Invalid ZIP archive".to_owned()))?;
    // The reader keys entries by name, so a repeated name silently
    // replaces the earlier entry; the directory count exposes it.
    if directory_count(archive) != Some(zip.len()) {
        return Err(invalid());
    }
    let mut entries = Vec::with_capacity(zip.len());
    let mut total_size = 0usize;
    for index in 0..zip.len() {
        // The directory first, as in the source: name, declared size and
        // the duplicate check are settled before any entry is read.
        let (name, declared) = {
            let entry = zip
                .by_index_raw(index)
                .map_err(|_| err("Invalid ZIP archive".to_owned()))?;
            let name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| invalid())?
                .to_owned();
            if !valid_name(&name) {
                return Err(invalid());
            }
            if entry.encrypted() {
                return Err(err(format!(
                    "Password-protected ZIP entries are not supported. Extract the ZIP and import its files, or repack it without a password: {name}"
                )));
            }
            match entry.compression() {
                CompressionMethod::Stored | CompressionMethod::Deflated => {}
                method => {
                    return Err(err(format!(
                        "Unsupported ZIP compression ({}): {name}",
                        compression_name(method)
                    )));
                }
            }
            (name, entry.size())
        };
        if declared > max_entry as u64 || total_size as u64 + declared > max_total as u64 {
            return Err(invalid());
        }
        let mut entry = zip
            .by_index(index)
            .map_err(|_| err("Invalid ZIP archive".to_owned()))?;
        let bytes = read_entry(&mut entry, &name, &mut total_size, max_entry, max_total)?;
        let text = String::from_utf8(bytes).map_err(|_| invalid())?;
        entries.push((name, text));
    }
    Ok(entries)
}

/// Reads one entry in chunks, holding the actual sizes to the limits
/// even when the directory understates them, as the source does.
fn read_entry(
    entry: &mut impl Read,
    name: &str,
    total_size: &mut usize,
    max_entry: usize,
    max_total: usize,
) -> BackupResult<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let read = entry
            .read(&mut chunk)
            .map_err(|_| err(format!("Damaged ZIP entry: {name}")))?;
        if read == 0 {
            return Ok(bytes);
        }
        if bytes.len() + read > max_entry {
            return Err(err("Backup entry is too large".to_owned()));
        }
        *total_size += read;
        if *total_size > max_total {
            return Err(err("Backup data is too large".to_owned()));
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
}

/// Entry count from the end-of-directory record (ZIP64 when the plain
/// count saturates), or `None` when no such record ends the archive.
fn directory_count(archive: &[u8]) -> Option<usize> {
    if archive.len() < 22 {
        return None;
    }
    let u16_at = |at: usize| {
        archive
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u64_at = |at: usize| {
        archive
            .get(at..at + 8)
            .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    };
    // The record is last, after an optional comment of up to 64 KiB; a
    // comment may hold the signature, so the comment length must add up.
    let first = archive.len().saturating_sub(22 + 0xFFFF);
    let eocd = (first..=archive.len().saturating_sub(22))
        .rev()
        .find(|&at| {
            archive[at..at + 4] == *b"PK\x05\x06"
                && u16_at(at + 20)
                    .is_some_and(|comment| at + 22 + comment as usize == archive.len())
        })?;
    let count = u16_at(eocd + 10)?;
    if count != 0xFFFF {
        return Some(count as usize);
    }
    // ZIP64: the locator just before the record points at the real one.
    let locator = eocd.checked_sub(20)?;
    if archive.get(locator..locator + 4)? != b"PK\x06\x07" {
        return None;
    }
    let record = u64_at(locator + 8)? as usize;
    if archive.get(record..record + 4)? != b"PK\x06\x06" {
        return None;
    }
    usize::try_from(u64_at(record + 32)?).ok()
}

/// The source's names for compression methods it cannot decode.
#[allow(deprecated)]
fn compression_name(method: CompressionMethod) -> String {
    match method {
        CompressionMethod::Unsupported(9) => "Deflate64".to_owned(),
        CompressionMethod::Unsupported(12) => "BZip2".to_owned(),
        CompressionMethod::Unsupported(14) => "LZMA".to_owned(),
        CompressionMethod::Unsupported(93) => "Zstandard".to_owned(),
        CompressionMethod::Unsupported(95) => "XZ".to_owned(),
        CompressionMethod::Unsupported(98) => "PPMd".to_owned(),
        CompressionMethod::Unsupported(99) => "AES encryption".to_owned(),
        CompressionMethod::Unsupported(code) => format!("method {code}"),
        _ => "unknown".to_owned(),
    }
}

/// The `newpipe.db` bytes of a NewPipe backup ZIP, or `None` when the
/// archive is unreadable or holds no such entry. A repeated entry's
/// last copy wins, as in the source's entry map; every copy must read.
pub fn extract_newpipe_database(archive: &[u8]) -> Option<Vec<u8>> {
    if archive.len() > MAX_ARCHIVE_SIZE {
        return None;
    }
    let mut zip = ZipArchive::new(Cursor::new(archive)).ok()?;
    let mut database = None;
    let mut total = 0usize;
    for index in 0..zip.len() {
        let declared = {
            let entry = zip.by_index_raw(index).ok()?;
            if entry.name_raw() != b"newpipe.db" {
                continue;
            }
            entry.size()
        };
        if declared > MAX_ENTRY_SIZE as u64 {
            return None;
        }
        let mut entry = zip.by_index(index).ok()?;
        let mut bytes = Vec::new();
        // The directory can lie; read one byte past the cap.
        entry
            .by_ref()
            .take(MAX_ENTRY_SIZE as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_ENTRY_SIZE {
            return None;
        }
        total += bytes.len();
        if total > MAX_TOTAL_SIZE {
            return None;
        }
        database = Some(bytes);
    }
    database
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect()
    }

    /// A ZIP holding raw entries the packer would refuse, for unpack tests.
    fn raw_zip(pairs: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in pairs {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    /// Replaces every occurrence of `from` with `to` (same length).
    fn patch(archive: &mut [u8], from: &[u8], to: &[u8]) {
        assert_eq!(from.len(), to.len());
        for start in 0..=archive.len() - from.len() {
            if &archive[start..start + from.len()] == from {
                archive[start..start + from.len()].copy_from_slice(to);
            }
        }
    }

    #[test]
    fn round_trip_keeps_order_paths_and_text() {
        let packed = entries(&[
            ("manifest.json", "{\"format\":\"opentubex-backup\"}"),
            ("settings.json", "{\"theme\":\"dark\"}"),
            ("profile-data/0/history.json", "[{\"videoId\":\"x\"}]"),
            ("unicode.json", "\"héllo ✦\""),
        ]);
        let archive = pack_backup_entries(&packed).unwrap();
        assert_eq!(&archive[..2], b"PK");
        let mut zip = ZipArchive::new(Cursor::new(&archive)).unwrap();
        assert_eq!(
            zip.by_index(0).unwrap().compression(),
            CompressionMethod::Deflated
        );
        assert_eq!(unpack_backup_entries(&archive).unwrap(), packed);
    }

    #[test]
    fn pack_refuses_duplicates_traversal_and_oversize() {
        for bad in [
            entries(&[("a.json", "1"), ("a.json", "2")]),
            entries(&[("../a.json", "1")]),
            entries(&[("/a.json", "1")]),
            entries(&[("a\\b.json", "1")]),
            entries(&[("a//b.json", "1")]),
            entries(&[("", "1")]),
        ] {
            assert_eq!(
                pack_backup_entries(&bad).unwrap_err().0,
                "Invalid backup archive"
            );
        }
        let big = entries(&[("a.json", "12345")]);
        assert_eq!(
            pack(&big, 1024, 4, 1024).unwrap_err().0,
            "Backup entry is too large"
        );
        assert_eq!(
            pack(&big, 1024, 1024, 4).unwrap_err().0,
            "Backup data is too large"
        );
        assert_eq!(
            pack(&big, 16, 1024, 1024).unwrap_err().0,
            "Backup archive is too large"
        );
    }

    #[test]
    fn unpack_refuses_oversize_duplicate_and_traversal() {
        let archive = pack_backup_entries(&entries(&[("a.json", "12345")])).unwrap();
        assert_eq!(
            unpack(&archive, 16, 1024, 1024).unwrap_err().0,
            "Backup archive is too large"
        );
        // Declared sizes over the entry or total limit: invalid, unread.
        assert_eq!(
            unpack(&archive, 1024, 4, 1024).unwrap_err().0,
            "Invalid backup archive"
        );
        assert_eq!(
            unpack(&archive, 1024, 1024, 4).unwrap_err().0,
            "Invalid backup archive"
        );
        // The writer refuses duplicates, so rename b.json into a.json.
        let mut duplicate = raw_zip(&[("a.json", b"1"), ("b.json", b"2")]);
        patch(&mut duplicate, b"b.json", b"a.json");
        assert_eq!(
            unpack_backup_entries(&duplicate).unwrap_err().0,
            "Invalid backup archive"
        );
        for name in ["../a.json", "/a.json", "a/../b.json", "a\\b.json", "a/"] {
            let archive = raw_zip(&[(name, b"1")]);
            assert_eq!(
                unpack_backup_entries(&archive).unwrap_err().0,
                "Invalid backup archive",
                "{name}"
            );
        }
        assert_eq!(
            unpack_backup_entries(b"not a zip").unwrap_err().0,
            "Invalid ZIP archive"
        );
    }

    #[test]
    fn unpack_refuses_non_utf8_name_and_content() {
        let mut archive = raw_zip(&[("a?.json", b"1")]);
        patch(&mut archive, b"a?.json", b"a\xff.json");
        assert_eq!(
            unpack_backup_entries(&archive).unwrap_err().0,
            "Invalid backup archive"
        );
        let archive = raw_zip(&[("a.json", &[0xff, 0xfe])]);
        assert_eq!(
            unpack_backup_entries(&archive).unwrap_err().0,
            "Invalid backup archive"
        );
    }

    #[test]
    fn unpack_holds_actual_size_to_the_limit_when_directory_lies() {
        // Directory claims 1 byte; the entry really holds 5.
        let mut archive = raw_zip(&[("a.json", b"12345")]);
        // Uncompressed size fields: local header +22, central header +24.
        for signature in [b"PK\x03\x04".as_slice(), b"PK\x01\x02".as_slice()] {
            let at = archive
                .windows(4)
                .position(|window| window == signature)
                .unwrap();
            let field = at + if signature[2] == 3 { 22 } else { 24 };
            archive[field..field + 4].copy_from_slice(&1u32.to_le_bytes());
        }
        assert_eq!(
            unpack(&archive, 1024, 4, 1024).unwrap_err().0,
            "Backup entry is too large"
        );
        assert_eq!(
            unpack(&archive, 1024, 1024, 4).unwrap_err().0,
            "Backup data is too large"
        );
    }

    #[test]
    fn unpack_names_encrypted_unsupported_and_damaged_entries() {
        // General-purpose flag bit 0 (encrypted), local +12, central +8.
        let mut archive = raw_zip(&[("a.json", b"1")]);
        for (signature, field) in [
            (b"PK\x03\x04".as_slice(), 12),
            (b"PK\x01\x02".as_slice(), 8),
        ] {
            let at = archive
                .windows(4)
                .position(|window| window == signature)
                .unwrap();
            archive[at + field] |= 1;
        }
        assert_eq!(
            unpack_backup_entries(&archive).unwrap_err().0,
            "Password-protected ZIP entries are not supported. Extract the ZIP and import its files, or repack it without a password: a.json"
        );
        // Compression method 12 (BZip2), local +8, central +10.
        let mut archive = raw_zip(&[("a.json", b"1")]);
        for (signature, field) in [
            (b"PK\x03\x04".as_slice(), 8),
            (b"PK\x01\x02".as_slice(), 10),
        ] {
            let at = archive
                .windows(4)
                .position(|window| window == signature)
                .unwrap();
            archive[at + field..at + field + 2].copy_from_slice(&12u16.to_le_bytes());
        }
        assert_eq!(
            unpack_backup_entries(&archive).unwrap_err().0,
            "Unsupported ZIP compression (BZip2): a.json"
        );
        // Stored content flipped after packing: the checksum refuses it.
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(
                "a.json",
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(b"hello").unwrap();
        let mut archive = writer.finish().unwrap().into_inner();
        patch(&mut archive, b"hello", b"hellp");
        assert_eq!(
            unpack_backup_entries(&archive).unwrap_err().0,
            "Damaged ZIP entry: a.json"
        );
    }

    #[test]
    fn newpipe_database_extraction() {
        let mut archive = raw_zip(&[
            ("settings.json", b"{}"),
            ("newpipe.db", b"SQLite format 3\0first"),
            ("newpipe.dc", b"SQLite format 3\0last"),
        ]);
        patch(&mut archive, b"newpipe.dc", b"newpipe.db");
        assert_eq!(
            extract_newpipe_database(&archive).unwrap(),
            b"SQLite format 3\0last"
        );
        assert!(extract_newpipe_database(&raw_zip(&[("a.json", b"1")])).is_none());
        assert!(extract_newpipe_database(b"not a zip").is_none());
        // A database in a subfolder is not the backup's database.
        assert!(extract_newpipe_database(&raw_zip(&[("x/newpipe.db", b"db")])).is_none());
    }
}
