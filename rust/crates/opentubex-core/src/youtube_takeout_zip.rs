//! Pure rules from `src/renderer/helpers/youtube-takeout-zip.js`.
//! Caller owns ZIP streaming/inflation, Blob/File reads and date parsing.
use std::collections::{HashMap, HashSet};
pub const MAX_ENTRY_SIZE: usize = 256 * 1024 * 1024;
pub const SNIFF_SIZE: usize = 64 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryKind {
    Subscriptions,
    History,
    SearchHistory,
    Playlists,
    PlaylistMetadata,
}
pub fn is_candidate(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".csv", ".json", ".opml"]
        .iter()
        .any(|e| lower.ends_with(e))
}
fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}
pub fn is_channel_id(s: &str) -> bool {
    s.len() == 24 && s.starts_with("UC") && s[2..].chars().all(is_id_char)
}
pub fn is_playlist_id(s: &str) -> bool {
    if s == "WL" || s == "LM" {
        return true;
    }
    if let Some(rest) = s.strip_prefix("OLAK5uy_") {
        return !rest.is_empty() && rest.chars().all(is_id_char);
    }
    if let Some(rest) = s.strip_prefix("PL") {
        return rest.len() >= 16 && rest.chars().all(is_id_char);
    }
    ["FL", "LL", "UU"].iter().any(|p| {
        s.strip_prefix(p)
            .is_some_and(|r| r.len() == 22 && r.chars().all(is_id_char))
    })
}
/// Private lists (WL/LL/LM...) cannot be read back as sources.
pub fn is_source_playlist_id(s: &str) -> bool {
    is_playlist_id(s) && !["WL", "LL", "LM"].iter().any(|p| s.starts_with(p))
}
pub fn get_playlist_name(filename: &str) -> String {
    let lower = filename.to_lowercase();
    if lower.ends_with("-videos.csv") {
        filename[..filename.len() - 11].to_string()
    } else if lower.ends_with(".csv") {
        filename[..filename.len() - 4].to_string()
    } else {
        filename.to_string()
    }
}
/// CSV records with quoted commas/quotes/newlines; None on malformed quotes.
/// With `partial`, only completed records return.
pub fn parse_csv_records(content: &str, partial: bool) -> Option<Vec<Vec<String>>> {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    let chars: Vec<char> = text.chars().collect();
    let (mut records, mut record, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut closed) = (false, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    field.push('"');
                    i += 1;
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                field.push(c);
            }
        } else if c == ',' || c == '\n' || c == '\r' {
            record.push(std::mem::take(&mut field));
            closed = false;
            if c != ',' {
                records.push(std::mem::take(&mut record));
                if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                    i += 1;
                }
            }
        } else if c == '"' && field.is_empty() && !closed {
            quoted = true;
        } else if c == '"' || closed {
            return None;
        } else {
            field.push(c);
        }
        i += 1;
    }
    if partial {
        return Some(records);
    }
    if quoted {
        return None;
    }
    if !field.is_empty() || !record.is_empty() || closed {
        record.push(field);
        records.push(record);
    }
    Some(records)
}
/// Classify OPML/JSON heads; CSV classification needs the row rules below.
pub fn sniff_non_csv(path: &str, head: &str) -> Option<EntryKind> {
    let text = head.strip_prefix('\u{feff}').unwrap_or(head);
    let lower = path.to_lowercase();
    if lower.ends_with(".opml") {
        let has_tag =
            text.to_lowercase().contains("<opml ") || text.to_lowercase().contains("<opml>");
        return if has_tag && text.contains("channel_id") {
            Some(EntryKind::Subscriptions)
        } else {
            None
        };
    }
    if lower.ends_with(".json") {
        if !text.trim_start().starts_with('[') {
            return None;
        }
        if text.contains("\"resourceId\"") && text.contains("\"channelId\"") {
            return Some(EntryKind::Subscriptions);
        }
        let watch = text.contains("https://www.youtube.com/watch?v");
        let search = text.contains("https://www.youtube.com/results?search_query");
        return match (watch, search) {
            (true, false) => Some(EntryKind::History),
            (false, true) => Some(EntryKind::SearchHistory),
            _ => None,
        };
    }
    None
}
/// Playlist video row: 11-char id, comma, timestamp text (caller parses date).
pub fn parse_playlist_video_row(row: &str) -> Option<(String, String)> {
    let row = row.trim_start();
    let (id, rest) = if let Some(r) = row.strip_prefix('"') {
        let end = r.find('"')?;
        (&r[..end], r[end + 1..].strip_prefix(',')?)
    } else {
        let end = row.find(',')?;
        (&row[..end], &row[end + 1..])
    };
    if id.len() != 11 || !id.chars().all(is_id_char) {
        return None;
    }
    let time = rest
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(rest);
    if time.is_empty() || time.contains(',') {
        return None;
    }
    Some((id.to_string(), time.to_string()))
}
pub fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if "<>:\"'/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}
/// Number duplicate playlist names, skipping reserved/allocated suffixes.
pub fn name_imported_playlists(names: &[String]) -> Vec<String> {
    let reserved: HashSet<String> = names.iter().map(|n| n.trim().to_string()).collect();
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut allocated: HashSet<String> = HashSet::new();
    names
        .iter()
        .map(|raw| {
            let name = raw.trim().to_string();
            let out = match next.get(&name) {
                None => name.clone(),
                Some(&start) => {
                    let mut suffix = start;
                    while reserved.contains(&format!("{name} ({suffix})"))
                        || allocated.contains(&format!("{name} ({suffix})"))
                    {
                        suffix += 1;
                    }
                    next.insert(name.clone(), suffix + 1);
                    format!("{name} ({suffix})")
                }
            };
            next.entry(name).or_insert(2);
            allocated.insert(out.clone());
            out
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids() {
        assert!(is_channel_id("UC1234567890123456789012"));
        assert!(!is_channel_id("UCshort"));
        assert!(is_playlist_id("WL"));
        assert!(!is_source_playlist_id("WL"));
        assert!(is_source_playlist_id("PL1234567890123456"));
    }
    #[test]
    fn csv() {
        assert_eq!(
            parse_csv_records("a,\"b,c\"\n1,2", false).unwrap(),
            vec![vec!["a", "b,c"], vec!["1", "2"]]
        );
        assert_eq!(parse_csv_records("\"open", false), None);
        assert_eq!(parse_csv_records("a,b\npartial", true).unwrap().len(), 1);
    }
    #[test]
    fn sniff_and_names() {
        assert_eq!(
            sniff_non_csv(
                "x.json",
                "[{\"titleUrl\": \"https://www.youtube.com/watch?v=1\"}]"
            ),
            Some(EntryKind::History)
        );
        assert_eq!(get_playlist_name("Mix-videos.csv"), "Mix");
        assert_eq!(
            name_imported_playlists(&["A".into(), "A".into(), "A (2)".into()]),
            vec!["A", "A (3)", "A (2)"]
        );
    }
    #[test]
    fn rows() {
        assert_eq!(
            parse_playlist_video_row("12345678901,2024-01-01")
                .unwrap()
                .0,
            "12345678901"
        );
        assert_eq!(parse_playlist_video_row("short,2024"), None);
        assert_eq!(sanitize_filename("a/b:c"), "a_b_c");
    }
}
