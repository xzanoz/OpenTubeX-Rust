//! Device files on the web, ported from upstream `src/localFiles.js`,
//! `src/renderer/platform/localFiles.js` (browser platform only) and
//! `src/renderer/helpers/localFileRecords.js`.
//!
//! The web page only ever holds the picked `File` objects in memory and
//! names them by a random ID, `local:<id>`. No name or path reaches a
//! route, the history, sync, a share link or a log, and nothing here is
//! the desktop path registry: after a reload the file is gone and the
//! user picks it again, which restores its position by name and size.

use std::cmp::Ordering;

/// Media files the player plays, with the MIME type from this table.
/// The browser-reported `File.type` is never trusted instead.
pub const PLAYABLE_MEDIA_MIME_TYPES: [(&str, &str); 17] = [
    ("aac", "audio/aac"),
    ("flac", "audio/flac"),
    ("m4a", "audio/mp4"),
    ("m4b", "audio/mp4"),
    ("mka", "audio/x-matroska"),
    ("mp3", "audio/mpeg"),
    ("oga", "audio/ogg"),
    ("ogg", "audio/ogg"),
    ("ogv", "video/ogg"),
    ("opus", "audio/ogg"),
    ("wav", "audio/wav"),
    ("weba", "audio/webm"),
    ("m4v", "video/mp4"),
    ("mkv", "video/x-matroska"),
    ("mov", "video/quicktime"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
];

/// Media files no engine plays. They still open, to say so.
pub const UNPLAYABLE_MEDIA_EXTENSIONS: [&str; 13] = [
    "asf", "avi", "flv", "m2ts", "mpeg", "mpg", "mts", "rm", "rmvb", "ts", "vob", "wma", "wmv",
];

/// Subtitle files, shown with the media file they lie beside.
pub const SUBTITLE_EXTENSIONS: [&str; 4] = ["srt", "vtt", "ass", "ssa"];

/// A folder opens at most this many media and subtitle files.
pub const MAX_FOLDER_FILES: usize = 1000;
/// Folder expansion visits at most this many entries.
pub const MAX_VISITED_ENTRIES: usize = 200_000;
/// Recent files kept on the device, last played first.
pub const MAX_RECENT_FILES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceFileKind {
    Playable(&'static str),
    Unplayable,
    Subtitle,
    Other,
}

/// The extension of a file name, lowercased, as upstream `getExtension`:
/// the part after the last dot, unless a path separator follows it.
pub fn file_extension(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot + 1 < name.len() && !name[dot + 1..].contains(['/', '\\']) => {
            name[dot + 1..].to_lowercase()
        }
        _ => String::new(),
    }
}

pub fn device_file_kind(name: &str) -> DeviceFileKind {
    let extension = file_extension(name);
    if let Some((_, mime)) = PLAYABLE_MEDIA_MIME_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
    {
        return DeviceFileKind::Playable(mime);
    }
    if UNPLAYABLE_MEDIA_EXTENSIONS.contains(&extension.as_str()) {
        return DeviceFileKind::Unplayable;
    }
    if SUBTITLE_EXTENSIONS.contains(&extension.as_str()) {
        return DeviceFileKind::Subtitle;
    }
    DeviceFileKind::Other
}

/// Whether a picked or dropped file opens at all (media or subtitle).
pub fn is_openable_file_name(name: &str) -> bool {
    device_file_kind(name) != DeviceFileKind::Other
}

/// The `accept` list for the file picker, `.mp4,.mkv,...`.
pub fn picker_accept() -> String {
    PLAYABLE_MEDIA_MIME_TYPES
        .iter()
        .map(|(extension, _)| *extension)
        .chain(UNPLAYABLE_MEDIA_EXTENSIONS)
        .chain(SUBTITLE_EXTENSIONS)
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Whether an opened folder leaves out a file or folder, such as the `._`
/// files macOS adds on other drives and the trash. A hidden file the user
/// picks explicitly still opens; only folder expansion skips these.
pub fn is_hidden_file_name(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("$RECYCLE.BIN")
}

/// The title shown for a file: its name without the extension.
pub fn device_file_title(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// What a subtitle file adds to the name of its media file, such as
/// `en.forced` for `Film.en.forced.srt` beside `Film.mkv`.
/// `None` for the subtitles of another file.
pub fn subtitle_suffix(media_name: &str, subtitle_name: &str) -> Option<String> {
    if device_file_kind(subtitle_name) != DeviceFileKind::Subtitle {
        return None;
    }
    let media = device_file_title(media_name);
    let parts: Vec<&str> = subtitle_name.split('.').collect();
    let parts = &parts[..parts.len() - 1];
    // The dots tell where the name ends; its length can differ in
    // lowercase, such as that of İ.
    let end = media.split('.').count();
    if parts.len() < end {
        return None;
    }
    (parts[..end].join(".").to_lowercase() == media.to_lowercase()).then(|| parts[end..].join("."))
}

/// A random ID the page minted for a held file. Anything else, above all
/// a path, is not one.
pub fn is_device_file_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The address a page names a device file by, `local:<id>`.
pub fn device_file_address(id: &str) -> Option<String> {
    is_device_file_id(id).then(|| format!("local:{id}"))
}

/// The ID in a `local:<id>` address, `None` for anything else.
pub fn device_file_id(address: &str) -> Option<&str> {
    address
        .strip_prefix("local:")
        .filter(|id| is_device_file_id(id))
}

/// The route that plays a device file. It carries the ID only, never
/// the name or a path.
pub fn device_file_route(id: &str) -> Option<String> {
    device_file_address(id).map(|address| format!("/external-media?url={address}"))
}

/// One query key or value as the route parser reads it:
/// percent-decoded once, `+` as a space, junk escapes left literal.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A route as other devices may get it, without what names a file of
/// this device: `None` for a page that plays a device file, and the
/// download parameters stripped from any other page.
pub fn shareable_route(route: &str) -> Option<String> {
    let (path, rest) = route.split_once('?').unwrap_or((route, ""));
    let (query, hash) = rest.split_once('#').unwrap_or((rest, ""));
    let params: Vec<&str> = query.split('&').filter(|param| !param.is_empty()).collect();
    // Keys and values compare percent-decoded, as the route parser
    // reads them: the canonical device route encodes the address
    // (`url=local%3A<id>`), and that spelling must not slip past.
    let decoded = |param: &str| {
        let (key, value) = param.split_once('=').unwrap_or((param, ""));
        (percent_decode(key), percent_decode(value))
    };
    let value = |key: &str| {
        params.iter().find_map(|param| {
            let (name, value) = decoded(param);
            (name == key).then_some(value)
        })
    };
    let page = path
        .strip_prefix('#')
        .unwrap_or(path)
        .trim_end_matches('/');
    if page.eq_ignore_ascii_case("/external-media")
        && value("url").is_some_and(|url| device_file_id(url.trim()).is_some())
    {
        return None;
    }
    if value("downloadId").is_none() && value("downloadFilePath").is_none() {
        return Some(route.to_owned());
    }
    let kept: Vec<&str> = params
        .into_iter()
        .filter(|param| {
            !matches!(decoded(param).0.as_str(), "downloadId" | "downloadFilePath")
        })
        .collect();
    let mut shared = path.to_owned();
    if !kept.is_empty() {
        shared.push('?');
        shared.push_str(&kept.join("&"));
    }
    if !hash.is_empty() {
        shared.push('#');
        shared.push_str(hash);
    }
    Some(shared)
}

/// File names in the order a file manager lists them: case-insensitive,
/// episode 2 before episode 10. Upstream uses a numeric collator; this
/// is the same small natural compare the downloads sort uses, so
/// accented letters sort by code point after case-folding.
pub fn compare_file_names(a: &str, b: &str) -> Ordering {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let start_a = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let start_b = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let number_a: String = a[start_a..i].iter().collect();
            let number_b: String = b[start_b..j].iter().collect();
            let trimmed_a = number_a.trim_start_matches('0');
            let trimmed_b = number_b.trim_start_matches('0');
            match trimmed_a
                .len()
                .cmp(&trimmed_b.len())
                .then_with(|| trimmed_a.cmp(trimmed_b))
            {
                Ordering::Equal => continue,
                order => return order,
            }
        }
        let folded_a: String = a[i].to_lowercase().collect();
        let folded_b: String = b[j].to_lowercase().collect();
        match folded_a.cmp(&folded_b) {
            Ordering::Equal => {
                i += 1;
                j += 1;
            }
            order => return order,
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// One file of an opened folder. `folder` is where in the folder it is,
/// used for ordering only; it never reaches a route or storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderFile {
    pub name: String,
    pub folder: String,
    pub size: u64,
}

/// Folder by folder, then by name, as upstream `sortLocalFiles`.
pub fn sort_folder_files(files: &mut [FolderFile]) {
    files.sort_by(|a, b| {
        compare_file_names(&a.folder, &b.folder).then_with(|| compare_file_names(&a.name, &b.name))
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderSelection {
    pub files: Vec<FolderFile>,
    /// Whether a cap cut the folder short.
    pub truncated: bool,
}

/// The openable files of an opened folder, in play order. Hidden files
/// and folders are left out, every visited entry counts towards the
/// visited cap (hidden ones included, so a trash full of media cannot
/// be walked forever), and at most [`MAX_FOLDER_FILES`] files open.
/// The same caps apply to a dropped folder and a picked one.
pub fn select_folder_files(entries: impl IntoIterator<Item = FolderFile>) -> FolderSelection {
    let mut files = Vec::new();
    let mut visited = 0;
    let mut truncated = false;
    for entry in entries {
        if visited >= MAX_VISITED_ENTRIES {
            truncated = true;
            break;
        }
        visited += 1;
        let hidden = entry
            .folder
            .split('/')
            .chain(std::iter::once(entry.name.as_str()))
            .any(is_hidden_file_name);
        if hidden || !is_openable_file_name(&entry.name) {
            continue;
        }
        if files.len() >= MAX_FOLDER_FILES {
            truncated = true;
            break;
        }
        files.push(entry);
    }
    sort_folder_files(&mut files);
    FolderSelection { files, truncated }
}

/// What opening a set of files does: the first media file plays, the
/// rest join the queue as unsaved, because the page cannot find them
/// again after a reload and they must not be persisted or synced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPlan {
    pub first: Option<usize>,
    pub queued: Vec<usize>,
    pub unsaved: bool,
}

pub fn plan_open(files: &[FolderFile]) -> OpenPlan {
    let media: Vec<usize> = files
        .iter()
        .enumerate()
        .filter(|(_, file)| device_file_kind(&file.name) != DeviceFileKind::Subtitle)
        .map(|(index, _)| index)
        .collect();
    OpenPlan {
        first: media.first().copied(),
        queued: media.into_iter().skip(1).collect(),
        unsaved: true,
    }
}

/// Whether what plays from device files is remembered on this device,
/// like the history: only with remember-history on, never incognito.
pub fn saves_device_files(remember_history: bool, incognito: bool) -> bool {
    remember_history && !incognito
}

/// A device file that was played, with where it was left. Kept on this
/// device only, per profile; never history, sync or a log.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentDeviceFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub position: f64,
    pub duration: Option<f64>,
    pub played_at: i64,
}

/// The record a file takes over: its own, or the one of the file it was
/// picked again as. A current ID wins, as another file can take the
/// previous ID over.
pub fn find_recent<'a>(
    records: &'a [RecentDeviceFile],
    id: &str,
    previous_id: Option<&str>,
) -> Option<&'a RecentDeviceFile> {
    records.iter().find(|record| record.id == id).or_else(|| {
        records
            .iter()
            .find(|record| Some(record.id.as_str()) == previous_id)
    })
}

/// The ID whose record a picked-again file takes over. A moved file, and
/// in a browser any picked-again file, has another ID, so its name and
/// size tell that it is the same; two files that both still open are
/// not, even if these match. `still_opens` asks the page's held files.
pub fn previous_file_id(
    records: &[RecentDeviceFile],
    id: &str,
    name: &str,
    size: u64,
    mut still_opens: impl FnMut(&str) -> bool,
) -> Option<String> {
    if records.iter().any(|record| record.id == id) {
        return None;
    }
    records
        .iter()
        .find(|record| record.name == name && record.size == size && !still_opens(&record.id))
        .map(|record| record.id.clone())
}

/// Puts a file that starts to play first, keeping where it was left,
/// and caps the list. Without the gate nothing is remembered.
pub fn record_recent(
    records: &[RecentDeviceFile],
    played: RecentDeviceFile,
    previous_id: Option<&str>,
    saves: bool,
) -> Vec<RecentDeviceFile> {
    if !saves {
        return records.to_vec();
    }
    let previous = find_recent(records, &played.id, previous_id);
    let mut next = vec![RecentDeviceFile {
        position: previous.map_or(0.0, |record| record.position),
        duration: previous.and_then(|record| record.duration),
        ..played
    }];
    next.extend(
        records
            .iter()
            .filter(|record| Some(*record) != previous)
            .cloned(),
    );
    next.truncate(MAX_RECENT_FILES);
    next
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResumeDecision {
    /// The page still holds the file; play it from this position.
    Play { position: f64 },
    /// After a reload the file is gone. Picking it again restores the
    /// position its record kept, matched by name and size.
    FileGone { position: Option<f64> },
}

pub fn resume_decision(held: bool, record: Option<&RecentDeviceFile>) -> ResumeDecision {
    let position = record.map(|record| record.position);
    if held {
        ResumeDecision::Play {
            position: position.unwrap_or(0.0),
        }
    } else {
        ResumeDecision::FileGone { position }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder_file(folder: &str, name: &str) -> FolderFile {
        FolderFile {
            name: name.to_owned(),
            folder: folder.to_owned(),
            size: 1,
        }
    }

    fn recent(id: &str, name: &str, size: u64, position: f64) -> RecentDeviceFile {
        RecentDeviceFile {
            id: id.to_owned(),
            name: name.to_owned(),
            size,
            position,
            duration: Some(100.0),
            played_at: 1,
        }
    }

    #[test]
    fn seventeen_playable_thirteen_unplayable_and_subtitles() {
        assert_eq!(PLAYABLE_MEDIA_MIME_TYPES.len(), 17);
        assert_eq!(UNPLAYABLE_MEDIA_EXTENSIONS.len(), 13);
        assert_eq!(
            device_file_kind("Film.MKV"),
            DeviceFileKind::Playable("video/x-matroska")
        );
        assert_eq!(
            device_file_kind("book.m4b"),
            DeviceFileKind::Playable("audio/mp4")
        );
        assert_eq!(device_file_kind("old.avi"), DeviceFileKind::Unplayable);
        assert_eq!(device_file_kind("Film.en.srt"), DeviceFileKind::Subtitle);
        assert_eq!(device_file_kind("notes.txt"), DeviceFileKind::Other);
        assert_eq!(device_file_kind("no-extension"), DeviceFileKind::Other);
        assert_eq!(device_file_kind("dir.name/file"), DeviceFileKind::Other);
        assert!(is_openable_file_name("song.weba"));
        assert!(!is_openable_file_name("song.txt"));
        assert!(picker_accept().starts_with(".aac,"));
        assert!(picker_accept().ends_with(",.ssa"));
    }

    #[test]
    fn route_carries_only_the_id_and_never_shares() {
        let id = "123e4567-e89b-12d3-a456-426614174000";
        assert_eq!(
            device_file_route(id).as_deref(),
            Some("/external-media?url=local:123e4567-e89b-12d3-a456-426614174000")
        );
        assert_eq!(device_file_id("local:abc-1_X"), Some("abc-1_X"));
        // A path, a name or an overlong ID is not an address.
        assert_eq!(device_file_id("local:/home/user/Film.mkv"), None);
        assert_eq!(device_file_id("local:Film.mkv"), None);
        assert_eq!(device_file_address(&"a".repeat(65)), None);
        assert_eq!(
            shareable_route("/external-media?url=local:abc"),
            None,
            "a device file page is never shared or synced"
        );
        // The canonical route percent-encodes the address, and the
        // parser also accepts an encoded key: neither spelling of
        // a device page may become shareable.
        for route in [
            "/external-media?url=local%3Aabc",
            "/external-media?url=local%3aabc-1_X",
            "#/external-media/?%75rl=local%3Aabc",
        ] {
            assert_eq!(shareable_route(route), None, "{route}");
        }
        // An encoded download key strips like the plain one.
        assert_eq!(
            shareable_route("/watch/abc?downloadFile%50ath=/tmp/x&t=3").as_deref(),
            Some("/watch/abc?t=3")
        );
        assert_eq!(
            shareable_route("/watch/abc?downloadId=7&downloadFilePath=/tmp/x&t=3").as_deref(),
            Some("/watch/abc?t=3")
        );
        assert_eq!(shareable_route("/home").as_deref(), Some("/home"));
        assert_eq!(device_file_title("Film.2026.mkv"), "Film.2026");
    }

    #[test]
    fn folder_order_is_folder_then_numeric_name() {
        let selection = select_folder_files([
            folder_file("Season 1/", "Episode 10.mkv"),
            folder_file("Season 1/", "Episode 2.mkv"),
            folder_file("", "Intro.mp4"),
            folder_file("Season 1/", "episode 1.mkv"),
            folder_file("Season 1/", "notes.txt"),
        ]);
        let names: Vec<&str> = selection
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Intro.mp4",
                "episode 1.mkv",
                "Episode 2.mkv",
                "Episode 10.mkv"
            ]
        );
        assert!(!selection.truncated);
        let plan = plan_open(&selection.files);
        assert_eq!(plan.first, Some(0));
        assert_eq!(plan.queued, [1, 2, 3]);
        assert!(plan.unsaved, "queued device files are never persisted");
    }

    #[test]
    fn folder_caps_and_hidden_files() {
        let many = (0..MAX_FOLDER_FILES + 5).map(|n| folder_file("", &format!("{n}.mp4")));
        let selection = select_folder_files(many);
        assert_eq!(selection.files.len(), MAX_FOLDER_FILES);
        assert!(selection.truncated);

        let selection = select_folder_files([
            folder_file("", "._Film.mkv"),
            folder_file("$RECYCLE.BIN/", "Film.mkv"),
            folder_file(".hidden/", "Film.mkv"),
            folder_file("", "Film.mkv"),
            folder_file("", "Film.srt"),
        ]);
        let names: Vec<&str> = selection
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, ["Film.mkv", "Film.srt"]);
        // Explicitly picked, a hidden file still opens.
        assert!(is_openable_file_name("._Film.mkv"));
        assert!(is_hidden_file_name("$recycle.bin"));
    }

    #[test]
    fn subtitle_suffix_matches_the_longest_name() {
        assert_eq!(
            subtitle_suffix("Film.mkv", "Film.en.forced.srt").as_deref(),
            Some("en.forced")
        );
        assert_eq!(
            subtitle_suffix("Part 1.5.mp4", "Part 1.5.srt").as_deref(),
            Some("")
        );
        // Also a suffix of the shorter name; matching picks the longest
        // media name first, so Part 1.5.mp4 wins this subtitle.
        assert_eq!(
            subtitle_suffix("Part 1.mp4", "Part 1.5.srt").as_deref(),
            Some("5")
        );
        assert_eq!(subtitle_suffix("Film.mkv", "Other.srt"), None);
        assert_eq!(subtitle_suffix("Film.mkv", "Film.txt"), None);
    }

    #[test]
    fn recent_gate_cap_and_resume_by_name_and_size() {
        assert!(saves_device_files(true, false));
        assert!(
            !saves_device_files(true, true),
            "incognito remembers nothing"
        );
        assert!(!saves_device_files(false, false));

        let records = vec![recent("old-id", "Film.mkv", 42, 90.0)];
        // After a reload the file is gone; picking it again under a new
        // ID finds its record by name and size and resumes at 90.
        assert_eq!(
            resume_decision(false, records.first()),
            ResumeDecision::FileGone {
                position: Some(90.0)
            }
        );
        let previous = previous_file_id(&records, "new-id", "Film.mkv", 42, |_| false);
        assert_eq!(previous.as_deref(), Some("old-id"));
        // Two files that both still open are not the same file.
        assert_eq!(
            previous_file_id(&records, "new-id", "Film.mkv", 42, |_| true),
            None
        );
        let next = record_recent(
            &records,
            recent("new-id", "Film.mkv", 42, 0.0),
            previous.as_deref(),
            true,
        );
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].id, "new-id");
        assert_eq!(next[0].position, 90.0, "the position moves over");
        assert_eq!(
            resume_decision(true, next.first()),
            ResumeDecision::Play { position: 90.0 }
        );
        // Without the gate the list is untouched.
        assert_eq!(
            record_recent(&records, recent("x", "Other.mkv", 1, 0.0), None, false),
            records
        );

        let full: Vec<RecentDeviceFile> = (0..MAX_RECENT_FILES)
            .map(|n| recent(&format!("id-{n}"), "Film.mkv", 1, 0.0))
            .collect();
        let next = record_recent(&full, recent("new", "New.mkv", 1, 0.0), None, true);
        assert_eq!(next.len(), MAX_RECENT_FILES);
        assert_eq!(next[0].id, "new");
    }
}
