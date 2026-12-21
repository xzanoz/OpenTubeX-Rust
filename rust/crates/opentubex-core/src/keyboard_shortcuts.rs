//! Port of the keyboard-shortcut section of `src/constants.js`
//! (`DefaultKeyboardShortcuts` and its override handling).
//! The unit tests below mirror `tests/unit/keyboard-shortcuts.test.mjs`.
//!
//! The nested shortcut dictionary is [`ShortcutNode`]; overrides may be
//! given as such a tree or as the persisted JSON string, as in JavaScript.

#[derive(Debug, Clone, PartialEq)]
pub enum ShortcutNode {
    Leaf(String),
    Dict(Vec<(String, ShortcutNode)>),
}

impl ShortcutNode {
    pub fn get(&self, path: &[&str]) -> Option<&str> {
        match (self, path) {
            (ShortcutNode::Leaf(value), []) => Some(value),
            (ShortcutNode::Dict(entries), [key, rest @ ..]) => entries
                .iter()
                .find(|(name, _)| name == key)
                .and_then(|(_, node)| node.get(rest)),
            _ => None,
        }
    }

    fn child(&self, key: &str) -> Option<&ShortcutNode> {
        match self {
            ShortcutNode::Dict(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, node)| node),
            ShortcutNode::Leaf(_) => None,
        }
    }

    fn child_mut(&mut self, key: &str) -> Option<&mut ShortcutNode> {
        match self {
            ShortcutNode::Dict(entries) => entries
                .iter_mut()
                .find(|(name, _)| name == key)
                .map(|(_, node)| node),
            ShortcutNode::Leaf(_) => None,
        }
    }

    fn is_empty_dict(&self) -> bool {
        matches!(self, ShortcutNode::Dict(entries) if entries.is_empty())
    }
}

fn leaf(key: &str, value: &str) -> (String, ShortcutNode) {
    (key.to_string(), ShortcutNode::Leaf(value.to_string()))
}

fn dict(key: &str, entries: Vec<(String, ShortcutNode)>) -> (String, ShortcutNode) {
    (key.to_string(), ShortcutNode::Dict(entries))
}

pub fn default_keyboard_shortcuts() -> ShortcutNode {
    ShortcutNode::Dict(vec![
        dict(
            "APP",
            vec![
                dict(
                    "GENERAL",
                    vec![
                        leaf("OPEN_COMMAND_PALETTE", "ctrl+K"),
                        leaf("SHOW_SHORTCUTS", "shift+?"),
                        leaf("HISTORY_BACKWARD", "alt+arrowleft"),
                        leaf("HISTORY_FORWARD", "alt+arrowright"),
                        leaf("HISTORY_BACKWARD_ALT_MAC", "cmd+["),
                        leaf("HISTORY_FORWARD_ALT_MAC", "cmd+]"),
                        leaf("FULLSCREEN", "f11"),
                        leaf("NAVIGATE_TO_SETTINGS", "ctrl+,"),
                        leaf("NAVIGATE_TO_DOWNLOADS", "ctrl+J"),
                        leaf("NAVIGATE_TO_HISTORY", "ctrl+H"),
                        leaf("NAVIGATE_TO_HISTORY_MAC", "cmd+Y"),
                        leaf("REFRESH_SUBSCRIPTIONS", ""),
                        leaf("NEW_WINDOW", "ctrl+N"),
                        leaf("RESTORE_CLOSED_WINDOW", "ctrl+shift+N"),
                        leaf("MINIMIZE_WINDOW", "ctrl+M"),
                        leaf("CLOSE_WINDOW", "ctrl+W"),
                        leaf("TOGGLE_DEVTOOLS", "ctrl+shift+I"),
                        leaf("FOCUS_SEARCH", "alt+D"),
                        leaf("FOCUS_SEARCH_ALT", "ctrl+L"),
                        leaf("FOCUS_SEARCH_ALT_MAC", "cmd+L"),
                        leaf("FOCUS_SEARCH_ALT_SLASH", "/"),
                        leaf("SEARCH_IN_NEW_WINDOW", "shift+enter"),
                        leaf("FIND_IN_PAGE", "ctrl+F"),
                        leaf("FIND_NEXT", "ctrl+G"),
                        leaf("FIND_NEXT_ALT", "f3"),
                        leaf("FIND_NEXT_ALT_ENTER", "enter"),
                        leaf("FIND_PREVIOUS", "ctrl+shift+G"),
                        leaf("FIND_PREVIOUS_ALT", "shift+f3"),
                        leaf("FIND_PREVIOUS_ALT_ENTER", "shift+enter"),
                        leaf("COPY_CURRENT_URL", "ctrl+shift+C"),
                        leaf("RESET_ZOOM", "ctrl+0"),
                        leaf("ZOOM_IN", "ctrl+plus"),
                        leaf("ZOOM_OUT", "ctrl+-"),
                        leaf("NEW_TAB", "ctrl+T"),
                        leaf("NEW_INCOGNITO_TAB", "ctrl+shift+P"),
                        leaf("CLOSE_TAB", "ctrl+W"),
                        leaf("RELOAD_TAB", "ctrl+R"),
                        leaf("RELOAD_TAB_ALT", "f5"),
                        leaf("NEXT_TAB", "control+tab"),
                        leaf("PREV_TAB", "control+shift+tab"),
                        leaf("RESTORE_CLOSED_TAB", "ctrl+shift+T"),
                        leaf("SWITCH_TO_TAB", "ctrl+1-9"),
                        leaf("OPEN_TAB_ORGANIZER", ""),
                        leaf("TOGGLE_TAB_ORIENTATION", "f1"),
                    ],
                ),
                dict(
                    "SITUATIONAL",
                    vec![leaf("REFRESH", "r"), leaf("MARK_SEEN_OR_WATCHED", "m")],
                ),
            ],
        ),
        dict(
            "VIDEO_PLAYER",
            vec![
                dict(
                    "GENERAL",
                    vec![
                        leaf("CAPTIONS", "c"),
                        leaf("THEATRE_MODE", "t"),
                        leaf("FULLSCREEN", "f"),
                        leaf("FULLWINDOW", "s"),
                        leaf("PICTURE_IN_PICTURE", "i"),
                        leaf("MUTE", "m"),
                        leaf("VOLUME_UP", "arrowup"),
                        leaf("VOLUME_DOWN", "arrowdown"),
                        leaf("STATS", "d"),
                        leaf("TAKE_SCREENSHOT", "u"),
                        leaf("VIDEO_ZOOM_IN", "z"),
                        leaf("VIDEO_ZOOM_OUT", "shift+z"),
                        leaf("ROTATE_VIDEO_CLOCKWISE", "shift+r"),
                        leaf("ROTATE_VIDEO_COUNTERCLOCKWISE", "shift+l"),
                        leaf("TOGGLE_QUICK_BOOKMARK", "b"),
                        leaf("OPEN_ADD_TO_PLAYLIST", "shift+s"),
                        leaf("TAKE_TIMESTAMP_NOTE", "n"),
                        leaf("ADD_TIMESTAMP_MARKER", "shift+m"),
                        leaf("TOGGLE_HIDE_VIDEO", ""),
                    ],
                ),
                dict(
                    "PLAYBACK",
                    vec![
                        leaf("PLAY", "k"),
                        leaf("PLAY_ALT", "space"),
                        leaf("LARGE_REWIND", "j"),
                        leaf("LARGE_FAST_FORWARD", "l"),
                        leaf("SMALL_REWIND", "arrowleft"),
                        leaf("SMALL_FAST_FORWARD", "arrowright"),
                        leaf("DECREASE_VIDEO_SPEED", "o"),
                        leaf("DECREASE_VIDEO_SPEED_ALT", "<"),
                        leaf("INCREASE_VIDEO_SPEED", "p"),
                        leaf("INCREASE_VIDEO_SPEED_ALT", ">"),
                        leaf("TOGGLE_NORMAL_PLAYBACK_SPEED", "g"),
                        leaf("TOGGLE_SKIP_SILENCE", ""),
                        leaf("SET_AB_REPEAT_START", "shift+a"),
                        leaf("SET_AB_REPEAT_END", "shift+b"),
                        leaf("CLEAR_AB_REPEAT", "shift+x"),
                        leaf("SKIP_N_TENTHS", "0..9"),
                        leaf("LAST_CHAPTER", "ctrl+arrowleft"),
                        leaf("NEXT_CHAPTER", "ctrl+arrowright"),
                        leaf("LAST_FRAME", ","),
                        leaf("NEXT_FRAME", "."),
                        leaf("HOME", "home"),
                        leaf("END", "end"),
                        leaf("UNDO_SEEK", "ctrl+z"),
                        leaf("REDO_SEEK", "ctrl+shift+z"),
                        leaf("SKIP_TO_NEXT", "shift+n"),
                        leaf("SKIP_TO_PREV", "shift+p"),
                    ],
                ),
                dict(
                    "SPONSORBLOCK",
                    vec![
                        leaf("START_SPONSORBLOCK_SEGMENT", ";"),
                        leaf("END_SPONSORBLOCK_SEGMENT", ";"),
                        leaf("OPEN_SPONSORBLOCK_SUBMISSION_MENU", "'"),
                        leaf("CANCEL_SPONSORBLOCK_SEGMENT", ""),
                        leaf("CLEAR_SPONSORBLOCK_SEGMENTS", ""),
                    ],
                ),
            ],
        ),
    ])
}

const NON_EDITABLE_PATHS: [&str; 7] = [
    "APP.GENERAL.FOCUS_SEARCH_ALT_SLASH",
    "APP.GENERAL.SEARCH_IN_NEW_WINDOW",
    "APP.GENERAL.FIND_NEXT_ALT_ENTER",
    "APP.GENERAL.FIND_PREVIOUS_ALT_ENTER",
    "APP.GENERAL.NEXT_TAB",
    "APP.GENERAL.PREV_TAB",
    "VIDEO_PLAYER.PLAYBACK.PLAY_ALT",
];

/// Builds a complete shortcut dictionary from the defaults and a partial
/// set of user overrides. Unknown entries are ignored.
pub fn get_configured_keyboard_shortcuts(overrides: &ShortcutNode) -> ShortcutNode {
    merge(
        &default_keyboard_shortcuts(),
        &editable_overrides(overrides),
    )
}

pub fn get_configured_keyboard_shortcuts_from_json(overrides: &str) -> ShortcutNode {
    get_configured_keyboard_shortcuts(&parse_overrides(overrides))
}

/// Removes overrides for reserved shortcuts and ranges, as a JSON string.
pub fn sanitize_keyboard_shortcut_overrides(overrides: &ShortcutNode) -> String {
    to_json(&editable_overrides(overrides))
}

pub fn sanitize_keyboard_shortcut_overrides_from_json(overrides: &str) -> String {
    sanitize_keyboard_shortcut_overrides(&parse_overrides(overrides))
}

fn editable_overrides(overrides: &ShortcutNode) -> ShortcutNode {
    let mut editable = filter_editable(
        &default_keyboard_shortcuts(),
        Some(overrides),
        &mut Vec::new(),
    );
    // Older settings may already replace Ctrl/Cmd+R with F5. Keep that
    // choice without adding the same F5 binding a second time.
    let reload_is_f5 = editable
        .get(&["APP", "GENERAL", "RELOAD_TAB"])
        .is_some_and(|value| value.eq_ignore_ascii_case("f5"));
    let has_alt = editable
        .child("APP")
        .and_then(|app| app.child("GENERAL"))
        .is_some_and(|general| general.child("RELOAD_TAB_ALT").is_some());
    if reload_is_f5 && !has_alt {
        if let Some(ShortcutNode::Dict(entries)) = editable
            .child_mut("APP")
            .and_then(|app| app.child_mut("GENERAL"))
        {
            entries.push(leaf("RELOAD_TAB_ALT", ""));
        }
    }
    editable
}

pub fn is_keyboard_shortcut_range(shortcut: &str) -> bool {
    // /^\d(?:\.\.|-)\d$/ on the last +-separated part.
    let last = shortcut.rsplit('+').next().unwrap_or(shortcut);
    let bytes = last.as_bytes();
    (bytes.len() == 3 && bytes[0].is_ascii_digit() && bytes[1] == b'-' && bytes[2].is_ascii_digit())
        || (bytes.len() == 4
            && bytes[0].is_ascii_digit()
            && &bytes[1..3] == b".."
            && bytes[3].is_ascii_digit())
}

pub fn is_keyboard_shortcut_editable(path: &[&str], shortcut: &str) -> bool {
    !NON_EDITABLE_PATHS.contains(&path.join(".").as_str()) && !is_keyboard_shortcut_range(shortcut)
}

fn filter_editable(
    defaults: &ShortcutNode,
    overrides: Option<&ShortcutNode>,
    path: &mut Vec<String>,
) -> ShortcutNode {
    match defaults {
        ShortcutNode::Leaf(default) => {
            let path_refs: Vec<&str> = path.iter().map(String::as_str).collect();
            if !is_keyboard_shortcut_editable(&path_refs, default) {
                return ShortcutNode::Dict(Vec::new());
            }
            match overrides {
                Some(ShortcutNode::Leaf(value)) => ShortcutNode::Leaf(value.clone()),
                _ => ShortcutNode::Dict(Vec::new()),
            }
        }
        ShortcutNode::Dict(entries) => ShortcutNode::Dict(
            entries
                .iter()
                .filter_map(|(key, value)| {
                    path.push(key.clone());
                    let filtered =
                        filter_editable(value, overrides.and_then(|o| o.child(key)), path);
                    path.pop();
                    // JavaScript drops `undefined` leaves and empty dicts;
                    // an empty dict here is that `undefined` marker.
                    (!filtered.is_empty_dict()).then(|| (key.clone(), filtered))
                })
                .collect(),
        ),
    }
}

fn merge(defaults: &ShortcutNode, overrides: &ShortcutNode) -> ShortcutNode {
    match defaults {
        ShortcutNode::Leaf(default) => match overrides {
            ShortcutNode::Leaf(value) => ShortcutNode::Leaf(value.clone()),
            ShortcutNode::Dict(_) => ShortcutNode::Leaf(default.clone()),
        },
        ShortcutNode::Dict(entries) => ShortcutNode::Dict(
            entries
                .iter()
                .map(|(key, value)| {
                    let empty = ShortcutNode::Dict(Vec::new());
                    (
                        key.clone(),
                        merge(value, overrides.child(key).unwrap_or(&empty)),
                    )
                })
                .collect(),
        ),
    }
}

/// Applies persisted overrides to a live dictionary, in place.
pub fn apply_keyboard_shortcut_overrides(target: &mut ShortcutNode, overrides: &ShortcutNode) {
    let configured = get_configured_keyboard_shortcuts(overrides);
    replace_dictionary(target, &configured);
}

fn replace_dictionary(target: &mut ShortcutNode, source: &ShortcutNode) {
    match (target, source) {
        (ShortcutNode::Leaf(target), ShortcutNode::Leaf(value)) => {
            target.clone_from(value);
        }
        (ShortcutNode::Dict(target_entries), ShortcutNode::Dict(source_entries)) => {
            for (key, value) in source_entries {
                if let Some((_, target_value)) =
                    target_entries.iter_mut().find(|(name, _)| name == key)
                {
                    replace_dictionary(target_value, value);
                }
            }
        }
        _ => {}
    }
}

/// Converts the portable shortcut format to Electron's accelerator syntax.
/// Empty and range-based shortcuts cannot be native accelerators.
pub fn get_electron_accelerator(shortcut: &str) -> Option<String> {
    if shortcut.is_empty() || is_keyboard_shortcut_range(shortcut) {
        return None;
    }
    Some(
        shortcut
            .split('+')
            .map(|key| match key.to_lowercase().as_str() {
                "alt" => "Alt",
                "arrowdown" => "Down",
                "arrowleft" => "Left",
                "arrowright" => "Right",
                "arrowup" => "Up",
                "cmd" => "Cmd",
                "control" => "Ctrl",
                "ctrl" => "CmdOrCtrl",
                "enter" => "Enter",
                "plus" => "Plus",
                "shift" => "Shift",
                _ => key,
            })
            .collect::<Vec<_>>()
            .join("+"),
    )
}

fn to_json(node: &ShortcutNode) -> String {
    match node {
        ShortcutNode::Leaf(value) => format!("\"{}\"", escape_json(value)),
        ShortcutNode::Dict(entries) => {
            let inner: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("\"{}\":{}", escape_json(key), to_json(value)))
                .collect();
            format!("{{{}}}", inner.join(","))
        }
    }
}

fn escape_json(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// `JSON.parse` of the persisted overrides; anything that is not an object
/// (or does not parse) becomes an empty dictionary. Non-string leaves are
/// kept as empty dictionaries, which the filter then drops, matching the
/// JavaScript `typeof overrides === 'string'` check.
fn parse_overrides(source: &str) -> ShortcutNode {
    let bytes = source.as_bytes();
    let mut pos = 0;
    match parse_value(bytes, &mut pos) {
        Some(node @ ShortcutNode::Dict(_)) => {
            skip_ws(bytes, &mut pos);
            if pos == bytes.len() {
                node
            } else {
                ShortcutNode::Dict(Vec::new())
            }
        }
        _ => ShortcutNode::Dict(Vec::new()),
    }
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while bytes.get(*pos).is_some_and(|b| b.is_ascii_whitespace()) {
        *pos += 1;
    }
}

fn parse_value(bytes: &[u8], pos: &mut usize) -> Option<ShortcutNode> {
    skip_ws(bytes, pos);
    match bytes.get(*pos)? {
        b'{' => {
            *pos += 1;
            let mut entries = Vec::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b'}') {
                *pos += 1;
                return Some(ShortcutNode::Dict(entries));
            }
            loop {
                skip_ws(bytes, pos);
                let key = parse_string(bytes, pos)?;
                skip_ws(bytes, pos);
                if bytes.get(*pos) != Some(&b':') {
                    return None;
                }
                *pos += 1;
                entries.push((key, parse_value(bytes, pos)?));
                skip_ws(bytes, pos);
                match bytes.get(*pos)? {
                    b',' => *pos += 1,
                    b'}' => {
                        *pos += 1;
                        return Some(ShortcutNode::Dict(entries));
                    }
                    _ => return None,
                }
            }
        }
        b'"' => Some(ShortcutNode::Leaf(parse_string(bytes, pos)?)),
        b'[' => {
            // Arrays are objects in JavaScript but hold no shortcut keys.
            *pos += 1;
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b']') {
                *pos += 1;
                return Some(ShortcutNode::Dict(Vec::new()));
            }
            loop {
                parse_value(bytes, pos)?;
                skip_ws(bytes, pos);
                match bytes.get(*pos)? {
                    b',' => *pos += 1,
                    b']' => {
                        *pos += 1;
                        return Some(ShortcutNode::Dict(Vec::new()));
                    }
                    _ => return None,
                }
            }
        }
        _ => {
            // Number, true, false, null: consume the literal.
            let start = *pos;
            while bytes
                .get(*pos)
                .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
            {
                *pos += 1;
            }
            (*pos > start).then(|| ShortcutNode::Dict(Vec::new()))
        }
    }
}

fn parse_string(bytes: &[u8], pos: &mut usize) -> Option<String> {
    if bytes.get(*pos) != Some(&b'"') {
        return None;
    }
    *pos += 1;
    let mut out = String::new();
    loop {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        match byte {
            b'"' => return Some(out),
            b'\\' => {
                let escape = *bytes.get(*pos)?;
                *pos += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(bytes.get(*pos..*pos + 4)?).ok()?;
                        *pos += 4;
                        out.push(char::from_u32(u32::from_str_radix(hex, 16).ok()?)?);
                    }
                    _ => return None,
                }
            }
            _ => {
                let start = *pos - 1;
                let width = if byte < 0x80 {
                    1
                } else if byte >> 5 == 0b110 {
                    2
                } else if byte >> 4 == 0b1110 {
                    3
                } else {
                    4
                };
                out.push_str(std::str::from_utf8(bytes.get(start..start + width)?).ok()?);
                *pos = start + width;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides(entries: Vec<(String, ShortcutNode)>) -> ShortcutNode {
        ShortcutNode::Dict(entries)
    }

    #[test]
    fn keeps_contextual_app_and_playback_shortcuts_fixed() {
        let overrides = overrides(vec![
            dict(
                "APP",
                vec![dict(
                    "GENERAL",
                    vec![
                        leaf("FOCUS_SEARCH", "ctrl+k"),
                        leaf("FOCUS_SEARCH_ALT_SLASH", "ctrl+shift+f"),
                        leaf("SEARCH_IN_NEW_WINDOW", "ctrl+enter"),
                        leaf("FIND_NEXT_ALT_ENTER", "ctrl+down"),
                        leaf("FIND_PREVIOUS_ALT_ENTER", "ctrl+up"),
                        leaf("NEXT_TAB", "alt+arrowright"),
                        leaf("PREV_TAB", "alt+arrowleft"),
                    ],
                )],
            ),
            dict(
                "VIDEO_PLAYER",
                vec![dict("PLAYBACK", vec![leaf("PLAY_ALT", "alt+p")])],
            ),
        ]);
        let shortcuts = get_configured_keyboard_shortcuts(&overrides);
        let persisted = get_configured_keyboard_shortcuts_from_json(
            r#"{"APP":{"GENERAL":{"FOCUS_SEARCH":"ctrl+k","FOCUS_SEARCH_ALT_SLASH":"ctrl+shift+f","SEARCH_IN_NEW_WINDOW":"ctrl+enter","FIND_NEXT_ALT_ENTER":"ctrl+down","FIND_PREVIOUS_ALT_ENTER":"ctrl+up","NEXT_TAB":"alt+arrowright","PREV_TAB":"alt+arrowleft"}},"VIDEO_PLAYER":{"PLAYBACK":{"PLAY_ALT":"alt+p"}}}"#,
        );
        fn general<'a>(node: &'a ShortcutNode, key: &str) -> Option<&'a str> {
            node.get(&["APP", "GENERAL", key])
        }
        assert_eq!(general(&shortcuts, "FOCUS_SEARCH"), Some("ctrl+k"));
        assert_eq!(general(&shortcuts, "FOCUS_SEARCH_ALT_SLASH"), Some("/"));
        assert_eq!(
            general(&shortcuts, "SEARCH_IN_NEW_WINDOW"),
            Some("shift+enter")
        );
        assert_eq!(general(&shortcuts, "FIND_NEXT_ALT_ENTER"), Some("enter"));
        assert_eq!(
            general(&shortcuts, "FIND_PREVIOUS_ALT_ENTER"),
            Some("shift+enter")
        );
        assert_eq!(general(&shortcuts, "NEXT_TAB"), Some("control+tab"));
        assert_eq!(general(&shortcuts, "PREV_TAB"), Some("control+shift+tab"));
        assert_eq!(
            shortcuts.get(&["VIDEO_PLAYER", "PLAYBACK", "PLAY_ALT"]),
            Some("space")
        );
        assert_eq!(persisted, shortcuts);
        let sanitized = r#"{"APP":{"GENERAL":{"FOCUS_SEARCH":"ctrl+k"}}}"#;
        assert_eq!(sanitize_keyboard_shortcut_overrides(&overrides), sanitized);
        assert_eq!(
            sanitize_keyboard_shortcut_overrides_from_json(
                r#"{"APP":{"GENERAL":{"FOCUS_SEARCH":"ctrl+k","NEXT_TAB":"alt+arrowright"}}}"#
            ),
            sanitized
        );
    }

    #[test]
    fn does_not_duplicate_an_existing_f5_reload_override() {
        let overrides = overrides(vec![dict(
            "APP",
            vec![dict("GENERAL", vec![leaf("RELOAD_TAB", "F5")])],
        )]);
        let shortcuts = get_configured_keyboard_shortcuts(&overrides);
        assert_eq!(shortcuts.get(&["APP", "GENERAL", "RELOAD_TAB"]), Some("F5"));
        assert_eq!(
            shortcuts.get(&["APP", "GENERAL", "RELOAD_TAB_ALT"]),
            Some("")
        );
        assert_eq!(
            sanitize_keyboard_shortcut_overrides(&overrides),
            r#"{"APP":{"GENERAL":{"RELOAD_TAB":"F5","RELOAD_TAB_ALT":""}}}"#
        );
    }

    #[test]
    fn persists_sponsorblock_shortcut_assignments_and_allows_clearing_them() {
        let sanitized = sanitize_keyboard_shortcut_overrides_from_json(
            r#"{"VIDEO_PLAYER":{"SPONSORBLOCK":{"START_SPONSORBLOCK_SEGMENT":"alt+a","END_SPONSORBLOCK_SEGMENT":"alt+b","OPEN_SPONSORBLOCK_SUBMISSION_MENU":"alt+s","CANCEL_SPONSORBLOCK_SEGMENT":"alt+x","CLEAR_SPONSORBLOCK_SEGMENTS":"alt+c"}}}"#,
        );
        let configured = get_configured_keyboard_shortcuts_from_json(&sanitized);
        for (key, value) in [
            ("START_SPONSORBLOCK_SEGMENT", "alt+a"),
            ("END_SPONSORBLOCK_SEGMENT", "alt+b"),
            ("OPEN_SPONSORBLOCK_SUBMISSION_MENU", "alt+s"),
            ("CANCEL_SPONSORBLOCK_SEGMENT", "alt+x"),
            ("CLEAR_SPONSORBLOCK_SEGMENTS", "alt+c"),
        ] {
            assert_eq!(
                configured.get(&["VIDEO_PLAYER", "SPONSORBLOCK", key]),
                Some(value)
            );
        }
        let cleared = overrides(vec![dict(
            "VIDEO_PLAYER",
            vec![dict(
                "SPONSORBLOCK",
                vec![leaf("START_SPONSORBLOCK_SEGMENT", "")],
            )],
        )]);
        assert_eq!(
            get_configured_keyboard_shortcuts(&cleared).get(&[
                "VIDEO_PLAYER",
                "SPONSORBLOCK",
                "START_SPONSORBLOCK_SEGMENT"
            ]),
            Some("")
        );
    }
}
