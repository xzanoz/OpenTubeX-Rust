//! Date and time format settings, ported from
//! `src/renderer/helpers/dateFormat.js`.
//!
//! Caller boundary: `Intl.DateTimeFormat` stays with the caller, which owns
//! the formatter cache and formats the date. This module normalizes the
//! settings, resolves the options each format passes to `Intl`, builds the
//! cache key, and assembles custom date formats from the formatted parts.
//! The caller supplies two closures: one formatting with given options, one
//! returning the `formatToParts` types and values. No JavaScript unit test
//! covers this file directly (`tests/unit/subscription-premieres.test.mjs`
//! only passes `formatDate` through), so the tests below follow the
//! branches of the source.

pub const DEFAULT_DATE_FORMAT: &str = "locale";
pub const DEFAULT_TIME_FORMAT: &str = "locale";

pub const DATE_FORMAT_OPTIONS: [&str; 7] = [
    DEFAULT_DATE_FORMAT,
    "MM/DD/YYYY",
    "DD/MM/YYYY",
    "YYYY-MM-DD",
    "YYYY/MM/DD",
    "DD.MM.YYYY",
    "MM.DD.YYYY",
];

pub const TIME_FORMAT_OPTIONS: [&str; 3] = [DEFAULT_TIME_FORMAT, "12-hour", "24-hour"];

/// One `Intl.DateTimeFormatOptions` value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionValue {
    Text(String),
    Bool(bool),
}

impl From<&str> for OptionValue {
    fn from(value: &str) -> Self {
        OptionValue::Text(value.to_string())
    }
}

impl From<bool> for OptionValue {
    fn from(value: bool) -> Self {
        OptionValue::Bool(value)
    }
}

/// `Intl.DateTimeFormatOptions` in insertion order, like a JavaScript object.
pub type DateTimeOptions = Vec<(String, OptionValue)>;

fn get_option<'a>(options: &'a DateTimeOptions, key: &str) -> Option<&'a OptionValue> {
    options
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn set_option(options: &mut DateTimeOptions, key: &str, value: OptionValue) {
    if let Some(entry) = options.iter_mut().find(|(name, _)| name == key) {
        entry.1 = value;
    } else {
        options.push((key.to_string(), value));
    }
}

pub fn normalize_date_format(date_format: &str) -> &str {
    if DATE_FORMAT_OPTIONS.contains(&date_format) {
        date_format
    } else {
        DEFAULT_DATE_FORMAT
    }
}

pub fn normalize_time_format(time_format: &str) -> &str {
    if TIME_FORMAT_OPTIONS.contains(&time_format) {
        time_format
    } else {
        DEFAULT_TIME_FORMAT
    }
}

/// The options a time format passes to `Intl`: a fixed 12/24-hour choice
/// replaces any `hour12` with the matching `hourCycle`.
pub fn resolve_time_options(time_format: &str, options: &DateTimeOptions) -> DateTimeOptions {
    let normalized = normalize_time_format(time_format);
    let mut resolved = options.clone();
    if normalized != DEFAULT_TIME_FORMAT {
        resolved.retain(|(name, _)| name != "hour12");
        set_option(
            &mut resolved,
            "hourCycle",
            OptionValue::from(if normalized == "12-hour" {
                "h12"
            } else {
                "h23"
            }),
        );
    }
    resolved
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// The formatter cache key of the original, `${locale}|${JSON.stringify(options)}`.
/// The caller caches one `Intl.DateTimeFormat([locale, 'en'], options)` per key.
pub fn formatter_cache_key(locale: &str, options: &DateTimeOptions) -> String {
    let mut json = String::from("{");
    for (index, (key, value)) in options.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&json_string(key));
        json.push(':');
        match value {
            OptionValue::Text(text) => json.push_str(&json_string(text)),
            OptionValue::Bool(flag) => json.push_str(if *flag { "true" } else { "false" }),
        }
    }
    json.push('}');
    format!("{locale}|{json}")
}

/// The part order and separator of a custom date format.
fn custom_date_format(date_format: &str) -> Option<([&'static str; 3], &'static str)> {
    Some(match date_format {
        "MM/DD/YYYY" => (["month", "day", "year"], "/"),
        "DD/MM/YYYY" => (["day", "month", "year"], "/"),
        "YYYY-MM-DD" => (["year", "month", "day"], "-"),
        "YYYY/MM/DD" => (["year", "month", "day"], "/"),
        "DD.MM.YYYY" => (["day", "month", "year"], "."),
        "MM.DD.YYYY" => (["month", "day", "year"], "."),
        _ => return None,
    })
}

/// Formats a date. For the locale format the caller formats with `options`
/// as given; for a custom format it formats to parts with numeric year,
/// month, and day (carrying over calendar, numbering system, and time zone),
/// and this assembles the parts in the format's order. A part the formatter
/// does not produce joins as empty, as `undefined` does in JavaScript.
pub fn format_date(
    date_format: &str,
    options: &DateTimeOptions,
    format: impl FnOnce(&DateTimeOptions) -> String,
    format_to_parts: impl FnOnce(&DateTimeOptions) -> Vec<(String, String)>,
) -> String {
    let normalized = normalize_date_format(date_format);
    if normalized == DEFAULT_DATE_FORMAT {
        return format(options);
    }

    let mut numeric_options: DateTimeOptions = vec![
        ("year".to_string(), OptionValue::from("numeric")),
        ("month".to_string(), OptionValue::from("2-digit")),
        ("day".to_string(), OptionValue::from("2-digit")),
    ];
    for key in ["calendar", "numberingSystem", "timeZone"] {
        if let Some(value) = get_option(options, key) {
            set_option(&mut numeric_options, key, value.clone());
        }
    }

    let parts = format_to_parts(&numeric_options);
    let value_of = |part: &str| {
        parts
            .iter()
            .rev()
            .find(|(kind, _)| kind == part)
            .map(|(_, value)| value.as_str())
            .unwrap_or("")
    };
    // Normalized custom formats always have an entry; the fallback mirrors
    // the locale path if one ever does not.
    let Some((order, separator)) = custom_date_format(normalized) else {
        return format(options);
    };
    order
        .iter()
        .map(|part| value_of(part))
        .collect::<Vec<_>>()
        .join(separator)
}

/// Formats a time with the options `resolve_time_options` resolves.
pub fn format_time(
    time_format: &str,
    options: &DateTimeOptions,
    format: impl FnOnce(&DateTimeOptions) -> String,
) -> String {
    format(&resolve_time_options(time_format, options))
}

/// Formats a date and time together. The locale format merges the date and
/// resolved time options into one formatter (time options win, in place);
/// a custom date format joins the separately formatted date and time.
#[allow(clippy::too_many_arguments)]
pub fn format_date_time(
    date_format: &str,
    time_format: &str,
    date_options: &DateTimeOptions,
    time_options: &DateTimeOptions,
    format: impl Fn(&DateTimeOptions) -> String,
    format_to_parts: impl FnOnce(&DateTimeOptions) -> Vec<(String, String)>,
) -> String {
    let normalized = normalize_date_format(date_format);
    let normalized_time = normalize_time_format(time_format);
    if normalized == DEFAULT_DATE_FORMAT {
        let mut resolved = date_options.clone();
        for (key, value) in resolve_time_options(normalized_time, time_options) {
            set_option(&mut resolved, &key, value);
        }
        return format(&resolved);
    }

    let date = format_date(normalized, date_options, &format, format_to_parts);
    let time = format_time(normalized_time, time_options, &format);
    format!("{date}, {time}")
}

/// Short date and time, as the original's fixed `dateStyle`/`timeStyle`.
pub fn format_short_date_time(
    date_format: &str,
    time_format: &str,
    format: impl Fn(&DateTimeOptions) -> String,
    format_to_parts: impl FnOnce(&DateTimeOptions) -> Vec<(String, String)>,
) -> String {
    format_date_time(
        date_format,
        time_format,
        &vec![("dateStyle".to_string(), OptionValue::from("short"))],
        &vec![("timeStyle".to_string(), OptionValue::from("short"))],
        format,
        format_to_parts,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, OptionValue)]) -> DateTimeOptions {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    fn parts() -> Vec<(String, String)> {
        vec![
            ("month".to_string(), "12".to_string()),
            ("literal".to_string(), "/".to_string()),
            ("day".to_string(), "22".to_string()),
            ("literal".to_string(), "/".to_string()),
            ("year".to_string(), "2026".to_string()),
        ]
    }

    #[test]
    fn unknown_formats_normalize_to_locale() {
        assert_eq!(normalize_date_format("YYYY-MM-DD"), "YYYY-MM-DD");
        assert_eq!(normalize_date_format("DD-YYYY"), "locale");
        assert_eq!(normalize_date_format(""), "locale");
        assert_eq!(normalize_time_format("24-hour"), "24-hour");
        assert_eq!(normalize_time_format("h23"), "locale");
    }

    #[test]
    fn fixed_time_formats_replace_hour12_with_hour_cycle() {
        let given = options(&[
            ("hour", OptionValue::from("numeric")),
            ("hour12", OptionValue::from(true)),
        ]);
        assert_eq!(
            resolve_time_options("12-hour", &given),
            options(&[
                ("hour", OptionValue::from("numeric")),
                ("hourCycle", OptionValue::from("h12"))
            ])
        );
        assert_eq!(
            resolve_time_options("24-hour", &given)[1],
            ("hourCycle".to_string(), OptionValue::from("h23"))
        );
        // The locale format and unknown formats leave options untouched.
        assert_eq!(resolve_time_options("locale", &given), given);
        assert_eq!(resolve_time_options("bogus", &given), given);
        // An existing hourCycle keeps its position and is overwritten.
        let with_cycle = options(&[
            ("hourCycle", OptionValue::from("h11")),
            ("minute", OptionValue::from("2-digit")),
        ]);
        assert_eq!(
            resolve_time_options("24-hour", &with_cycle),
            options(&[
                ("hourCycle", OptionValue::from("h23")),
                ("minute", OptionValue::from("2-digit"))
            ])
        );
    }

    #[test]
    fn cache_key_matches_json_stringify() {
        assert_eq!(
            formatter_cache_key(
                "en-US",
                &options(&[("dateStyle", OptionValue::from("short"))])
            ),
            "en-US|{\"dateStyle\":\"short\"}"
        );
        assert_eq!(formatter_cache_key("de", &vec![]), "de|{}");
        assert_eq!(
            formatter_cache_key("x", &options(&[("hour12", OptionValue::from(false))])),
            "x|{\"hour12\":false}"
        );
    }

    #[test]
    fn custom_date_formats_assemble_parts_in_order() {
        let expected = [
            ("MM/DD/YYYY", "12/22/2026"),
            ("DD/MM/YYYY", "22/12/2026"),
            ("YYYY-MM-DD", "2026-12-22"),
            ("YYYY/MM/DD", "2026/12/22"),
            ("DD.MM.YYYY", "22.12.2026"),
            ("MM.DD.YYYY", "12.22.2026"),
        ];
        for (date_format, want) in expected {
            let got = format_date(
                date_format,
                &options(&[
                    ("timeZone", OptionValue::from("UTC")),
                    ("weekday", OptionValue::from("long")),
                ]),
                |_| panic!("custom formats do not format directly"),
                |numeric| {
                    // Only calendar, numbering system, and time zone carry over.
                    assert_eq!(
                        numeric,
                        &options(&[
                            ("year", OptionValue::from("numeric")),
                            ("month", OptionValue::from("2-digit")),
                            ("day", OptionValue::from("2-digit")),
                            ("timeZone", OptionValue::from("UTC")),
                        ])
                    );
                    parts()
                },
            );
            assert_eq!(got, want, "{date_format}");
        }
    }

    #[test]
    fn locale_date_formats_with_the_given_options() {
        let given = options(&[("dateStyle", OptionValue::from("full"))]);
        let got = format_date(
            "bogus",
            &given,
            |passed| {
                assert_eq!(passed, &given);
                "Tuesday, December 22, 2026".to_string()
            },
            |_| panic!("locale format does not use parts"),
        );
        assert_eq!(got, "Tuesday, December 22, 2026");
    }

    #[test]
    fn date_time_merges_options_for_locale_and_joins_for_custom() {
        let merged = format_date_time(
            "locale",
            "24-hour",
            &options(&[
                ("dateStyle", OptionValue::from("short")),
                ("hour", OptionValue::from("numeric")),
            ]),
            &options(&[
                ("hour", OptionValue::from("2-digit")),
                ("minute", OptionValue::from("2-digit")),
            ]),
            |passed| {
                assert_eq!(
                    passed,
                    &options(&[
                        ("dateStyle", OptionValue::from("short")),
                        ("hour", OptionValue::from("2-digit")),
                        ("minute", OptionValue::from("2-digit")),
                        ("hourCycle", OptionValue::from("h23")),
                    ])
                );
                "12/22/26, 10:16".to_string()
            },
            |_| panic!("locale format does not use parts"),
        );
        assert_eq!(merged, "12/22/26, 10:16");

        let joined = format_date_time(
            "YYYY-MM-DD",
            "12-hour",
            &vec![],
            &options(&[("hour", OptionValue::from("numeric"))]),
            |passed| {
                // Only the time call formats directly, with resolved options.
                assert_eq!(
                    passed,
                    &options(&[
                        ("hour", OptionValue::from("numeric")),
                        ("hourCycle", OptionValue::from("h12"))
                    ])
                );
                "10 AM".to_string()
            },
            |_| parts(),
        );
        assert_eq!(joined, "2026-12-22, 10 AM");
    }

    #[test]
    fn short_date_time_uses_short_styles() {
        let got = format_short_date_time(
            "locale",
            "locale",
            |passed| {
                assert_eq!(
                    passed,
                    &options(&[
                        ("dateStyle", OptionValue::from("short")),
                        ("timeStyle", OptionValue::from("short")),
                    ])
                );
                "12/22/26, 10:16 AM".to_string()
            },
            |_| panic!("locale format does not use parts"),
        );
        assert_eq!(got, "12/22/26, 10:16 AM");
    }
}
