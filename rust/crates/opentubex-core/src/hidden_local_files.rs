//! Keputusan murni file lokal tersembunyi (upstream 8ce9643e8c).
//!
//! Folder yang dibuka tidak mengantrekan file tersembunyi, file `._`
//! yang ditinggalkan macOS di drive lain, dan tempat sampah. File yang
//! dipilih sendiri tetap dibuka. Nama file berkolon dibuka dari baris
//! perintah, subtitle cocok untuk nama berhuruf İ, dan error baca yang
//! datang terlambat ditelan. Pemanggil yang membaca folder dan file-nya.

/// Batas entri yang dikunjungi pencarian folder, seperti satu disk penuh.
pub const MAX_VISITED_ENTRIES: usize = 200_000;

/// Ekstensi file subtitle lokal.
pub const LOCAL_SUBTITLE_EXTENSIONS: [&str; 4] = ["srt", "vtt", "ass", "ssa"];

/// Apakah folder yang dibuka meninggalkan file atau folder ini, seperti
/// file `._` yang ditambah macOS di drive lain, yang namanya seperti
/// media, dan tempat sampah. Cermin `isHiddenFileName` localFiles.js.
pub fn is_hidden_file_name(name: &str) -> bool {
    name.starts_with('.') || name.to_uppercase() == "$RECYCLE.BIN"
}

fn extension(name: &str) -> String {
    // Cermin /\.([^./\\]+)$/: segmen sesudah titik terakhir, tanpa pemisah.
    match name.rfind('.') {
        Some(dot) if dot + 1 < name.len() => {
            let tail = &name[dot + 1..];
            if tail.contains(['/', '\\']) {
                String::new()
            } else {
                tail.to_lowercase()
            }
        }
        _ => String::new(),
    }
}

/// Apakah nama ini file subtitle lokal.
pub fn is_local_subtitle_file_name(name: &str) -> bool {
    LOCAL_SUBTITLE_EXTENSIONS.contains(&extension(name).as_str())
}

/// Yang ditambahkan file subtitle ke nama file medianya, seperti
/// `en.forced` untuk `Film.en.forced.srt` di samping `Film.mkv`.
/// `None` untuk subtitle file lain. Cermin `getSubtitleSuffix`: titik
/// yang menandai akhir nama, panjangnya bisa berbeda di huruf kecil,
/// seperti İ yang jadi dua karakter.
pub fn subtitle_suffix(media_name: &str, subtitle_name: &str) -> Option<String> {
    if !is_local_subtitle_file_name(subtitle_name) {
        return None;
    }
    // Buang ekstensi media: /\.[^.]+$/ hanya bila ada isi sesudah titik.
    let media = match media_name.rfind('.') {
        Some(dot) if dot + 1 < media_name.len() && !media_name[dot + 1..].contains('.') => {
            &media_name[..dot]
        }
        _ => media_name,
    };
    let parts: Vec<&str> = subtitle_name.split('.').collect();
    let parts = &parts[..parts.len() - 1];
    let end = media.split('.').count();
    let head = parts
        .iter()
        .take(end)
        .copied()
        .collect::<Vec<_>>()
        .join(".");
    if head.to_lowercase() != media.to_lowercase() {
        return None;
    }
    Some(
        parts
            .iter()
            .skip(end)
            .copied()
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// Jenis entri di folder yang dibuka.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderEntryKind {
    File,
    Directory,
    /// Link dan jenis lain ditinggalkan, pencarian tetap di folder itu.
    Other,
}

/// Nasib satu entri folder yang dibuka.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderEntryDecision {
    /// Batas kunjungan tercapai; pencarian berhenti.
    Stop,
    /// Tersembunyi; file dilewati, folder dengan seluruh isinya.
    SkipHidden,
    /// Folder dibaca sesudah folder yang sedang dibaca.
    Descend,
    /// File diserahkan ke pemanggil.
    YieldFile,
    /// Link dan jenis lain ditinggalkan.
    Ignore,
}

/// Satu langkah `walkFolder` desktop dan `DocumentFolder` Android:
/// penghitung kunjungan naik sebelum entri tersembunyi dilewati, jadi
/// folder tersembunyi ikut memakan batas walau isinya tidak dibaca.
/// Mengembalikan penghitung baru dan keputusan entri ini.
pub fn visit_folder_entry(
    visited: usize,
    name: &str,
    kind: FolderEntryKind,
) -> (usize, FolderEntryDecision) {
    let visited = visited + 1;
    if visited > MAX_VISITED_ENTRIES {
        return (visited, FolderEntryDecision::Stop);
    }
    if is_hidden_file_name(name) {
        return (visited, FolderEntryDecision::SkipHidden);
    }
    let decision = match kind {
        FolderEntryKind::Directory => FolderEntryDecision::Descend,
        FolderEntryKind::File => FolderEntryDecision::YieldFile,
        FolderEntryKind::Other => FolderEntryDecision::Ignore,
    };
    (visited, decision)
}

/// Entri yang dipilih atau dijatuhkan sendiri tidak pernah disaring
/// nama tersembunyi: file tersembunyi tetap dibuka, dan folder
/// tersembunyi yang dipilih tetap dibaca isinya (anaknya yang
/// tersembunyi tetap dilewati `visit_folder_entry`).
pub fn explicit_entry_decision(kind: FolderEntryKind) -> FolderEntryDecision {
    match kind {
        FolderEntryKind::Directory => FolderEntryDecision::Descend,
        FolderEntryKind::File => FolderEntryDecision::YieldFile,
        FolderEntryKind::Other => FolderEntryDecision::Ignore,
    }
}

/// Anak folder yang dijatuhkan di browser: yang tersembunyi tidak
/// ikut antre, folder tersembunyi tidak dibaca isinya.
pub fn dropped_child_kept(name: &str) -> bool {
    !is_hidden_file_name(name)
}

/// File dari pemilih folder browser (`webkitRelativePath`): path
/// diawali folder yang dipilih dan kosong untuk file yang dipilih
/// sendiri, jadi segmen pertama tidak diperiksa dan file tersembunyi
/// yang dipilih sendiri tetap dibuka.
pub fn picked_relative_path_kept(webkit_relative_path: &str) -> bool {
    !webkit_relative_path
        .split('/')
        .skip(1)
        .any(is_hidden_file_name)
}

/// Nasib satu argumen baris perintah sebelum cek nama media.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliArgDecision {
    /// Bendera, diawali `-`.
    Flag,
    /// Alamat `file:`, pemanggil mengubahnya jadi path.
    FileUrl,
    /// Tautan, bukan file; tautan bisa berakhir seperti file media.
    Link,
    /// Path file, termasuk nama berkolon dan path Windows berhuruf drive.
    Path,
}

/// Cermin regex skema `getFileArgs` openedFiles.js yang dipersempit:
/// `^(?:[a-z][a-z\d+.-]+://|(?:opentubex|freetube|https?):)` tanpa
/// peduli huruf besar. Huruf drive satu huruf, dan nama file bisa
/// berkolon, jadi `Part: one.mkv` dan `C://film.mkv` adalah path.
pub fn cli_arg_decision(arg: &str) -> CliArgDecision {
    if arg.starts_with('-') {
        return CliArgDecision::Flag;
    }
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("file:") {
        return CliArgDecision::FileUrl;
    }
    if ["opentubex:", "freetube:", "http:", "https:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return CliArgDecision::Link;
    }
    // Skema umum hanya tautan bila diikuti `://`, dan skemanya lebih
    // dari satu huruf supaya huruf drive Windows tidak kena.
    if let Some(colon) = lower.find(':') {
        let scheme = &lower[..colon];
        let scheme_ok = scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
        if scheme_ok && lower[colon..].starts_with("://") {
            return CliArgDecision::Link;
        }
    }
    CliArgDecision::Path
}

/// Nasib bacaan detail file yang kalah balapan dari batas waktu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateDetailsAction {
    /// Detail datang sebelum batas waktu; tidak ada yang terlambat.
    Nothing,
    /// Masih membaca; tunggu hasil terlambatnya.
    Wait,
    /// Hasil terlambat datang; lepaskan file yang dibukanya.
    Release,
    /// Bacaan terlambat gagal; errornya ditelan, bukan penolakan liar.
    SwallowError,
}

/// Cermin `reading.then(late => late.release(), () => {})`
/// describeLocalFile: sesudah batas waktu, hasil terlambat dilepas
/// dan error terlambat ditelan.
pub fn late_details_action(timed_out: bool, late_succeeded: Option<bool>) -> LateDetailsAction {
    if !timed_out {
        return LateDetailsAction::Nothing;
    }
    match late_succeeded {
        None => LateDetailsAction::Wait,
        Some(true) => LateDetailsAction::Release,
        Some(false) => LateDetailsAction::SwallowError,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_names_are_dot_prefixed_or_the_recycle_bin() {
        for name in [
            ".hidden.mkv",
            "._trailer.mp4",
            ".Trashes",
            "$RECYCLE.BIN",
            "$recycle.bin",
        ] {
            assert!(is_hidden_file_name(name), "{name}");
        }
        for name in [
            "trailer.mp4",
            "Season 1",
            "$RECYCLE.BIN.mkv",
            "a.hidden.mkv",
        ] {
            assert!(!is_hidden_file_name(name), "{name}");
        }
    }

    #[test]
    fn a_folder_opens_the_media_files_in_it_without_the_hidden_ones() {
        // Cermin tes upstream local-file-registry: folder dibuka berisi
        // Season 1/Episode 1.mp4, Season 1/cover.jpg, trailer.mp4,
        // ._trailer.mp4, dan .Trashes/501/deleted.mp4.
        let tree: &[(&str, &[(&str, FolderEntryKind)])] = &[
            (
                "",
                &[
                    ("Season 1", FolderEntryKind::Directory),
                    ("trailer.mp4", FolderEntryKind::File),
                    ("._trailer.mp4", FolderEntryKind::File),
                    (".Trashes", FolderEntryKind::Directory),
                ],
            ),
            (
                "Season 1/",
                &[
                    ("Episode 1.mp4", FolderEntryKind::File),
                    ("cover.jpg", FolderEntryKind::File),
                ],
            ),
            // Tidak pernah dibaca: .Trashes dilewati dengan seluruh isinya.
            (".Trashes/", &[("501", FolderEntryKind::Directory)]),
        ];
        let mut visited = 0;
        let mut folders = vec!["".to_string()];
        let mut yielded = Vec::new();
        while let Some(folder) = folders.first().cloned() {
            folders.remove(0);
            let entries = tree.iter().find(|(path, _)| *path == folder).unwrap().1;
            for (name, kind) in entries {
                let (count, decision) = visit_folder_entry(visited, name, *kind);
                visited = count;
                match decision {
                    FolderEntryDecision::Descend => folders.push(format!("{folder}{name}/")),
                    FolderEntryDecision::YieldFile => yielded.push(format!("{folder}{name}")),
                    _ => {}
                }
            }
        }
        yielded.sort();
        assert_eq!(
            yielded,
            [
                "Season 1/Episode 1.mp4",
                "Season 1/cover.jpg",
                "trailer.mp4"
            ]
        );
        // Empat entri akar dan dua entri Season 1; .Trashes ikut dihitung
        // sebelum dilewati, isinya tidak.
        assert_eq!(visited, 6);
    }

    #[test]
    fn visited_counts_hidden_entries_before_the_cap_stops_the_search() {
        let (visited, decision) = visit_folder_entry(
            MAX_VISITED_ENTRIES - 1,
            ".hidden.mkv",
            FolderEntryKind::File,
        );
        assert_eq!(visited, MAX_VISITED_ENTRIES);
        assert_eq!(decision, FolderEntryDecision::SkipHidden);
        let (visited, decision) =
            visit_folder_entry(MAX_VISITED_ENTRIES, "trailer.mp4", FolderEntryKind::File);
        assert_eq!(visited, MAX_VISITED_ENTRIES + 1);
        assert_eq!(decision, FolderEntryDecision::Stop);
    }

    #[test]
    fn explicitly_chosen_hidden_files_and_folders_still_open() {
        assert_eq!(
            explicit_entry_decision(FolderEntryKind::File),
            FolderEntryDecision::YieldFile
        );
        assert_eq!(
            explicit_entry_decision(FolderEntryKind::Directory),
            FolderEntryDecision::Descend
        );
        // File dipilih sendiri: path relatif kosong, nama tersembunyi lolos.
        assert!(picked_relative_path_kept(""));
        // Folder yang dipilih tersembunyi: segmen pertama tidak diperiksa.
        assert!(picked_relative_path_kept(".films/trailer.mp4"));
        assert!(picked_relative_path_kept("films/Season 1/Episode 1.mp4"));
        assert!(!picked_relative_path_kept("films/._trailer.mp4"));
        assert!(!picked_relative_path_kept("films/.Trashes/501/deleted.mp4"));
        assert!(!picked_relative_path_kept("films/$RECYCLE.BIN/deleted.mp4"));
        assert!(!dropped_child_kept("._trailer.mp4"));
        assert!(dropped_child_kept("trailer.mp4"));
    }

    #[test]
    fn subtitles_match_by_their_dots_including_izmir() {
        // Cermin tes upstream: Part 1.mkv dengan part 1.srt dan
        // Part 1.de.forced.ass; Part 1.5.txt, Part 10.srt, other.srt bukan.
        assert_eq!(
            subtitle_suffix("Part 1.mkv", "part 1.srt").as_deref(),
            Some("")
        );
        assert_eq!(
            subtitle_suffix("Part 1.mkv", "Part 1.de.forced.ass").as_deref(),
            Some("de.forced")
        );
        assert_eq!(subtitle_suffix("Part 1.mkv", "Part 1.5.txt"), None);
        assert_eq!(subtitle_suffix("Part 1.mkv", "Part 10.srt"), None);
        assert_eq!(subtitle_suffix("Part 1.mkv", "other.srt"), None);
        assert_eq!(
            subtitle_suffix("Film.mkv", "Film.en.forced.srt").as_deref(),
            Some("en.forced")
        );
        // İ berubah panjang di huruf kecil; segmen titik yang menentukan.
        assert_eq!(
            subtitle_suffix("İzmir.mkv", "İzmir.tr.srt").as_deref(),
            Some("tr")
        );
        // Bentuk terurai: I + titik gabung, sama sesudah huruf kecil.
        assert_eq!(
            subtitle_suffix("İzmir.mkv", "I\u{307}zmir.tr.srt").as_deref(),
            Some("tr")
        );
        assert_eq!(subtitle_suffix("İzmir.mkv", "Izmir.tr.srt"), None);
    }

    #[test]
    fn only_links_among_the_arguments_are_not_files() {
        // Cermin tes upstream opened-files.
        for arg in [
            "/media/clip.mkv",
            "relative.mp3",
            "Part: one.mkv",
            "C://film.mkv",
            "C:\\film.mkv",
            "custom:film.mkv",
        ] {
            assert_eq!(cli_arg_decision(arg), CliArgDecision::Path, "{arg}");
        }
        for arg in [
            "https://example.com/clip.mp4",
            "opentubex://https://example.com/clip.mp4",
            "opentubex:https://example.com/clip.mp4",
            "freetube:clip.mkv",
            "custom://example.com/clip.mkv",
        ] {
            assert_eq!(cli_arg_decision(arg), CliArgDecision::Link, "{arg}");
        }
        assert_eq!(
            cli_arg_decision("file:///media/two%20words.mp4"),
            CliArgDecision::FileUrl
        );
        assert_eq!(
            cli_arg_decision("--flag=/media/flag.mp4"),
            CliArgDecision::Flag
        );
    }

    #[test]
    fn a_late_read_error_is_swallowed_and_a_late_result_released() {
        assert_eq!(late_details_action(false, None), LateDetailsAction::Nothing);
        assert_eq!(
            late_details_action(false, Some(false)),
            LateDetailsAction::Nothing
        );
        assert_eq!(late_details_action(true, None), LateDetailsAction::Wait);
        assert_eq!(
            late_details_action(true, Some(true)),
            LateDetailsAction::Release
        );
        assert_eq!(
            late_details_action(true, Some(false)),
            LateDetailsAction::SwallowError
        );
    }
}
