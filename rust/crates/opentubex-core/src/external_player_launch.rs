//! External player launch, ported from `handleOpenInExternalPlayer` in
//! `src/main/externalPlayer.js`.
//!
//! The caller owns the settings store, the approval dialog and spawning
//! the player; this validates the request, builds the exact arguments,
//! and decides whether custom arguments still need the user's approval.
//! A missing executable is reported as a failure instead of crashing the
//! main process, so the caller reports the spawn outcome back through
//! [`launch_status`].

/// Unsupported player actions, as in `src/constants.js`.
pub const STARTING_VIDEO_AT_OFFSET: u8 = 1;
pub const PLAYBACK_RATE: u8 = 2;
pub const OPENING_PLAYLISTS: u8 = 3;
pub const PLAYLIST_SPECIFIC_VIDEO: u8 = 4;
pub const PLAYLIST_REVERSE: u8 = 5;
pub const PLAYLIST_SHUFFLE: u8 = 6;
pub const PLAYLIST_LOOP: u8 = 7;

/// One entry of the bundled player map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CmdArgs<'a> {
    pub default_executable: &'a str,
    pub default_custom_arguments: Option<&'a [&'a str]>,
    pub video_url: &'a str,
    pub playlist_url: Option<&'a str>,
    pub start_offset: Option<&'a str>,
    pub playback_rate: Option<&'a str>,
    pub playlist_index: Option<&'a str>,
    pub playlist_reverse: Option<&'a str>,
    pub playlist_shuffle: Option<&'a str>,
    pub playlist_loop: Option<&'a str>,
}

/// What the renderer asked to open. A media URL from another site
/// replaces the video and playlist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExternalPlayerPayload<'a> {
    pub url: Option<&'a str>,
    pub video_id: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    pub start_time: Option<f64>,
    pub playback_rate: Option<f64>,
    pub playlist_index: Option<f64>,
    pub playlist_reverse: bool,
    pub playlist_shuffle: bool,
    pub playlist_loop: bool,
}

/// The external player settings the launch reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalPlayerSettings<'a> {
    pub external_player: &'a str,
    pub executable: &'a str,
    pub custom_args: Option<&'a str>,
    pub ignore_warnings: bool,
    pub ignore_default_args: bool,
    pub approved_args: Option<&'a str>,
}

/// The launch result the renderer acts on: it marks the video watched
/// and removes it from the queue only once it opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchStatus {
    Opened,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalPlayerResult {
    pub external_player: String,
    pub unsupported_actions: Vec<u8>,
    pub is_playlist: bool,
    pub status: LaunchStatus,
}

/// A launch ready to spawn, after approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub external_player: String,
    pub executable: String,
    pub args: Vec<String>,
    pub unsupported_actions: Vec<u8>,
    pub is_playlist: bool,
    /// Custom arguments run only after the user approves them for that
    /// player, program and argument list.
    pub needs_approval: bool,
    /// The approval key to store once the user approves.
    pub approval_key: String,
    /// The dialog detail: the program and each argument exactly, JSON
    /// quoted so spaces and empty arguments show as they are passed.
    pub approval_detail: String,
}

impl LaunchPlan {
    /// The result when the user declines the custom arguments.
    pub fn cancelled(&self) -> ExternalPlayerResult {
        ExternalPlayerResult {
            external_player: self.external_player.clone(),
            unsupported_actions: Vec::new(),
            is_playlist: self.is_playlist,
            status: LaunchStatus::Cancelled,
        }
    }

    /// The result of spawning: a started player is opening, a missing
    /// executable is a reported failure, never a crash.
    pub fn spawned(&self, started: bool) -> ExternalPlayerResult {
        ExternalPlayerResult {
            external_player: self.external_player.clone(),
            unsupported_actions: self.unsupported_actions.clone(),
            is_playlist: self.is_playlist,
            status: launch_status(started),
        }
    }
}

pub fn launch_status(started: bool) -> LaunchStatus {
    if started {
        LaunchStatus::Opened
    } else {
        LaunchStatus::Failed
    }
}

/// A YouTube video ID, without anything around it.
pub fn is_video_id(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        value.len() == 11
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

/// Like yt-dlp, players only get web addresses without credentials from
/// other sites.
pub fn is_media_url(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    if value.encode_utf16().count() > 8192 || value.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Credentials in the address are refused, as is a missing host.
    !authority.is_empty() && !authority.contains('@') && !authority.starts_with(':')
}

/// The parsed form of a media URL, so no stray characters reach the
/// player: scheme and host lowercased, an empty path becomes `/`.
fn normalized_url(value: &str) -> String {
    let Some((scheme, rest)) = value.split_once("://") else {
        return value.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let tail = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with(['?', '#']) {
        format!("/{tail}")
    } else {
        tail.to_string()
    };
    format!(
        "{}://{}{tail}",
        scheme.to_lowercase(),
        authority.to_lowercase()
    )
}

/// The stored JSON array of custom arguments: `None` when the value is
/// not a list of strings, an empty list when nothing is stored.
pub fn parse_custom_arguments(value: Option<&str>) -> Option<Vec<String>> {
    match value {
        None | Some("") => Some(Vec::new()),
        Some(value) => parse_json_string_array(value),
    }
}

fn parse_json_string_array(value: &str) -> Option<Vec<String>> {
    let mut chars = value.chars().peekable();
    let skip_ws = |chars: &mut std::iter::Peekable<std::str::Chars>| {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
    };
    skip_ws(&mut chars);
    if chars.next() != Some('[') {
        return None;
    }
    let mut arguments = Vec::new();
    skip_ws(&mut chars);
    if chars.peek() == Some(&']') {
        chars.next();
    } else {
        loop {
            skip_ws(&mut chars);
            arguments.push(parse_json_string(&mut chars)?);
            skip_ws(&mut chars);
            match chars.next() {
                Some(',') => continue,
                Some(']') => break,
                _ => return None,
            }
        }
    }
    skip_ws(&mut chars);
    chars.next().is_none().then_some(arguments)
}

fn parse_json_string(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<String> {
    if chars.next() != Some('"') {
        return None;
    }
    let mut text = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                '"' => text.push('"'),
                '\\' => text.push('\\'),
                '/' => text.push('/'),
                'b' => text.push('\u{8}'),
                'f' => text.push('\u{c}'),
                'n' => text.push('\n'),
                'r' => text.push('\r'),
                't' => text.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    // A lone surrogate has no Rust char; keep the
                    // replacement character, as a lossy read would.
                    text.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                _ => return None,
            },
            c => text.push(c),
        }
    }
}

/// `JSON.stringify` of one string, as the approval key and dialog use.
fn json_string(value: &str) -> String {
    let mut quoted = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            c if (c as u32) < 0x20 => quoted.push_str(&format!("\\u{:04x}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The value the user approves: custom arguments can run code or write
/// files through some players, and the renderer can change them, so a
/// native dialog asks before they are first used with a player and
/// program. Another player, program or argument list needs a new
/// approval.
pub fn custom_arguments_approval_key(
    external_player: &str,
    executable: &str,
    custom_args: &[String],
) -> String {
    let args: Vec<String> = custom_args.iter().map(|arg| json_string(arg)).collect();
    format!(
        "[{},{},[{}]]",
        json_string(external_player),
        json_string(executable),
        args.join(",")
    )
}

/// Whether the custom arguments still need approval: none are needed
/// without custom arguments, and an approved key covers exactly that
/// player, program and argument list.
pub fn needs_custom_arguments_approval(
    custom_args: &[String],
    approved_key: Option<&str>,
    approval_key: &str,
) -> bool {
    !custom_args.is_empty() && approved_key != Some(approval_key)
}

/// JavaScript number formatting for the values players take.
fn js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Plans a launch. `None` when nothing was requested, because no
/// external player is set; from there on the user asked for a launch, so
/// a refusal is a failed result. `cmd_args` is the player's entry in the
/// bundled map, if it has one.
pub fn plan_external_player_launch(
    payload: &ExternalPlayerPayload,
    settings: &ExternalPlayerSettings,
    cmd_args: Option<&CmdArgs>,
) -> Option<Result<LaunchPlan, ExternalPlayerResult>> {
    let external_player = settings.external_player;
    if external_player.is_empty() {
        return None;
    }
    let refused = |is_playlist: bool| ExternalPlayerResult {
        external_player: external_player.to_string(),
        unsupported_actions: Vec::new(),
        is_playlist,
        status: LaunchStatus::Failed,
    };

    let has_valid_url = is_media_url(payload.url);
    let has_valid_video_id = !has_valid_url && is_video_id(payload.video_id);
    let has_valid_playlist_id = !has_valid_url
        && payload.playlist_id.is_some_and(|id| {
            id.len() > 2
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        });
    if !has_valid_url && !has_valid_video_id && !has_valid_playlist_id {
        return Some(Err(refused(false)));
    }
    let has_video = has_valid_url || has_valid_video_id;
    let video_url = if has_valid_url {
        normalized_url(payload.url.expect("valid URL"))
    } else {
        format!(
            "https://www.youtube.com/watch?v={}",
            payload.video_id.unwrap_or_default()
        )
    };
    let Some(cmd_args) = cmd_args else {
        return Some(Err(refused(false)));
    };
    let Some(custom_args) = parse_custom_arguments(settings.custom_args) else {
        return Some(Err(refused(false)));
    };

    let mut args: Vec<String> = Vec::new();
    let mut unsupported_actions: Vec<u8> = Vec::new();
    if !custom_args.is_empty() {
        args.extend(custom_args.iter().cloned());
    } else if !settings.ignore_default_args {
        if let Some(defaults) = cmd_args.default_custom_arguments {
            args.extend(defaults.iter().map(|arg| arg.to_string()));
        }
    }

    if settings.ignore_default_args {
        if has_valid_playlist_id && !has_valid_video_id {
            match cmd_args.playlist_url {
                Some(playlist_url) => args.push(format!(
                    "{playlist_url}https://youtube.com/playlist?list={}",
                    payload.playlist_id.unwrap_or_default()
                )),
                None if !settings.ignore_warnings => unsupported_actions.push(OPENING_PLAYLISTS),
                None => {}
            }
        } else if has_video {
            args.push(format!("{}{video_url}", cmd_args.video_url));
        }
    } else {
        if let Some(start_time) = payload.start_time.filter(|time| *time > 0.0) {
            match cmd_args.start_offset {
                Some(start_offset) if cmd_args.default_executable.starts_with("mpc") => {
                    // mpc-hc and mpc-be require the offset in milliseconds.
                    args.push(start_offset.to_string());
                    args.push(js_number(1000.0 * start_time.trunc()));
                }
                Some(start_offset) if start_offset.ends_with('=') => {
                    args.push(format!("{start_offset}{}", js_number(start_time)));
                }
                Some(start_offset) => {
                    args.push(start_offset.to_string());
                    args.push(js_number(start_time.trunc()));
                }
                None if !settings.ignore_warnings => {
                    unsupported_actions.push(STARTING_VIDEO_AT_OFFSET)
                }
                None => {}
            }
        }
        if let Some(playback_rate) = payload.playback_rate.filter(|rate| *rate > 0.0) {
            match cmd_args.playback_rate {
                Some(rate_arg) => args.push(format!("{rate_arg}{}", js_number(playback_rate))),
                None if !settings.ignore_warnings => unsupported_actions.push(PLAYBACK_RATE),
                None => {}
            }
        }
        if has_valid_playlist_id && cmd_args.playlist_url.is_some() {
            if let Some(index) = payload.playlist_index.filter(|index| *index >= 0.0) {
                match cmd_args.playlist_index {
                    Some(index_arg) => args.push(format!("{index_arg}{}", js_number(index))),
                    None if !settings.ignore_warnings => {
                        unsupported_actions.push(PLAYLIST_SPECIFIC_VIDEO)
                    }
                    None => {}
                }
            }
            for (wanted, argument, action) in [
                (
                    payload.playlist_reverse,
                    cmd_args.playlist_reverse,
                    PLAYLIST_REVERSE,
                ),
                (
                    payload.playlist_shuffle,
                    cmd_args.playlist_shuffle,
                    PLAYLIST_SHUFFLE,
                ),
                (payload.playlist_loop, cmd_args.playlist_loop, PLAYLIST_LOOP),
            ] {
                if wanted {
                    match argument {
                        Some(argument) => args.push(argument.to_string()),
                        None if !settings.ignore_warnings => unsupported_actions.push(action),
                        None => {}
                    }
                }
            }
            // If the player cannot open a playlist at an index, send only
            // the video URL when an index is specified.
            if cmd_args.playlist_index.is_none()
                && payload.playlist_index.is_some()
                && has_valid_video_id
            {
                args.push(format!("{}{video_url}", cmd_args.video_url));
            } else {
                args.push(format!(
                    "{}https://youtube.com/playlist?list={}",
                    cmd_args.playlist_url.expect("checked above"),
                    payload.playlist_id.unwrap_or_default()
                ));
            }
        } else {
            if has_valid_playlist_id && !settings.ignore_warnings {
                unsupported_actions.push(OPENING_PLAYLISTS);
            }
            if has_video {
                args.push(format!("{}{video_url}", cmd_args.video_url));
            }
        }
    }

    let executable = if settings.executable.is_empty() {
        cmd_args.default_executable
    } else {
        settings.executable
    };
    let approval_key = custom_arguments_approval_key(external_player, executable, &custom_args);
    let approval_detail = {
        let mut detail = executable.to_string();
        for arg in &custom_args {
            detail.push('\n');
            detail.push_str(&json_string(arg));
        }
        detail.push('\n');
        detail
    };
    Some(Ok(LaunchPlan {
        external_player: external_player.to_string(),
        executable: executable.to_string(),
        args,
        unsupported_actions,
        is_playlist: has_valid_playlist_id,
        needs_approval: needs_custom_arguments_approval(
            &custom_args,
            settings.approved_args,
            &approval_key,
        ),
        approval_key,
        approval_detail,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mpv() -> CmdArgs<'static> {
        CmdArgs {
            default_executable: "mpv",
            video_url: "",
            playlist_url: Some(""),
            start_offset: Some("--start="),
            playback_rate: Some("--speed="),
            playlist_index: Some("--playlist-start="),
            playlist_shuffle: Some("--shuffle"),
            playlist_loop: Some("--loop-playlist"),
            ..Default::default()
        }
    }

    fn settings(custom_args: Option<&str>) -> ExternalPlayerSettings<'_> {
        ExternalPlayerSettings {
            external_player: "mpv",
            executable: "/usr/bin/player",
            custom_args,
            ..Default::default()
        }
    }

    fn video() -> ExternalPlayerPayload<'static> {
        ExternalPlayerPayload {
            video_id: Some("dQw4w9WgXcQ"),
            ..Default::default()
        }
    }

    #[test]
    fn a_missing_executable_is_reported_and_a_started_player_is_opening() {
        let plan = plan_external_player_launch(&video(), &settings(None), Some(&mpv()))
            .expect("a player is set")
            .expect("the launch is valid");
        assert_eq!(
            plan.spawned(false),
            ExternalPlayerResult {
                external_player: "mpv".to_string(),
                unsupported_actions: Vec::new(),
                is_playlist: false,
                status: LaunchStatus::Failed,
            }
        );
        assert_eq!(plan.spawned(true).status, LaunchStatus::Opened);
    }

    #[test]
    fn custom_arguments_run_only_after_the_user_approves_them_for_that_player() {
        let custom = Some("[\"--eval\", \"\"]");
        let plan = plan_external_player_launch(&video(), &settings(custom), Some(&mpv()))
            .unwrap()
            .unwrap();
        assert!(plan.needs_approval);
        // The dialog shows the program and each argument exactly.
        assert_eq!(plan.approval_detail, "/usr/bin/player\n\"--eval\"\n\"\"\n");
        assert_eq!(plan.cancelled().status, LaunchStatus::Cancelled);

        // Approving stores the key; the same launch then needs none.
        let mut approved = settings(custom);
        approved.approved_args = Some(&plan.approval_key);
        let again = plan_external_player_launch(&video(), &approved, Some(&mpv()))
            .unwrap()
            .unwrap();
        assert!(!again.needs_approval);

        // Another player or changed arguments need a new approval.
        let mut other_player = settings(custom);
        other_player.external_player = "vlc";
        other_player.approved_args = Some(&plan.approval_key);
        assert!(
            plan_external_player_launch(&video(), &other_player, Some(&mpv()))
                .unwrap()
                .unwrap()
                .needs_approval
        );
        let mut changed = settings(Some("[\"--eval\", \"1\"]"));
        changed.approved_args = Some(&plan.approval_key);
        assert!(
            plan_external_player_launch(&video(), &changed, Some(&mpv()))
                .unwrap()
                .unwrap()
                .needs_approval
        );
        // No custom arguments need no approval.
        let mut none = settings(Some("[]"));
        none.approved_args = Some(&plan.approval_key);
        assert!(
            !plan_external_player_launch(&video(), &none, Some(&mpv()))
                .unwrap()
                .unwrap()
                .needs_approval
        );
        // So does another program for the same player and arguments.
        let mut other_program = settings(Some("[\"--eval\", \"1\"]"));
        other_program.executable = "/elsewhere/player";
        let changed_approval = changed_key(&changed);
        other_program.approved_args = Some(&changed_approval);
        assert!(
            plan_external_player_launch(&video(), &other_program, Some(&mpv()))
                .unwrap()
                .unwrap()
                .needs_approval
        );
    }

    fn changed_key(settings: &ExternalPlayerSettings) -> String {
        plan_external_player_launch(&video(), settings, Some(&mpv()))
            .unwrap()
            .unwrap()
            .approval_key
    }

    #[test]
    fn media_from_other_sites_opens_by_its_web_address_and_other_addresses_are_refused() {
        for url in [
            "file:///etc/passwd",
            "https://user:secret@example.com/video",
            "javascript:alert(1)",
            "https://example.com/a b",
        ] {
            let payload = ExternalPlayerPayload {
                url: Some(url),
                ..Default::default()
            };
            let result = plan_external_player_launch(&payload, &settings(None), Some(&mpv()))
                .unwrap()
                .unwrap_err();
            assert_eq!(result.status, LaunchStatus::Failed, "{url}");
        }
        let long = format!("https://example.com/{}", "a".repeat(8192));
        let payload = ExternalPlayerPayload {
            url: Some(&long),
            ..Default::default()
        };
        assert_eq!(
            plan_external_player_launch(&payload, &settings(None), Some(&mpv()))
                .unwrap()
                .unwrap_err()
                .status,
            LaunchStatus::Failed
        );

        // The address replaces any YouTube video or playlist.
        let payload = ExternalPlayerPayload {
            url: Some("https://www.twitch.tv/videos/123456789"),
            video_id: Some("dQw4w9WgXcQ"),
            playlist_id: Some("PLplaylist"),
            start_time: Some(42.0),
            playback_rate: Some(1.5),
            ..Default::default()
        };
        let plan = plan_external_player_launch(
            &payload,
            &settings(Some("[\"capture.mjs\", \"arguments.json\"]")),
            Some(&mpv()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            plan.args,
            [
                "capture.mjs",
                "arguments.json",
                "--start=42",
                "--speed=1.5",
                "https://www.twitch.tv/videos/123456789"
            ]
        );
        assert!(!plan.is_playlist);
    }

    #[test]
    fn no_player_set_requests_nothing_and_invalid_custom_arguments_are_refused() {
        let mut none = settings(None);
        none.external_player = "";
        assert!(plan_external_player_launch(&video(), &none, Some(&mpv())).is_none());
        let invalid = settings(Some("[1]"));
        assert_eq!(
            plan_external_player_launch(&video(), &invalid, Some(&mpv()))
                .unwrap()
                .unwrap_err()
                .status,
            LaunchStatus::Failed
        );
        assert_eq!(parse_custom_arguments(None), Some(Vec::new()));
        assert_eq!(
            parse_custom_arguments(Some("[\"--eval\", \"\"]")),
            Some(vec!["--eval".to_string(), String::new()])
        );
    }
}
