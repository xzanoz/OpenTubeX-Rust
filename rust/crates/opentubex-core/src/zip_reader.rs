//! ZIP directory reader, ported from `readZipDirectory` in
//! `src/renderer/helpers/zip-reader.js`. Tests mirror
//! `tests/unit/zip-reader.test.mjs`.
//!
//! The caller supplies the archive bytes (the JS reads a `Blob`); entry
//! decompression stays with the caller, which gets each entry's sizes,
//! offset, compression method, encryption flag and CRC from here.

const EOCD_SIGNATURE: u32 = 0x0605_4B50;
const ZIP64_EOCD_LOCATOR_SIGNATURE: u32 = 0x0706_4B50;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4B50;
const CENTRAL_HEADER_SIGNATURE: u32 = 0x0201_4B50;
const EOCD_SIZE: usize = 22;
const ZIP64_EOCD_LOCATOR_SIZE: usize = 20;
const MAX_COMMENT_SIZE: usize = 0xFFFF;
// Far more than the central directory of any Takeout or backup archive.
const MAX_DIRECTORY_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    pub compression: u16,
    pub encrypted: bool,
    pub crc: u32,
    pub compressed_size: u64,
    pub size: u64,
    pub header_offset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidZipArchive;

impl std::fmt::Display for InvalidZipArchive {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Invalid ZIP archive")
    }
}

impl std::error::Error for InvalidZipArchive {}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

/// Read the size and offset fields that the ZIP64 extra field replaces.
fn read_zip64_fields(
    directory: &[u8],
    start: usize,
    end: usize,
    fields: &mut [u64; 3],
) -> Result<(), InvalidZipArchive> {
    let mut offset = start;
    while offset + 4 <= end {
        let id = u16_at(directory, offset);
        let size = u16_at(directory, offset + 2) as usize;
        let data_end = offset + 4 + size;
        if data_end > end {
            return Err(InvalidZipArchive);
        }
        if id == 0x0001 {
            let mut position = offset + 4;
            for field in fields.iter_mut() {
                if *field != 0xFFFF_FFFF {
                    continue;
                }
                if position + 8 > data_end {
                    return Err(InvalidZipArchive);
                }
                *field = u64_at(directory, position);
                position += 8;
            }
            return Ok(());
        }
        offset = data_end;
    }
    Ok(())
}

/// List the entries from the central directory, which holds their real sizes
/// and offsets even when the local headers defer them to data descriptors.
pub fn read_zip_directory(archive: &[u8]) -> Result<Vec<ZipEntry>, InvalidZipArchive> {
    // Include the ZIP64 locator that precedes an end record with a
    // maximum-length comment.
    let tail_start = archive
        .len()
        .saturating_sub(EOCD_SIZE + MAX_COMMENT_SIZE + ZIP64_EOCD_LOCATOR_SIZE);
    let tail = &archive[tail_start..];
    // A comment can contain the end record's signature, so prefer a record
    // whose comment ends at the end of the file and that directly follows
    // the directory it describes, or the ZIP64 locator. Records in a comment
    // come after the real one, whose comment also ends there, so take the
    // earliest.
    let mut eocd = None;
    let mut fallback = None;
    if tail.len() >= EOCD_SIZE {
        for offset in (0..=tail.len() - EOCD_SIZE).rev() {
            if u32_at(tail, offset) != EOCD_SIGNATURE {
                continue;
            }
            let end = offset + EOCD_SIZE + u16_at(tail, offset + 20) as usize;
            if end > tail.len() {
                continue;
            }
            let zip64 = offset >= ZIP64_EOCD_LOCATOR_SIZE
                && u32_at(tail, offset - ZIP64_EOCD_LOCATOR_SIZE) == ZIP64_EOCD_LOCATOR_SIGNATURE;
            if end == tail.len()
                && (zip64
                    || u32_at(tail, offset + 16) as usize + u32_at(tail, offset + 12) as usize
                        == tail_start + offset)
            {
                eocd = Some(offset);
                continue;
            }
            // Otherwise keep the last record, as for archives whose offsets
            // do not add up.
            if fallback.is_none() && eocd.is_none() {
                fallback = Some(offset);
            }
        }
    }
    let eocd = eocd.or(fallback).ok_or(InvalidZipArchive)?;
    let mut count = u16_at(tail, eocd + 10) as u64;
    let mut directory_size = u32_at(tail, eocd + 12) as u64;
    let mut directory_offset = u32_at(tail, eocd + 16) as u64;
    if eocd >= ZIP64_EOCD_LOCATOR_SIZE
        && u32_at(tail, eocd - ZIP64_EOCD_LOCATOR_SIZE) == ZIP64_EOCD_LOCATOR_SIGNATURE
    {
        let record_offset = u64_at(tail, eocd - ZIP64_EOCD_LOCATOR_SIZE + 8) as usize;
        let record = archive
            .get(record_offset..record_offset.saturating_add(56))
            .ok_or(InvalidZipArchive)?;
        if record.len() < 56 || u32_at(record, 0) != ZIP64_EOCD_SIGNATURE {
            return Err(InvalidZipArchive);
        }
        count = u64_at(record, 32);
        directory_size = u64_at(record, 40);
        directory_offset = u64_at(record, 48);
    }
    if directory_size > MAX_DIRECTORY_SIZE
        || directory_offset + directory_size > archive.len() as u64
    {
        return Err(InvalidZipArchive);
    }
    let directory =
        &archive[directory_offset as usize..(directory_offset + directory_size) as usize];
    let mut entries = Vec::new();
    let mut offset = 0usize;
    for _ in 0..count {
        if offset + 46 > directory.len() || u32_at(directory, offset) != CENTRAL_HEADER_SIGNATURE {
            return Err(InvalidZipArchive);
        }
        let flags = u16_at(directory, offset + 8);
        let name_length = u16_at(directory, offset + 28) as usize;
        let extra_length = u16_at(directory, offset + 30) as usize;
        let comment_length = u16_at(directory, offset + 32) as usize;
        let name_end = offset + 46 + name_length;
        let extra_end = name_end + extra_length;
        if extra_end + comment_length > directory.len() {
            return Err(InvalidZipArchive);
        }
        // Order matches the ZIP64 extra field: size, compressed size,
        // header offset.
        let mut fields = [
            u32_at(directory, offset + 24) as u64,
            u32_at(directory, offset + 20) as u64,
            u32_at(directory, offset + 42) as u64,
        ];
        read_zip64_fields(directory, name_end, extra_end, &mut fields)?;
        let name_bytes = &directory[offset + 46..name_end];
        entries.push(ZipEntry {
            // Names without the UTF-8 flag are decoded as Latin-1, as fflate
            // does.
            name: if flags & 0x800 == 0 {
                name_bytes.iter().map(|byte| *byte as char).collect()
            } else {
                String::from_utf8_lossy(name_bytes).into_owned()
            },
            compression: u16_at(directory, offset + 10),
            encrypted: flags & 1 != 0,
            crc: u32_at(directory, offset + 16),
            size: fields[0],
            compressed_size: fields[1],
            header_offset: fields[2],
        });
        offset = extra_end + comment_length;
    }
    // Keep archive order, which numbers playlists that share a title, even
    // when the central directory lists the entries in another order.
    entries.sort_by_key(|entry| entry.header_offset);
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stored `manifest.json` entry containing `{}`, as `zipSync` builds.
    fn archive_with_manifest() -> Vec<u8> {
        let name = b"manifest.json";
        let data = b"{}";
        let mut archive = Vec::new();
        // Local file header.
        archive.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        archive.extend_from_slice(&[0u8; 22]);
        archive.extend_from_slice(&(name.len() as u16).to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(name);
        archive.extend_from_slice(data);
        // Central directory header.
        let directory_offset = archive.len();
        archive.extend_from_slice(&CENTRAL_HEADER_SIGNATURE.to_le_bytes());
        archive.extend_from_slice(&[0u8; 24]);
        archive.extend_from_slice(&(name.len() as u16).to_le_bytes());
        archive.extend_from_slice(&[0u8; 16]);
        archive.extend_from_slice(name);
        // End of central directory record.
        let directory_size = archive.len() - directory_offset;
        archive.extend_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        archive.extend_from_slice(&[0u8; 6]);
        archive.extend_from_slice(&1u16.to_le_bytes());
        archive.extend_from_slice(&(directory_size as u32).to_le_bytes());
        archive.extend_from_slice(&(directory_offset as u32).to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive
    }

    #[test]
    fn ignores_end_records_inside_the_archive_comment() {
        let archive = archive_with_manifest();
        // Fake empty end records that each claim an empty directory ending
        // at their own position: one before the end of the file and one at
        // its very end.
        let mut comment = [0u8; 44];
        for offset in [0, 22] {
            comment[offset..offset + 4].copy_from_slice(&EOCD_SIGNATURE.to_le_bytes());
            comment[offset + 16..offset + 20]
                .copy_from_slice(&((archive.len() + offset) as u32).to_le_bytes());
        }
        let mut file = archive.clone();
        file.extend_from_slice(&comment);
        let comment_length_at = archive.len() - 2;
        file[comment_length_at..comment_length_at + 2]
            .copy_from_slice(&(comment.len() as u16).to_le_bytes());
        let entries = read_zip_directory(&file).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["manifest.json"]
        );
    }

    #[test]
    fn rejects_archives_without_an_end_record() {
        assert_eq!(read_zip_directory(b"not a zip"), Err(InvalidZipArchive));
    }
}
