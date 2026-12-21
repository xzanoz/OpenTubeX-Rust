//! Port of `src/renderer/helpers/downloadTemplates.js`.
//!
//! Option objects are ordered key/value lists, like the original's plain
//! objects. Labels are data (translation key, values, suffix) instead of
//! the original's `t => ...` functions.

#[derive(Clone, Debug, PartialEq)]
pub enum OptionValue {
    Str(String),
    Bool(bool),
    Num(f64),
    List(Vec<String>),
}

pub type DownloadOptions = Vec<(String, OptionValue)>;

fn options(pairs: &[(&str, OptionValue)]) -> DownloadOptions {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.clone()))
        .collect()
}

fn text(value: &str) -> OptionValue {
    OptionValue::Str(value.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadTemplate {
    pub value: &'static str,
    pub label_key: &'static str,
    /// Values passed to the translation, e.g. `resolution: '1080p'`.
    pub label_values: Vec<(&'static str, &'static str)>,
    /// Appended to the translated label, e.g. ` (MP4)`.
    pub label_suffix: &'static str,
    /// The options that differ from the defaults.
    pub options: DownloadOptions,
}

/// The download templates that ship with the app. Shared between the
/// download prompt, which applies them, and the downloads page, which
/// names the one a finished download was started with.
pub fn default_download_templates() -> Vec<DownloadTemplate> {
    let template = |value, label_key, label_values, label_suffix, opts| DownloadTemplate {
        value,
        label_key,
        label_values,
        label_suffix,
        options: opts,
    };
    let resolution = |value, resolution, suffix, opts| {
        template(
            value,
            "Downloads.Templates.Video Resolution",
            vec![("resolution", resolution)],
            suffix,
            opts,
        )
    };
    vec![
        template(
            "video:best",
            "Downloads.Templates.Video Best",
            vec![],
            "",
            options(&[]),
        ),
        template(
            "video:best:mp4",
            "Downloads.Templates.Video Best",
            vec![],
            " (MP4)",
            options(&[("videoFormat", text("mp4"))]),
        ),
        resolution(
            "video:1080",
            "1080p",
            "",
            options(&[("quality", text("1080"))]),
        ),
        resolution(
            "video:1080:mp4",
            "1080p",
            " (MP4)",
            options(&[("quality", text("1080")), ("videoFormat", text("mp4"))]),
        ),
        resolution(
            "video:720",
            "720p",
            "",
            options(&[("quality", text("720"))]),
        ),
        resolution(
            "video:720:mp4",
            "720p",
            " (MP4)",
            options(&[("quality", text("720")), ("videoFormat", text("mp4"))]),
        ),
        resolution(
            "video:480",
            "480p",
            "",
            options(&[("quality", text("480"))]),
        ),
        resolution(
            "video:480:mp4",
            "480p",
            " (MP4)",
            options(&[("quality", text("480")), ("videoFormat", text("mp4"))]),
        ),
        template(
            "audio:best",
            "Downloads.Templates.Audio Best",
            vec![],
            "",
            options(&[
                ("mode", text("audio")),
                ("embedThumbnail", OptionValue::Bool(true)),
                ("embedMetadata", OptionValue::Bool(true)),
            ]),
        ),
        template(
            "audio:mp3",
            "Downloads.Templates.Audio Format",
            vec![("format", "MP3")],
            "",
            options(&[
                ("mode", text("audio")),
                ("audioFormat", text("mp3")),
                ("embedThumbnail", OptionValue::Bool(true)),
                ("embedMetadata", OptionValue::Bool(true)),
            ]),
        ),
        template(
            "subtitles:srt",
            "Downloads.Templates.Subtitles Format",
            vec![("format", "SRT")],
            "",
            options(&[("mode", text("subtitles")), ("subtitleFormat", text("srt"))]),
        ),
        template(
            "subtitles:vtt",
            "Downloads.Templates.Subtitles Format",
            vec![("format", "VTT")],
            "",
            options(&[("mode", text("subtitles")), ("subtitleFormat", text("vtt"))]),
        ),
    ]
}

pub const DOWNLOAD_SPONSORBLOCK_CATEGORIES: [&str; 8] = [
    "sponsor",
    "intro",
    "outro",
    "selfpromo",
    "interaction",
    "music_offtopic",
    "preview",
    "filler",
];

/// The options a download starts from before a template applies its own.
/// `locale` is the app's locale, whose language leads the subtitle
/// languages.
pub fn base_download_options(locale: &str) -> DownloadOptions {
    // YouTube offers a machine translation of every video into a few
    // hundred languages, and yt-dlp's "all" selector requests every single
    // one of them, which its rate limiting cuts short long before it
    // finishes.
    let mut languages = vec![locale.split('-').next().unwrap_or_default()];
    if !languages.contains(&"en") {
        languages.push("en");
    }
    let subtitle_languages = languages
        .iter()
        .map(|language| format!("{language}.*"))
        .collect::<Vec<_>>()
        .join(",");
    options(&[
        ("mode", text("video")),
        ("quality", text("")),
        ("videoFormat", text("")),
        ("videoCodec", text("")),
        ("audioFormat", text("")),
        ("filenameTemplate", text("{title} [{id}].{ext}")),
        ("startTime", text("")),
        ("endTime", text("")),
        ("splitChapters", OptionValue::Bool(false)),
        ("removeSponsorblock", OptionValue::Bool(false)),
        (
            "sponsorBlockCategories",
            OptionValue::List(
                DOWNLOAD_SPONSORBLOCK_CATEGORIES
                    .iter()
                    .map(|category| category.to_string())
                    .collect(),
            ),
        ),
        ("includeSubtitles", OptionValue::Bool(false)),
        ("embedSubtitles", OptionValue::Bool(true)),
        ("subtitleLanguages", text(&subtitle_languages)),
        ("subtitleFormat", text("")),
        ("embedThumbnail", OptionValue::Bool(false)),
        ("embedMetadata", OptionValue::Bool(false)),
        ("customArgs", text("")),
    ])
}

/// Fills in the options a source leaves out and sorts lists, so equal
/// options compare equal. `base` also names the options to keep.
pub fn normalize_download_options(
    source: &DownloadOptions,
    base: &DownloadOptions,
) -> DownloadOptions {
    base.iter()
        .map(|(key, base_value)| {
            let mut value = source
                .iter()
                .find(|(source_key, _)| source_key == key)
                .map_or_else(|| base_value.clone(), |(_, value)| value.clone());
            if let OptionValue::List(list) = &mut value {
                list.sort();
            }
            (key.clone(), value)
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomDownloadTemplate {
    pub name: String,
    pub options: Option<DownloadOptions>,
    pub args: Option<String>,
}

/// Parses the stored custom templates.
pub fn parse_custom_download_templates(value: &str) -> Vec<CustomDownloadTemplate> {
    let value = if value.is_empty() { "[]" } else { value };
    let Some(Json::Array(templates)) = parse_json(value) else {
        return Vec::new();
    };
    templates
        .into_iter()
        .filter_map(|template| {
            let Json::Object(fields) = template else {
                return None;
            };
            let get = |key: &str| {
                fields
                    .iter()
                    .find(|(field, _)| field == key)
                    .map(|(_, value)| value)
            };
            let Some(Json::Str(name)) = get("name") else {
                return None;
            };
            Some(CustomDownloadTemplate {
                name: name.clone(),
                options: match get("options") {
                    Some(Json::Object(options)) => Some(
                        options
                            .iter()
                            .filter_map(|(key, value)| {
                                json_to_option(value).map(|value| (key.clone(), value))
                            })
                            .collect(),
                    ),
                    _ => None,
                },
                args: match get("args") {
                    Some(Json::Str(args)) => Some(args.clone()),
                    _ => None,
                },
            })
        })
        .collect()
}

pub fn filter_download_time_input(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == ':')
        .collect()
}

/// Resolves the options stored by a built-in or custom template. Automatic
/// downloads use the same templates as the download prompt, without
/// needing to duplicate their interpretation.
pub fn get_download_template_options(
    value: &str,
    custom_templates: &[CustomDownloadTemplate],
) -> Option<DownloadOptions> {
    // { mode: 'video', ...templateOptions }: a mode in the template wins.
    let with_mode = |template_options: &DownloadOptions| {
        let mut resolved = options(&[("mode", text("video"))]);
        for (key, option) in template_options {
            match resolved.iter_mut().find(|(existing, _)| existing == key) {
                Some((_, existing)) => *existing = option.clone(),
                None => resolved.push((key.clone(), option.clone())),
            }
        }
        resolved
    };
    if let Some(template) = default_download_templates()
        .iter()
        .find(|template| template.value == value)
    {
        return Some(with_mode(&template.options));
    }
    let custom = custom_templates
        .iter()
        .find(|template| format!("template:{}", template.name) == value)?;
    if let Some(custom_options) = &custom.options {
        return Some(with_mode(custom_options));
    }
    custom
        .args
        .as_ref()
        .map(|args| options(&[("mode", text("video")), ("customArgs", text(args))]))
}

/// Moves per-channel automatic download rules away from a renamed or
/// deleted custom template.
pub fn replace_automatic_download_template_references(
    rules_value: &str,
    old_template: &str,
    replacement_template: &str,
) -> String {
    let value = if rules_value.is_empty() {
        "{}"
    } else {
        rules_value
    };
    let Some(Json::Object(mut rules)) = parse_json(value) else {
        return rules_value.to_string();
    };
    let mut changed = false;
    for (_, rule) in &mut rules {
        if let Json::Object(fields) = rule {
            for (key, field) in fields.iter_mut() {
                if key == "template" && *field == Json::Str(old_template.to_string()) {
                    *field = Json::Str(replacement_template.to_string());
                    changed = true;
                }
            }
        }
    }
    if changed {
        stringify_json(&Json::Object(rules))
    } else {
        rules_value.to_string()
    }
}

/// Empty when the download wasn't started from a template.
pub fn download_template_name(value: &str, t: impl Fn(&str, &[(&str, &str)]) -> String) -> String {
    if value.is_empty() {
        return String::new();
    }
    if let Some(template) = default_download_templates()
        .iter()
        .find(|template| template.value == value)
    {
        return format!(
            "{}{}",
            t(template.label_key, &template.label_values),
            template.label_suffix
        );
    }
    // custom templates are stored as `template:<the name the user gave it>`
    value
        .strip_prefix("template:")
        .unwrap_or_default()
        .to_string()
}

// Minimal JSON, enough for the stored templates and rules. Numbers keep
// their source text so re-stringifying does not reformat them.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn json_to_option(value: &Json) -> Option<OptionValue> {
    match value {
        Json::Str(value) => Some(text(value)),
        Json::Bool(value) => Some(OptionValue::Bool(*value)),
        Json::Num(value) => value.parse().ok().map(OptionValue::Num),
        Json::Array(values) => values
            .iter()
            .map(|value| match value {
                Json::Str(value) => Some(value.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(OptionValue::List),
        _ => None,
    }
}

fn parse_json(source: &str) -> Option<Json> {
    let mut parser = JsonParser {
        chars: source.chars().collect(),
        index: 0,
    };
    let value = parser.value()?;
    parser.whitespace();
    (parser.index == parser.chars.len()).then_some(value)
}

struct JsonParser {
    chars: Vec<char>,
    index: usize,
}

impl JsonParser {
    fn whitespace(&mut self) {
        while matches!(self.chars.get(self.index), Some(' ' | '\t' | '\n' | '\r')) {
            self.index += 1;
        }
    }

    fn eat(&mut self, expected: char) -> Option<()> {
        self.whitespace();
        if self.chars.get(self.index) == Some(&expected) {
            self.index += 1;
            Some(())
        } else {
            None
        }
    }

    fn literal(&mut self, literal: &str) -> Option<()> {
        self.whitespace();
        let end = self.index + literal.len();
        if self.chars.get(self.index..end) == Some(literal.chars().collect::<Vec<_>>().as_slice()) {
            self.index = end;
            Some(())
        } else {
            None
        }
    }

    fn value(&mut self) -> Option<Json> {
        self.whitespace();
        match self.chars.get(self.index)? {
            '{' => {
                self.index += 1;
                let mut fields = Vec::new();
                if self.eat('}').is_some() {
                    return Some(Json::Object(fields));
                }
                loop {
                    let Json::Str(key) = self.value()? else {
                        return None;
                    };
                    self.eat(':')?;
                    let value = self.value()?;
                    fields.push((key, value));
                    if self.eat('}').is_some() {
                        return Some(Json::Object(fields));
                    }
                    self.eat(',')?;
                }
            }
            '[' => {
                self.index += 1;
                let mut values = Vec::new();
                if self.eat(']').is_some() {
                    return Some(Json::Array(values));
                }
                loop {
                    values.push(self.value()?);
                    if self.eat(']').is_some() {
                        return Some(Json::Array(values));
                    }
                    self.eat(',')?;
                }
            }
            '"' => self.string().map(Json::Str),
            't' => self.literal("true").map(|()| Json::Bool(true)),
            'f' => self.literal("false").map(|()| Json::Bool(false)),
            'n' => self.literal("null").map(|()| Json::Null),
            _ => self.number(),
        }
    }

    fn string(&mut self) -> Option<String> {
        self.eat('"')?;
        let mut string = String::new();
        loop {
            match self.chars.get(self.index)? {
                '"' => {
                    self.index += 1;
                    return Some(string);
                }
                '\\' => {
                    self.index += 1;
                    let escaped = *self.chars.get(self.index)?;
                    self.index += 1;
                    match escaped {
                        '"' => string.push('"'),
                        '\\' => string.push('\\'),
                        '/' => string.push('/'),
                        'b' => string.push('\u{8}'),
                        'f' => string.push('\u{c}'),
                        'n' => string.push('\n'),
                        'r' => string.push('\r'),
                        't' => string.push('\t'),
                        'u' => {
                            let code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code) {
                                // A surrogate pair, if the low half follows.
                                let saved = self.index;
                                if self.chars.get(self.index) == Some(&'\\')
                                    && self.chars.get(self.index + 1) == Some(&'u')
                                {
                                    self.index += 2;
                                    if let Some(low) =
                                        self.hex4().filter(|low| (0xDC00..0xE000).contains(low))
                                    {
                                        let code =
                                            0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                        string.push(char::from_u32(code)?);
                                        continue;
                                    }
                                }
                                self.index = saved;
                                string.push('\u{fffd}');
                            } else {
                                string.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                            }
                        }
                        _ => return None,
                    }
                }
                c if *c < ' ' => return None,
                c => {
                    string.push(*c);
                    self.index += 1;
                }
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits: String = self.chars.get(self.index..self.index + 4)?.iter().collect();
        self.index += 4;
        u32::from_str_radix(&digits, 16).ok()
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.index;
        if self.chars.get(self.index) == Some(&'-') {
            self.index += 1;
        }
        while matches!(self.chars.get(self.index), Some(c) if c.is_ascii_digit()) {
            self.index += 1;
        }
        if self.chars.get(self.index) == Some(&'.') {
            self.index += 1;
            while matches!(self.chars.get(self.index), Some(c) if c.is_ascii_digit()) {
                self.index += 1;
            }
        }
        if matches!(self.chars.get(self.index), Some('e' | 'E')) {
            self.index += 1;
            if matches!(self.chars.get(self.index), Some('+' | '-')) {
                self.index += 1;
            }
            while matches!(self.chars.get(self.index), Some(c) if c.is_ascii_digit()) {
                self.index += 1;
            }
        }
        let number: String = self.chars[start..self.index].iter().collect();
        number.parse::<f64>().ok().map(|_| Json::Num(number))
    }
}

fn stringify_json(value: &Json) -> String {
    match value {
        Json::Null => "null".to_string(),
        Json::Bool(value) => value.to_string(),
        Json::Num(value) => value.clone(),
        Json::Str(value) => {
            let mut string = String::from("\"");
            for c in value.chars() {
                match c {
                    '"' => string.push_str("\\\""),
                    '\\' => string.push_str("\\\\"),
                    '\n' => string.push_str("\\n"),
                    '\r' => string.push_str("\\r"),
                    '\t' => string.push_str("\\t"),
                    c if c < ' ' => string.push_str(&format!("\\u{:04x}", c as u32)),
                    c => string.push(c),
                }
            }
            string.push('"');
            string
        }
        Json::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(stringify_json)
                .collect::<Vec<_>>()
                .join(",")
        ),
        Json::Object(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(key, value)| format!(
                    "{}:{}",
                    stringify_json(&Json::Str(key.clone())),
                    stringify_json(value)
                ))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_built_in_current_custom_and_legacy_custom_template_options() {
        assert_eq!(
            get_download_template_options("audio:mp3", &[]),
            Some(options(&[
                ("mode", text("audio")),
                ("audioFormat", text("mp3")),
                ("embedThumbnail", OptionValue::Bool(true)),
                ("embedMetadata", OptionValue::Bool(true)),
            ]))
        );
        assert_eq!(
            get_download_template_options(
                "template:Podcast",
                &[CustomDownloadTemplate {
                    name: "Podcast".to_string(),
                    options: Some(options(&[
                        ("mode", text("audio")),
                        ("audioFormat", text("opus")),
                    ])),
                    args: None,
                }]
            ),
            Some(options(&[
                ("mode", text("audio")),
                ("audioFormat", text("opus")),
            ]))
        );
        assert_eq!(
            get_download_template_options(
                "template:Legacy",
                &[CustomDownloadTemplate {
                    name: "Legacy".to_string(),
                    options: None,
                    args: Some("--write-description".to_string()),
                }]
            ),
            Some(options(&[
                ("mode", text("video")),
                ("customArgs", text("--write-description")),
            ]))
        );
        assert_eq!(get_download_template_options("template:Missing", &[]), None);
    }

    #[test]
    fn moves_automatic_download_rules_away_from_renamed_or_deleted_templates() {
        let rules = r#"{"first":{"template":"template:Old","includeVideos":true},"second":{"template":"video:720","includeVideos":true}}"#;
        assert_eq!(
            replace_automatic_download_template_references(rules, "template:Old", "template:New"),
            r#"{"first":{"template":"template:New","includeVideos":true},"second":{"template":"video:720","includeVideos":true}}"#
        );
        assert_eq!(
            replace_automatic_download_template_references(rules, "template:Missing", "video:best"),
            rules
        );
    }
}
