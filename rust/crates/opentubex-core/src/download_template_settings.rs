//! Port of `src/renderer/components/Settings/Downloads/DownloadTemplateSettings.vue`.
//! Vue reactivity, store dispatch, toasts, and template option normalization
//! stay with the caller; this module holds the pure selection/save rules.

pub const SPONSORBLOCK_CATEGORY_LABEL_KEYS: [&str; 8] = [
    "Video.Sponsor Block category.sponsor",
    "Video.Sponsor Block category.intro",
    "Video.Sponsor Block category.outro",
    "Video.Sponsor Block category.self-promotion",
    "Video.Sponsor Block category.interaction",
    "Video.Sponsor Block category.music offtopic",
    "Video.Sponsor Block category.recap",
    "Video.Sponsor Block category.filler",
];
pub const FILENAME_TEMPLATE_PLACEHOLDERS: [&str; 7] = [
    "{title}",
    "{author}",
    "{upload_date}",
    "{id}",
    "{playlist}",
    "{playlist_index}",
    "{ext}",
];
pub const DELETE_REPLACEMENT_TEMPLATE: &str = "video:best";

pub fn subtitles_only(mode: &str) -> bool {
    mode == "subtitles"
}

pub fn format_option_key(mode: &str) -> &'static str {
    if subtitles_only(mode) {
        "subtitleFormat"
    } else if mode == "video" {
        "videoCodec"
    } else {
        "audioFormat"
    }
}

pub fn format_label_key(mode: &str) -> &'static str {
    if subtitles_only(mode) {
        "Downloads.Subtitle Format"
    } else if mode == "video" {
        "Downloads.Video Codec"
    } else {
        "Downloads.Audio Codec"
    }
}

/// (label, value) pairs; a label starting with `Downloads.` is an i18n key
/// for the caller to translate, the rest are shown as-is.
pub fn codec_options(mode: &str) -> &'static [(&'static str, &'static str)] {
    if subtitles_only(mode) {
        &[
            ("Downloads.Automatic", ""),
            ("SRT", "srt"),
            ("VTT", "vtt"),
            ("ASS", "ass"),
            ("LRC", "lrc"),
        ]
    } else if mode == "video" {
        &[
            ("Downloads.Automatic", ""),
            ("H.264", "h264"),
            ("H.265 / HEVC", "h265"),
            ("VP9", "vp9"),
            ("AV1", "av1"),
        ]
    } else {
        &[
            ("Downloads.Best Available", ""),
            ("MP3", "mp3"),
            ("M4A", "m4a"),
            ("Opus", "opus"),
            ("FLAC", "flac"),
        ]
    }
}

pub fn sponsorblock_categories_enabled(mode: &str, remove_sponsorblock: bool) -> bool {
    !subtitles_only(mode) && remove_sponsorblock
}

/// Selection values: new template first, then built-ins, then customs.
pub fn template_selection_values(builtin_values: &[&str], custom_names: &[&str]) -> Vec<String> {
    let mut values = vec![String::new()];
    values.extend(builtin_values.iter().map(|v| format!("builtin:{v}")));
    values.extend(custom_names.iter().map(|n| format!("custom:{n}")));
    values
}

/// Opening the manager loads the first custom template, else a new one.
pub fn initial_manager_source(first_custom_name: Option<&str>) -> String {
    first_custom_name.map_or_else(String::new, |name| format!("custom:{name}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateSource {
    New,
    Builtin(String),
    Custom(String),
}

/// An unknown custom name falls back to a new template, like the source.
pub fn parse_template_source(value: &str, custom_names: &[&str]) -> TemplateSource {
    if let Some(builtin) = value.strip_prefix("builtin:") {
        return TemplateSource::Builtin(builtin.to_string());
    }
    if let Some(name) = value.strip_prefix("custom:") {
        if custom_names.contains(&name) {
            return TemplateSource::Custom(name.to_string());
        }
    }
    TemplateSource::New
}

pub fn can_create_copy(selected_template_name: &str) -> bool {
    !selected_template_name.is_empty()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveTemplateOutcome {
    Save,
    /// Empty name or unsafe filename template: silently do nothing.
    Ignore,
    /// Another custom template already uses the name: toast and stop.
    NameExists,
}

pub fn save_template_outcome(
    draft_name: &str,
    filename_template_invalid: bool,
    previous_name: &str,
    custom_names: &[&str],
) -> SaveTemplateOutcome {
    let name = draft_name.trim();
    if name.is_empty() || filename_template_invalid {
        return SaveTemplateOutcome::Ignore;
    }
    if custom_names
        .iter()
        .any(|existing| *existing == name && *existing != previous_name)
    {
        return SaveTemplateOutcome::NameExists;
    }
    SaveTemplateOutcome::Save
}

/// Names kept before appending the saved template: the previous entry and
/// any same-name entry are dropped, so the saved one lands last.
pub fn retained_template_names<'a>(
    custom_names: &[&'a str],
    previous_name: &str,
    name: &str,
) -> Vec<&'a str> {
    custom_names
        .iter()
        .copied()
        .filter(|existing| *existing != previous_name && *existing != name)
        .collect()
}

/// Reference rewrite after a rename, if the template was actually renamed.
pub fn rename_reference(previous_name: &str, name: &str) -> Option<(String, String)> {
    if previous_name.is_empty() || previous_name == name {
        None
    } else {
        Some((
            format!("template:{previous_name}"),
            format!("template:{name}"),
        ))
    }
}

/// Reference rewrite after deletion; `None` when nothing is selected.
pub fn delete_reference(selected_template_name: &str) -> Option<(String, String)> {
    if selected_template_name.is_empty() {
        None
    } else {
        Some((
            format!("template:{selected_template_name}"),
            DELETE_REPLACEMENT_TEMPLATE.to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_drives_format_and_codecs() {
        assert_eq!(format_option_key("subtitles"), "subtitleFormat");
        assert_eq!(format_option_key("video"), "videoCodec");
        assert_eq!(format_option_key("audio"), "audioFormat");
        assert_eq!(format_label_key("video"), "Downloads.Video Codec");
        assert_eq!(codec_options("subtitles")[1], ("SRT", "srt"));
        assert_eq!(codec_options("video")[4], ("AV1", "av1"));
        assert_eq!(codec_options("audio")[0].0, "Downloads.Best Available");
        assert!(sponsorblock_categories_enabled("video", true));
        assert!(!sponsorblock_categories_enabled("subtitles", true));
        assert!(!sponsorblock_categories_enabled("video", false));
    }

    #[test]
    fn selection_and_source_parsing() {
        assert_eq!(
            template_selection_values(&["video:best"], &["Mine"]),
            vec!["", "builtin:video:best", "custom:Mine"]
        );
        assert_eq!(initial_manager_source(Some("Mine")), "custom:Mine");
        assert_eq!(initial_manager_source(None), "");
        assert_eq!(
            parse_template_source("builtin:audio:best", &[]),
            TemplateSource::Builtin("audio:best".into())
        );
        assert_eq!(
            parse_template_source("custom:Mine", &["Mine"]),
            TemplateSource::Custom("Mine".into())
        );
        assert_eq!(
            parse_template_source("custom:Gone", &["Mine"]),
            TemplateSource::New
        );
        assert_eq!(parse_template_source("", &[]), TemplateSource::New);
        assert!(can_create_copy("Mine"));
        assert!(!can_create_copy(""));
    }

    #[test]
    fn save_rules() {
        let names = ["Mine", "Other"];
        assert_eq!(
            save_template_outcome("  ", false, "", &names),
            SaveTemplateOutcome::Ignore
        );
        assert_eq!(
            save_template_outcome("New", true, "", &names),
            SaveTemplateOutcome::Ignore
        );
        assert_eq!(
            save_template_outcome("Other", false, "Mine", &names),
            SaveTemplateOutcome::NameExists
        );
        // Saving over itself is allowed.
        assert_eq!(
            save_template_outcome("Mine", false, "Mine", &names),
            SaveTemplateOutcome::Save
        );
        assert_eq!(
            retained_template_names(&names, "Mine", "Renamed"),
            vec!["Other"]
        );
        assert_eq!(
            rename_reference("Mine", "Renamed"),
            Some(("template:Mine".into(), "template:Renamed".into()))
        );
        assert_eq!(rename_reference("Mine", "Mine"), None);
        assert_eq!(rename_reference("", "New"), None);
        assert_eq!(
            delete_reference("Mine"),
            Some(("template:Mine".into(), "video:best".into()))
        );
        assert_eq!(delete_reference(""), None);
    }
}
