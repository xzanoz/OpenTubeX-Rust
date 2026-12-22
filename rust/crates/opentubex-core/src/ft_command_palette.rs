//! Port of the pure grouping, windowing, and selection logic in
//! `src/renderer/components/FtCommandPalette/FtCommandPalette.vue`
//! (`groupCommands`, `displayedCommands`, `renderStart`/`renderEnd`,
//! `isSameCommand`, the selection-preserving watcher arithmetic,
//! `revealSelection`, `optionId`, `hasUsableIconUrl`, `moveSelection`,
//! `moveSelectionByPage`, and the `updateWindow` start calculation).
//! The fuzzy matching itself lives in `helpers/commandPalette.js`, already
//! ported as `command_palette.rs`.
//!
//! Caller boundary: Vue reactivity, DOM measurement and scrolling, timers,
//! i18n, and command execution stay in the caller; this module only
//! computes groups, indexes, and ids from values the caller measured.

/// `RESULT_WINDOW`: how many results render at once.
pub const RESULT_WINDOW: i64 = 100;
/// `RESULT_OVERSCAN_PX`: how close the viewport may come to the window's
/// end before it moves.
pub const RESULT_OVERSCAN_PX: i64 = 200;

/// The identity fields `isSameCommand` and `optionId` read.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandIdentity<'a> {
    pub id: &'a str,
    /// JavaScript `command.localVideo`; `Some(true)` is the only value that
    /// counts as a local video on the *other* command (strict `=== true`),
    /// while any truthy value counts on the first command. `None` models
    /// absent/falsy.
    pub local_video: Option<bool>,
    pub local_video_key: Option<&'a str>,
}

/// `groupCommands`: groups by name in first-appearance order; a later
/// command joins its earlier group even when other groups intervened.
pub fn group_commands<'a, T>(
    commands: &'a [T],
    group_of: impl Fn(&T) -> &'a str,
) -> Vec<(&'a str, Vec<&'a T>)> {
    let mut groups: Vec<(&str, Vec<&T>)> = Vec::new();
    for command in commands {
        let name = group_of(command);
        match groups
            .iter_mut()
            .find(|(group_name, _)| *group_name == name)
        {
            Some((_, members)) => members.push(command),
            None => groups.push((name, vec![command])),
        }
    }
    groups
}

/// `displayedCommands`: the grouped commands flattened back out, so display
/// order is group order, not the original match order.
pub fn displayed_commands<'a, T>(
    commands: &'a [T],
    group_of: impl Fn(&T) -> &'a str,
) -> Vec<&'a T> {
    group_commands(commands, group_of)
        .into_iter()
        .flat_map(|(_, members)| members)
        .collect()
}

/// `renderStart`: `Math.max(0, Math.min(windowStart, length - RESULT_WINDOW))`.
pub fn render_start(window_start: i64, length: i64) -> i64 {
    0.max(window_start.min(length - RESULT_WINDOW))
}

/// `renderEnd`: `Math.min(length, renderStart + RESULT_WINDOW)`.
pub fn render_end(length: i64, start: i64) -> i64 {
    length.min(start + RESULT_WINDOW)
}

/// The `nextStart` arithmetic in `updateWindow`: centre the window on the
/// anchor row, clamped to the list. `rows_in_view` is
/// `Math.ceil(viewportHeight / rowExtent)`, measured by the caller.
pub fn next_window_start(length: i64, anchor_index: i64, rows_in_view: i64) -> i64 {
    // JavaScript Math.floor of a possibly negative quotient.
    let half = (RESULT_WINDOW - rows_in_view).div_euclid(2);
    0.max((length - RESULT_WINDOW).min(anchor_index - half))
}

/// `revealSelection`'s window adjustment: the new `windowStart`, or `None`
/// when the selection is already inside the rendered window.
pub fn reveal_window_start(index: i64, start: i64, end: i64) -> Option<i64> {
    if index < start {
        Some(index)
    } else if index >= end {
        Some(index - RESULT_WINDOW + 1)
    } else {
        None
    }
}

/// `isSameCommand`: local videos compare by their positional key (and the
/// other command must strictly be a local video), everything else by id.
pub fn is_same_command(command: &CommandIdentity, other: &CommandIdentity) -> bool {
    if command.local_video == Some(true) {
        other.local_video == Some(true) && command.local_video_key == other.local_video_key
    } else {
        command.id == other.id
    }
}

/// The same-query branch of the `[query, displayedCommands]` watcher: keep
/// the selected command when results change under it, else keep its
/// position clamped into the new list. `previous` is the previously
/// selected command, if any.
pub fn preserved_selection(
    previous: Option<&CommandIdentity>,
    commands: &[CommandIdentity],
    index: i64,
) -> i64 {
    let Some(previous) = previous else {
        return index;
    };
    let at_index = usize::try_from(index).ok().and_then(|i| commands.get(i));
    if at_index.is_some_and(|command| is_same_command(previous, command)) {
        return index;
    }
    match commands
        .iter()
        .position(|command| is_same_command(previous, command))
    {
        Some(found) => found as i64,
        None => 0.max(index.min(commands.len() as i64 - 1)),
    }
}

/// `optionId`: `{listId}-{id}` with every character outside
/// `[a-zA-Z0-9_-]` replaced by `-`. The JavaScript regex has no `u` flag,
/// so it replaces per UTF-16 code unit: an astral character becomes two
/// dashes, kept here.
pub fn option_id(list_id: &str, command_id: &str) -> String {
    let sanitized: String = command_id
        .encode_utf16()
        .map(|unit| {
            let c = unit as u8;
            if unit < 128 && (c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
                c as char
            } else {
                '-'
            }
        })
        .collect();
    format!("{list_id}-{sanitized}")
}

/// `hasUsableIconUrl`: a non-empty icon URL that has not failed to load.
/// JavaScript returns the URL or a falsy value; this is its truthiness.
pub fn has_usable_icon_url(icon_url: Option<&str>, failed_icon_urls: &[&str]) -> bool {
    match icon_url {
        Some(url) => !url.is_empty() && !failed_icon_urls.contains(&url),
        None => false,
    }
}

/// `moveSelection`: wraps around both ends. `None` when the list is empty
/// (the component returns without changing the selection). The caller only
/// passes ±1; the JavaScript `%` sign behavior is kept for other values.
pub fn move_selection(selected: i64, direction: i64, length: i64) -> Option<i64> {
    if length == 0 {
        return None;
    }
    Some((selected + direction + length) % length)
}

/// `moveSelectionByPage`: moves by about a page of rows without wrapping.
/// `client_height` and `row_extent` are measured by the caller.
pub fn move_selection_by_page(
    selected: i64,
    direction: i64,
    length: i64,
    client_height: f64,
    row_extent: f64,
) -> Option<i64> {
    if length == 0 {
        return None;
    }
    let rows = ((client_height / row_extent).floor() as i64 - 1).max(1);
    Some(0.max((length - 1).min(selected + direction * rows)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(id: &'static str) -> CommandIdentity<'static> {
        CommandIdentity {
            id,
            local_video: None,
            local_video_key: None,
        }
    }

    #[test]
    fn grouping_merges_late_members_and_reorders_display() {
        let commands = [("a", "One"), ("b", "Two"), ("c", "One")];
        let groups = group_commands(&commands, |c| c.1);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].1.len(), 2);
        let displayed: Vec<&str> = displayed_commands(&commands, |c| c.1)
            .iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(displayed, vec!["a", "c", "b"]);
    }

    #[test]
    fn render_window_clamps_to_list() {
        assert_eq!(render_start(0, 50), 0);
        assert_eq!(render_end(50, 0), 50);
        assert_eq!(render_start(500, 250), 150);
        assert_eq!(render_end(250, 150), 250);
        assert_eq!(render_start(-5, 250), 0);
    }

    #[test]
    fn next_window_start_centres_anchor() {
        // 10 rows in view: anchor sits 45 rows into the window.
        assert_eq!(next_window_start(1000, 500, 10), 455);
        assert_eq!(next_window_start(1000, 10, 10), 0);
        assert_eq!(next_window_start(1000, 999, 10), 900);
        assert_eq!(next_window_start(50, 10, 10), 0);
    }

    #[test]
    fn reveal_only_moves_when_outside_window() {
        assert_eq!(reveal_window_start(5, 10, 110), Some(5));
        assert_eq!(reveal_window_start(150, 10, 110), Some(51));
        assert_eq!(reveal_window_start(50, 10, 110), None);
        assert_eq!(reveal_window_start(110, 10, 110), Some(11));
    }

    #[test]
    fn same_command_uses_local_video_key() {
        let local = CommandIdentity {
            id: "video-1",
            local_video: Some(true),
            local_video_key: Some("file-a"),
        };
        let rescanned = CommandIdentity {
            id: "video-9",
            local_video: Some(true),
            local_video_key: Some("file-a"),
        };
        let other_file = CommandIdentity {
            local_video_key: Some("file-b"),
            ..rescanned.clone()
        };
        assert!(is_same_command(&local, &rescanned));
        assert!(!is_same_command(&local, &other_file));
        assert!(!is_same_command(&local, &identity("video-1")));
        assert!(is_same_command(&identity("x"), &identity("x")));
    }

    #[test]
    fn preserved_selection_follows_command_or_clamps() {
        let commands = [identity("a"), identity("b"), identity("c")];
        assert_eq!(preserved_selection(None, &commands, 2), 2);
        assert_eq!(preserved_selection(Some(&identity("b")), &commands, 1), 1);
        assert_eq!(preserved_selection(Some(&identity("c")), &commands, 0), 2);
        assert_eq!(
            preserved_selection(Some(&identity("gone")), &commands, 9),
            2
        );
        assert_eq!(preserved_selection(Some(&identity("gone")), &[], 3), 0);
    }

    #[test]
    fn option_id_sanitizes_per_utf16_unit() {
        assert_eq!(option_id("list", "play_video-1"), "list-play_video-1");
        assert_eq!(option_id("list", "a b.c/d"), "list-a-b-c-d");
        assert_eq!(option_id("list", "🎵"), "list---");
    }

    #[test]
    fn icon_url_must_exist_and_not_have_failed() {
        assert!(has_usable_icon_url(Some("https://x/y.png"), &[]));
        assert!(!has_usable_icon_url(
            Some("https://x/y.png"),
            &["https://x/y.png"]
        ));
        assert!(!has_usable_icon_url(Some(""), &[]));
        assert!(!has_usable_icon_url(None, &[]));
    }

    #[test]
    fn selection_wraps_and_pages_without_wrapping() {
        assert_eq!(move_selection(0, -1, 3), Some(2));
        assert_eq!(move_selection(2, 1, 3), Some(0));
        assert_eq!(move_selection(0, 1, 0), None);
        // 520px viewport, 52px rows: 9 rows per page.
        assert_eq!(move_selection_by_page(0, 1, 100, 520.0, 52.0), Some(9));
        assert_eq!(move_selection_by_page(95, 1, 100, 520.0, 52.0), Some(99));
        assert_eq!(move_selection_by_page(5, -1, 100, 520.0, 52.0), Some(0));
        assert_eq!(move_selection_by_page(5, 1, 0, 520.0, 52.0), None);
        // No measured height still moves one row.
        assert_eq!(move_selection_by_page(5, 1, 100, 0.0, 52.0), Some(6));
    }
}
