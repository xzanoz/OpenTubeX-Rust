//! Port of the pure menu logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SeekHistoryMenu.js`.
//!
//! The caller owns Shaka, Vue, and the DOM: it builds one button per
//! [`MenuRow`], refreshes the left-at labels with its relative-time
//! formatter, emits `seekHistorySelect` with [`click_position`] on a row
//! click, forgets the video's history on [`MenuClick::Forget`], and
//! applies [`visibility`] to the menu button. Timestamps are
//! formatted by the caller (`formatDurationAsTimestamp`) and passed in
//! aligned with the entries.

/// The button classes, in the order the original adds them.
pub const BUTTON_CLASSES: &[&str] = &["seek-history-button", "shaka-tooltip-status"];
/// The menu class.
pub const MENU_CLASS: &str = "seek-history-menu";
/// The row class; a click resolves through the closest element with it.
pub const ENTRY_CLASS: &str = "seek-history-entry";
/// The left-at label class.
pub const LEFT_AT_CLASS: &str = "seek-history-left-at";
/// The chosen row's label and checkmark class.
pub const CHOSEN_CLASS: &str = "shaka-chosen-item";
/// The class toggled on the button to hide it.
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// The event dispatched on a row click, with the position as its detail.
pub const SELECT_EVENT: &str = "seekHistorySelect";
/// The icon that follows the selected icon pack.
pub const ICON_NAME: &str = "clock-rotate-left";
/// The icon's rendered size and viewBox.
pub const ICON_SIZE: u32 = 24;
pub const ICON_VIEW_BOX: &str = "0 0 24 24";
/// The i18n key for the menu label.
pub const LABEL_KEY: &str = "Video.Player.Seek History.Seek History";
/// The i18n key for the position-count status, pluralized by the count.
pub const POSITIONS_KEY: &str = "Video.Player.Seek History.Positions";
/// The forget button's classes, in the order the original adds them.
pub const FORGET_BUTTON_CLASSES: &[&str] = &["seek-history-forget", "ft-submenu-header-action"];
/// The forget button's icon.
pub const FORGET_ICON_NAME: &str = "trash";
/// The i18n key for the forget button's label.
pub const FORGET_LABEL_KEY: &str = "Video.Player.Seek History.Forget";
/// The class of the one element wrapping the entry rows.
pub const ENTRIES_CLASS: &str = "seek-history-entries";

/// One seek-history entry: where the viewer was, and when they left it
/// (epoch milliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub position: f64,
    pub left_at: f64,
}

/// A chapter the position label can name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chapter<'a> {
    pub title: &'a str,
    pub start_seconds: f64,
}

/// One menu row, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuRow {
    /// The entry's index in the history, before the newest-first reversal.
    pub entry_index: usize,
    pub position: f64,
    /// `String(position)`, as stored in the row's dataset.
    pub position_dataset: String,
    /// `String(leftAt)`, as stored in the left-at label's dataset.
    pub left_at_dataset: String,
    pub label: String,
    /// The current entry: chosen class, `aria-selected`, and the checkmark.
    pub chosen: bool,
}

/// JavaScript's `String(number)` for the values a dataset holds: integers
/// without a fraction, `NaN`, and the infinities spelled out. Rust's
/// shortest-round-trip formatting matches for ordinary magnitudes; very
/// large or small numbers use exponent notation in JavaScript where Rust
/// prints them in full.
pub fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
    } else if value == 0.0 {
        // String(-0) is "0".
        "0".to_string()
    } else {
        format!("{value}")
    }
}

/// JavaScript's `Number(text)`, as applied to a row's dataset position on
/// click: blank is 0, surrounding whitespace is trimmed, `0x`/`0b`/`0o`
/// prefixes and `Infinity` parse, and anything else unparsable is `NaN`.
pub fn click_position(dataset: &str) -> f64 {
    let text = dataset.trim();
    if text.is_empty() {
        return 0.0;
    }
    match text {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(digits) = text.strip_prefix(prefix) {
            return i64::from_str_radix(digits, radix).map_or(f64::NAN, |value| value as f64);
        }
    }
    text.parse::<f64>().unwrap_or(f64::NAN)
}

/// The last chapter that starts at or before `position`, as `findLast`
/// picks it. A `NaN` position or start never matches.
pub fn chapter_at<'a>(chapters: &[Chapter<'a>], position: f64) -> Option<Chapter<'a>> {
    chapters
        .iter()
        .rev()
        .find(|chapter| chapter.start_seconds <= position)
        .copied()
}

/// A position label: the timestamp, plus the chapter title when there is
/// a chapter with a non-empty title.
pub fn format_position(timestamp: &str, chapter: Option<Chapter<'_>>) -> String {
    match chapter {
        Some(chapter) if !chapter.title.is_empty() => {
            format!("{timestamp} \u{b7} {}", chapter.title)
        }
        _ => timestamp.to_string(),
    }
}

/// Builds the menu rows, newest first, as the most recent place is the
/// likeliest to return to. `timestamps` aligns with `entries`; a missing
/// timestamp leaves the label to the chapter alone. `index` is the
/// history's current entry index, which may point outside the entries.
pub fn menu_rows(
    entries: &[Entry],
    index: usize,
    chapters: &[Chapter<'_>],
    timestamps: &[&str],
) -> Vec<MenuRow> {
    entries
        .iter()
        .enumerate()
        .rev()
        .map(|(entry_index, entry)| MenuRow {
            entry_index,
            position: entry.position,
            position_dataset: js_number_string(entry.position),
            left_at_dataset: js_number_string(entry.left_at),
            label: format_position(
                timestamps.get(entry_index).copied().unwrap_or_default(),
                chapter_at(chapters, entry.position),
            ),
            chosen: entry_index == index,
        })
        .collect()
}

/// The position count for the status text and the button's `shaka-status`
/// attribute.
pub fn status_count(entries_len: usize) -> usize {
    entries_len
}

/// Whether rebuilding the rows should clamp the overflow menu's scroll:
/// the submenu is open and the history shrank.
pub fn clamp_after_rebuild(submenu_open: bool, entries_len: usize, previous_count: usize) -> bool {
    submenu_open && entries_len < previous_count
}

/// The menu button's visibility after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visibility {
    pub hidden: bool,
    /// Clamp the overflow menu's scroll: only an empty history hides the
    /// entry while the menu shows it, so a submenu opening does not clamp.
    pub clamp_scroll: bool,
}

/// The forget button hides when no entries are listed: removing the video
/// from the watch history can empty the open list.
pub fn forget_button_hidden(listed_len: usize) -> bool {
    listed_len == 0
}

/// What a click in the menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuClick {
    Select(f64),
    Forget,
    None,
}

/// Resolves a menu click: an entry row wins, else the forget button.
pub fn menu_click(entry_dataset: Option<&str>, forget_clicked: bool) -> MenuClick {
    match entry_dataset {
        Some(dataset) => MenuClick::Select(click_position(dataset)),
        None if forget_clicked => MenuClick::Forget,
        None => MenuClick::None,
    }
}

/// Whether hiding the menu button must move focus to the first visible
/// button of the parent menu: only when it held the focus and the empty
/// history, not the opening submenu, hid it.
pub fn focus_fallback_needed(
    entries_len: usize,
    submenu_open: bool,
    was_hidden: bool,
    had_focus: bool,
) -> bool {
    let visibility = visibility(entries_len, submenu_open, was_hidden);
    visibility.hidden && !was_hidden && !submenu_open && had_focus
}

/// The button hides when the history is empty or its submenu is open.
pub fn visibility(entries_len: usize, submenu_open: bool, was_hidden: bool) -> Visibility {
    let hidden = entries_len == 0 || submenu_open;
    Visibility {
        hidden,
        clamp_scroll: hidden && !was_hidden && !submenu_open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                position: 10.0,
                left_at: 1_700_000_000_000.0,
            },
            Entry {
                position: 95.5,
                left_at: 1_700_000_060_000.0,
            },
            Entry {
                position: 30.0,
                left_at: 1_700_000_120_000.0,
            },
        ]
    }

    #[test]
    fn rows_are_newest_first_with_chosen_marked() {
        let chapters = [
            Chapter {
                title: "Intro",
                start_seconds: 0.0,
            },
            Chapter {
                title: "Main",
                start_seconds: 60.0,
            },
        ];
        let rows = menu_rows(&entries(), 1, &chapters, &["0:10", "1:35", "0:30"]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].entry_index, 2);
        assert_eq!(rows[0].label, "0:30 \u{b7} Intro");
        assert!(!rows[0].chosen);
        assert_eq!(rows[1].label, "1:35 \u{b7} Main");
        assert!(rows[1].chosen);
        assert_eq!(rows[1].position_dataset, "95.5");
        assert_eq!(rows[2].left_at_dataset, "1700000000000");
    }

    #[test]
    fn chapter_edges() {
        let chapters = [
            Chapter {
                title: "",
                start_seconds: 0.0,
            },
            Chapter {
                title: "Later",
                start_seconds: 60.0,
            },
            Chapter {
                title: "Same start",
                start_seconds: 60.0,
            },
        ];
        assert_eq!(
            chapter_at(&chapters, 60.0).map(|c| c.title),
            Some("Same start")
        );
        assert_eq!(format_position("0:05", chapter_at(&chapters, 5.0)), "0:05");
        assert_eq!(
            format_position("1:00", chapter_at(&chapters, f64::NAN)),
            "1:00"
        );
        assert_eq!(chapter_at(&[], 10.0), None);
        assert_eq!(format_position("0:10", None), "0:10");
    }

    #[test]
    fn index_outside_entries_marks_nothing() {
        let rows = menu_rows(&entries(), 99, &[], &["0:10", "1:35", "0:30"]);
        assert!(rows.iter().all(|row| !row.chosen));
        assert!(menu_rows(&[], 0, &[], &[]).is_empty());
        assert_eq!(status_count(3), 3);
    }

    #[test]
    fn js_number_strings() {
        assert_eq!(js_number_string(0.0), "0");
        assert_eq!(js_number_string(-0.0), "0");
        assert_eq!(js_number_string(f64::NAN), "NaN");
        assert_eq!(js_number_string(f64::INFINITY), "Infinity");
        assert_eq!(js_number_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(js_number_string(95.5), "95.5");
    }

    #[test]
    fn click_positions_parse_like_number() {
        assert_eq!(click_position("95.5"), 95.5);
        assert_eq!(click_position(""), 0.0);
        assert_eq!(click_position("  12 "), 12.0);
        assert_eq!(click_position("0x10"), 16.0);
        assert_eq!(click_position("Infinity"), f64::INFINITY);
        assert!(click_position("abc").is_nan());
        assert!(click_position("1,5").is_nan());
    }

    #[test]
    fn visibility_and_clamping() {
        assert_eq!(
            visibility(0, false, false),
            Visibility {
                hidden: true,
                clamp_scroll: true
            }
        );
        assert_eq!(
            visibility(0, false, true),
            Visibility {
                hidden: true,
                clamp_scroll: false
            }
        );
        assert_eq!(
            visibility(3, true, false),
            Visibility {
                hidden: true,
                clamp_scroll: false
            }
        );
        assert_eq!(
            visibility(3, false, true),
            Visibility {
                hidden: false,
                clamp_scroll: false
            }
        );
        assert!(clamp_after_rebuild(true, 2, 3));
        assert!(!clamp_after_rebuild(true, 3, 3));
        assert!(!clamp_after_rebuild(false, 2, 3));
    }

    #[test]
    fn forget_button_and_clicks() {
        assert!(forget_button_hidden(0));
        assert!(!forget_button_hidden(1));

        assert_eq!(menu_click(Some("95.5"), false), MenuClick::Select(95.5));
        // An entry row wins over the forget button.
        assert_eq!(menu_click(Some("95.5"), true), MenuClick::Select(95.5));
        assert_eq!(menu_click(None, true), MenuClick::Forget);
        assert_eq!(menu_click(None, false), MenuClick::None);
    }

    #[test]
    fn focus_fallback_only_when_empty_history_hides_focused_button() {
        assert!(focus_fallback_needed(0, false, false, true));
        assert!(!focus_fallback_needed(0, false, false, false));
        assert!(!focus_fallback_needed(0, true, false, true));
        assert!(!focus_fallback_needed(0, false, true, true));
        assert!(!focus_fallback_needed(3, false, false, true));
    }
}
